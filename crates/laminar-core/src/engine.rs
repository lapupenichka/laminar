mod inspect;
mod record;
mod server;

use std::collections::VecDeque;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use crate::config::{self, Config, Preset, RuleError};
use crate::edit::{self, EditOutcome, EditRequest, PromptsView};
use crate::event::{Event, EventSink};
use crate::redact;
use crate::rewrite::{self, CompiledConfig};
use crate::store::Store;
use crate::types::{
    Flags, FlagsChange, LogEntry, LogLevel, ProxyState, ProxyStatus, StoreStats, Summary, now_ms,
};
pub use inspect::{Comparison, DryRun, ExportPart};
pub(crate) use record::{Outcome, Prepared, RequestMeta, StreamEnd};

const LOG_CAPACITY: usize = 2000;

#[derive(Clone, Debug)]
pub struct EngineOptions {
    pub version: String,
    pub config_path: PathBuf,
    pub listen: Option<String>,
    pub upstream: Option<String>,
    pub start_paused: bool,
    pub rewrite: Option<bool>,
    pub ultracode: Option<bool>,
    pub max_records: Option<usize>,
    pub env_overrides: Vec<String>,
    pub import_legacy: bool,
}

impl EngineOptions {
    pub fn from_env(version: impl Into<String>) -> Self {
        let var = |n: &str| {
            std::env::var(n)
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let flag = |n: &str| {
            var(n).map(|v| {
                !matches!(
                    v.to_ascii_lowercase().as_str(),
                    "0" | "false" | "no" | "off"
                )
            })
        };
        let names = [
            "LAMINAR_LISTEN",
            "LAMINAR_UPSTREAM",
            "LAMINAR_START_PAUSED",
            "LAMINAR_REWRITE",
            "LAMINAR_ULTRACODE",
            "LAMINAR_MAX_LOG",
            "LAMINAR_CONFIG",
        ];
        Self {
            listen: var("LAMINAR_LISTEN"),
            upstream: var("LAMINAR_UPSTREAM"),
            start_paused: flag("LAMINAR_START_PAUSED").unwrap_or(false),
            rewrite: flag("LAMINAR_REWRITE"),
            ultracode: flag("LAMINAR_ULTRACODE"),
            max_records: var("LAMINAR_MAX_LOG")
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|n| *n > 0),
            env_overrides: names
                .iter()
                .filter(|n| var(n).is_some())
                .map(|n| n.to_string())
                .collect(),
            import_legacy: true,
            ..Self::with_config(version, crate::paths::config_path())
        }
    }

    pub fn with_config(version: impl Into<String>, config_path: PathBuf) -> Self {
        Self {
            version: version.into(),
            config_path,
            listen: None,
            upstream: None,
            start_paused: false,
            rewrite: None,
            ultracode: None,
            max_records: None,
            env_overrides: Vec::new(),
            import_legacy: false,
        }
    }
}

#[derive(Serialize)]
pub struct Snapshot {
    pub seq: u64,
    pub version: String,
    pub platform: String,
    pub flags: Flags,
    pub status: ProxyStatus,
    pub config: Config,
    pub config_rev: u64,
    pub config_path: String,
    pub notices: Vec<String>,
    pub rule_errors: Vec<RuleError>,
    pub env_overrides: Vec<String>,
    pub ultracode_text: String,
    pub records: Vec<Summary>,
    pub stats: StoreStats,
    pub logs: Vec<LogEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SaveOutcome {
    pub saved: bool,
    pub rev: u64,
    pub config: Config,
    pub rule_errors: Vec<RuleError>,
    pub error: Option<String>,
}

pub struct Engine {
    version: String,
    config_path: PathBuf,
    env_overrides: Vec<String>,
    capture: AtomicBool,
    rewrite: AtomicBool,
    ultracode: AtomicBool,
    config: RwLock<Config>,
    config_rev: AtomicU64,
    config_unread: AtomicBool,
    changing: Mutex<()>,
    compiled: RwLock<Arc<CompiledConfig>>,
    edits_name: RwLock<String>,
    notices: Mutex<Vec<String>>,
    store: Mutex<Store>,
    next_id: AtomicU64,
    seq: AtomicU64,
    logs: Mutex<VecDeque<LogEntry>>,
    log_seq: AtomicU64,
    sink: Arc<dyn EventSink>,
    client: reqwest::Client,
    status: RwLock<ProxyStatus>,
    stop: Mutex<Option<oneshot::Sender<()>>>,
}

fn mb(n: usize) -> usize {
    n.saturating_mul(1024 * 1024)
}

impl Engine {
    pub fn new(opts: EngineOptions, sink: Arc<dyn EventSink>) -> Result<Arc<Self>, String> {
        let loaded = config::load(&opts.config_path, opts.import_legacy);
        let cfg = loaded.config;
        let mut notices = loaded.notices;
        if loaded.needs_save
            && let Err(e) = config::save(&opts.config_path, &cfg)
        {
            notices.push(format!("Could not write the config: {e}"));
        }

        let listen = opts
            .listen
            .clone()
            .unwrap_or_else(|| cfg.proxy.listen.clone());
        let upstream = match server::normalize_upstream(
            opts.upstream.as_deref().unwrap_or(&cfg.proxy.upstream),
        ) {
            Ok(u) => u,
            Err(e) => {
                notices.push(format!("{e}; using {}", config::DEFAULT_UPSTREAM));
                config::DEFAULT_UPSTREAM.to_string()
            }
        };
        let max_records = opts.max_records.unwrap_or(cfg.proxy.max_records);
        let budget = mb(cfg.proxy.memory_budget_mb);

        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .tcp_keepalive(Duration::from_secs(60))
            .pool_idle_timeout(Duration::from_secs(90))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| format!("cannot create the HTTP client: {e}"))?;

        let engine = Arc::new(Self {
            version: opts.version,
            config_path: opts.config_path,
            env_overrides: opts.env_overrides,
            capture: AtomicBool::new(!opts.start_paused && cfg.proxy.capture_on_start),
            rewrite: AtomicBool::new(opts.rewrite.unwrap_or(cfg.rewrite)),
            ultracode: AtomicBool::new(opts.ultracode.unwrap_or(cfg.ultracode)),
            compiled: RwLock::new(Arc::new(CompiledConfig::compile(&cfg))),
            config: RwLock::new(cfg),
            config_rev: AtomicU64::new(1),
            config_unread: AtomicBool::new(loaded.unread),
            changing: Mutex::new(()),
            edits_name: RwLock::new("My edits".to_string()),
            notices: Mutex::new(notices),
            store: Mutex::new(Store::new(max_records, budget)),
            next_id: AtomicU64::new(0),
            seq: AtomicU64::new(0),
            logs: Mutex::new(VecDeque::new()),
            log_seq: AtomicU64::new(0),
            sink,
            client,
            status: RwLock::new(ProxyStatus {
                state: ProxyState::Starting,
                listen,
                upstream,
                error: None,
            }),
            stop: Mutex::new(None),
        });
        for n in engine.notices() {
            engine.log(LogLevel::Warn, n);
        }
        Ok(engine)
    }

    fn next_seq(&self) -> u64 {
        self.seq.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn emit_upsert(&self, st: &Store, record: Summary) {
        let seq = self.next_seq();
        self.sink.emit(Event::RecordUpsert {
            seq,
            record,
            stats: st.stats(),
        });
    }

    fn emit_removed(&self, st: &Store, ids: Vec<u64>) {
        if ids.is_empty() {
            return;
        }
        let seq = self.next_seq();
        self.sink.emit(Event::RecordsRemoved {
            seq,
            ids,
            stats: st.stats(),
        });
    }

    pub fn log(&self, level: LogLevel, message: impl Into<String>) {
        self.log_req(level, message.into(), None);
    }

    fn log_req(&self, level: LogLevel, message: String, request_id: Option<u64>) {
        let entry = LogEntry {
            seq: self.log_seq.fetch_add(1, Ordering::SeqCst) + 1,
            ts: now_ms(),
            level,
            message: redact::redact_text(&message),
            request_id,
        };
        let line = format!("[laminar] {}\n", entry.message);
        let _ = match level {
            LogLevel::Info => std::io::stdout().write_all(line.as_bytes()),
            _ => std::io::stderr().write_all(line.as_bytes()),
        };
        {
            let mut logs = self.logs.lock();
            if logs.len() >= LOG_CAPACITY {
                logs.pop_front();
            }
            logs.push_back(entry.clone());
        }
        self.sink.emit(Event::Log { entry });
    }

    pub fn snapshot(&self) -> Snapshot {
        let (seq, records, stats) = {
            let st = self.store.lock();
            (self.seq.load(Ordering::SeqCst), st.summaries(), st.stats())
        };
        let (config, config_rev) = self.config_and_rev();
        Snapshot {
            seq,
            version: self.version.clone(),
            platform: std::env::consts::OS.to_string(),
            flags: self.flags(),
            status: self.status.read().clone(),
            config,
            config_rev,
            config_path: self.config_path.display().to_string(),
            notices: self.notices.lock().clone(),
            rule_errors: self.compiled.read().errors.clone(),
            env_overrides: self.env_overrides.clone(),
            ultracode_text: rewrite::ULTRACODE_REMINDER.to_string(),
            records,
            stats,
            logs: self.logs.lock().iter().cloned().collect(),
        }
    }

    pub fn dismiss_notices(&self) {
        self.notices.lock().clear();
    }

    pub fn config_path(&self) -> &Path {
        &self.config_path
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn flags(&self) -> Flags {
        Flags {
            capture: self.capture.load(Ordering::SeqCst),
            rewrite: self.rewrite.load(Ordering::SeqCst),
            ultracode: self.ultracode.load(Ordering::SeqCst),
        }
    }

    pub fn set_flags(&self, change: FlagsChange) -> Flags {
        let set = |flag: &AtomicBool, to: Option<bool>| {
            if let Some(on) = to {
                flag.store(on, Ordering::SeqCst);
            }
        };
        let before = self.flags();
        set(&self.capture, change.capture);
        set(&self.rewrite, change.rewrite);
        set(&self.ultracode, change.ultracode);
        let after = self.flags();
        {
            let mut cfg = self.config.write();
            let was = (cfg.rewrite, cfg.ultracode);
            cfg.rewrite = change.rewrite.unwrap_or(cfg.rewrite);
            cfg.ultracode = change.ultracode.unwrap_or(cfg.ultracode);
            if was != (cfg.rewrite, cfg.ultracode) {
                self.persist(&cfg);
            }
        }
        for (name, was, is) in [
            ("capture", before.capture, after.capture),
            ("rewrite", before.rewrite, after.rewrite),
            ("ultracode", before.ultracode, after.ultracode),
        ] {
            if was != is {
                let state = if is { "on" } else { "off" };
                self.log(LogLevel::Info, format!("{name} {state}"));
            }
        }
        self.sink.emit(Event::Flags { flags: after });
        after
    }

    fn spare_unread(&self) -> Result<(), String> {
        if !self.config_unread.load(Ordering::SeqCst) {
            return Ok(());
        }
        match config::move_aside(&self.config_path) {
            Ok(to) => {
                let to = to.display();
                self.log(
                    LogLevel::Warn,
                    format!("the config that could not be read is kept as {to}"),
                );
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => {
                let path = self.config_path.display();
                return Err(format!("{path} cannot be read or moved aside: {e}"));
            }
        }
        self.config_unread.store(false, Ordering::SeqCst);
        Ok(())
    }

    fn persist(&self, cfg: &Config) -> Option<String> {
        let saved = self
            .spare_unread()
            .and_then(|()| config::save(&self.config_path, cfg));
        match saved {
            Ok(()) => None,
            Err(e) => {
                self.log(LogLevel::Warn, format!("could not save the config: {e}"));
                Some(e)
            }
        }
    }

    pub fn config(&self) -> Config {
        self.config.read().clone()
    }

    pub fn config_and_rev(&self) -> (Config, u64) {
        let cfg = self.config.read();
        (cfg.clone(), self.config_rev.load(Ordering::SeqCst))
    }

    pub fn rule_errors(&self) -> Vec<RuleError> {
        self.compiled.read().errors.clone()
    }

    pub fn notices(&self) -> Vec<String> {
        self.notices.lock().clone()
    }

    pub fn summaries(&self) -> Vec<Summary> {
        self.store.lock().summaries()
    }

    pub fn stats(&self) -> StoreStats {
        self.store.lock().stats()
    }

    pub fn logs(&self) -> Vec<LogEntry> {
        self.logs.lock().iter().cloned().collect()
    }

    pub fn set_edits_name(&self, name: &str) {
        if !name.trim().is_empty() {
            *self.edits_name.write() = name.trim().to_string();
        }
    }

    pub fn save_config(&self, base: u64, new: Config, by: Option<&str>) -> SaveOutcome {
        let _turn = self.changing.lock();
        let (config, rev) = self.config_and_rev();
        if rev == base {
            return self.replace_config(new, by);
        }
        SaveOutcome {
            saved: false,
            rev,
            config,
            rule_errors: self.rule_errors(),
            error: None,
        }
    }

    fn replace_config(&self, mut new: Config, by: Option<&str>) -> SaveOutcome {
        new.normalize();
        let compiled = Arc::new(CompiledConfig::compile(&new));
        let rule_errors = compiled.errors.clone();
        let (was, error, rev) = {
            let mut cfg = self.config.write();
            new.rewrite = cfg.rewrite;
            new.ultracode = cfg.ultracode;
            new.proxy.listen = cfg.proxy.listen.clone();
            new.proxy.upstream = cfg.proxy.upstream.clone();
            *self.compiled.write() = compiled;
            let was = std::mem::replace(&mut *cfg, new.clone()).proxy;
            let rev = self.config_rev.fetch_add(1, Ordering::SeqCst) + 1;
            (was, self.persist(&cfg), rev)
        };
        let count = new.proxy.max_records;
        let budget = new.proxy.memory_budget_mb;
        let count = (count != was.max_records).then_some(count);
        let budget = (budget != was.memory_budget_mb).then(|| mb(budget));
        if count.is_some() || budget.is_some() {
            let mut st = self.store.lock();
            let evicted = st.set_limits(count, budget);
            self.emit_removed(&st, evicted);
        }
        if let Some(by) = by {
            self.sink.emit(Event::Config {
                rev,
                config: new.clone(),
                rule_errors: rule_errors.clone(),
                by: by.to_string(),
            });
        }
        SaveOutcome {
            saved: true,
            rev,
            config: new,
            rule_errors,
            error,
        }
    }

    pub fn config_file(&self) -> Result<&Path, String> {
        let cfg = self.config.read();
        if !self.config_path.exists() {
            config::save(&self.config_path, &cfg)?;
        }
        Ok(&self.config_path)
    }

    pub fn edit_prompt(&self, req: &EditRequest) -> Result<EditOutcome, String> {
        let _turn = self.changing.lock();
        let mut out = self.plan_edit(req)?;
        if out.changes_rules() {
            out.save = self.replace_config(out.save.config, None);
        }
        Ok(out)
    }

    pub fn edit_prompt_for(
        &self,
        req: &EditRequest,
        by: &str,
        dry_run: bool,
    ) -> Result<(EditOutcome, PromptsView), String> {
        let _turn = self.changing.lock();
        let mut out = self.plan_edit(req)?;
        let view = self.view_with(req.id, &CompiledConfig::compile(&out.save.config))?;
        if out.changes_rules() && !dry_run {
            out.save = self.replace_config(out.save.config, Some(by));
        }
        Ok((out, view))
    }

    fn plan_edit(&self, req: &EditRequest) -> Result<EditOutcome, String> {
        let captured = self.record(req.id)?;
        let body = captured.original.bytes();
        let compiled = self.compiled.read().clone();
        let preset = inspect::preset_for(&compiled, &captured, &body);
        let plan = edit::plan(&body, preset, req.place, req.section, &req.change)?;

        let (mut cfg, rev) = self.config_and_rev();
        let mut preset_id = preset.map(|p| p.id);
        let mut dropped = Vec::new();
        if let Some(p) = cfg.presets.iter_mut().find(|p| Some(p.id) == preset_id) {
            for (i, rule) in std::mem::take(&mut p.rules).into_iter().enumerate() {
                if plan.drop.contains(&i) {
                    dropped.push(rule);
                } else {
                    p.rules.push(rule);
                }
            }
            p.rules.extend(plan.add.clone());
        } else if let Some(rule) = &plan.add {
            let id = cfg.alloc_id();
            cfg.presets.push(Preset {
                id,
                name: self.edits_name.read().clone(),
                rules: vec![rule.clone()],
            });
            cfg.default_preset = Some(id);
            preset_id = Some(id);
        }
        cfg.normalize();
        Ok(EditOutcome {
            save: SaveOutcome {
                saved: false,
                rev,
                rule_errors: CompiledConfig::compile(&cfg).errors,
                config: cfg,
                error: None,
            },
            preset_id,
            dropped,
            added: plan.add,
            fixed: plan.fixed,
        })
    }

    pub fn clear(&self) {
        let mut st = self.store.lock();
        st.clear();
        let seq = self.next_seq();
        self.sink.emit(Event::RecordsCleared {
            seq,
            stats: st.stats(),
        });
    }

    pub fn status(&self) -> ProxyStatus {
        self.status.read().clone()
    }
}
