use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::paths;
use crate::types::now_ms;

const DEFAULT_LISTEN: &str = "127.0.0.1:8788";
pub const DEFAULT_UPSTREAM: &str = "https://api.anthropic.com";
const DEFAULT_MAX_RECORDS: usize = 1000;
const DEFAULT_MEMORY_BUDGET_MB: usize = 512;
pub(crate) const NO_PRESET: u64 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    AllText,
    System,
    Messages,
    Raw,
}

fn yes() -> bool {
    true
}

fn default_scope() -> Scope {
    Scope::AllText
}

fn default_listen() -> String {
    DEFAULT_LISTEN.to_string()
}

fn default_upstream() -> String {
    DEFAULT_UPSTREAM.to_string()
}

fn default_max_records() -> usize {
    DEFAULT_MAX_RECORDS
}

fn default_budget() -> usize {
    DEFAULT_MEMORY_BUDGET_MB
}

fn empty_object() -> Value {
    Value::Object(Default::default())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    #[default]
    Replace,
    Edit,
    Set,
    Remove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    Prompt,
    Section,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    System,
    Message,
    Reminder,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub unit: Unit,
    #[serde(default)]
    pub starts: String,
    #[serde(default, rename = "in", skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum At {
    #[default]
    Match,
    Start,
    End,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Edit {
    #[serde(default, skip_serializing_if = "is_default")]
    pub at: At,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub find: String,
    #[serde(default)]
    pub replace: String,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RewriteRule {
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub action: Action,
    #[serde(default = "default_scope")]
    pub scope: Scope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Target>,
    #[serde(default)]
    pub is_regex: bool,
    #[serde(default)]
    pub find: String,
    #[serde(default)]
    pub replace: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edits: Vec<Edit>,
}

impl Default for RewriteRule {
    fn default() -> Self {
        Self {
            enabled: true,
            name: "rule".to_string(),
            action: Action::Replace,
            scope: Scope::AllText,
            target: None,
            is_regex: false,
            find: String::new(),
            replace: String::new(),
            edits: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub rules: Vec<RewriteRule>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchKind {
    Session,
    Contains,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Override {
    #[serde(default = "yes")]
    pub enabled: bool,
    pub match_kind: MatchKind,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub preset: u64,
}

impl Override {
    pub fn is_active(&self) -> bool {
        self.enabled && !self.value.is_empty() && self.preset != NO_PRESET
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProxySettings {
    #[serde(default = "default_listen")]
    pub listen: String,
    #[serde(default = "default_upstream")]
    pub upstream: String,
    #[serde(default = "default_max_records")]
    pub max_records: usize,
    #[serde(default = "default_budget")]
    pub memory_budget_mb: usize,
    #[serde(default = "yes")]
    pub capture_on_start: bool,
}

impl Default for ProxySettings {
    fn default() -> Self {
        Self {
            listen: default_listen(),
            upstream: default_upstream(),
            max_records: DEFAULT_MAX_RECORDS,
            memory_budget_mb: DEFAULT_MEMORY_BUDGET_MB,
            capture_on_start: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub presets: Vec<Preset>,
    #[serde(default)]
    pub default_preset: Option<u64>,
    #[serde(default)]
    pub overrides: Vec<Override>,
    #[serde(default)]
    pub next_id: u64,
    #[serde(default)]
    pub rewrite: bool,
    #[serde(default)]
    pub ultracode: bool,
    #[serde(default)]
    pub proxy: ProxySettings,
    #[serde(default = "empty_object")]
    pub ui: Value,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            presets: Vec::new(),
            default_preset: None,
            overrides: Vec::new(),
            next_id: 1,
            rewrite: false,
            ultracode: false,
            proxy: ProxySettings::default(),
            ui: empty_object(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleError {
    pub preset_id: u64,
    pub rule_index: usize,
    pub message: String,
}

impl Config {
    pub fn alloc_id(&mut self) -> u64 {
        let max_existing = self.presets.iter().map(|p| p.id).max().unwrap_or(0);
        let id = self.next_id.max(max_existing + 1).max(1);
        self.next_id = id + 1;
        id
    }

    pub fn preset(&self, id: u64) -> Option<&Preset> {
        self.presets.iter().find(|p| p.id == id)
    }

    pub fn normalize(&mut self) {
        let max_existing = self.presets.iter().map(|p| p.id).max().unwrap_or(0);
        self.next_id = self.next_id.max(max_existing + 1).max(1);
        for p in self.presets.iter_mut().filter(|p| p.id == NO_PRESET) {
            p.id = self.next_id;
            self.next_id += 1;
        }
        if let Some(d) = self.default_preset
            && self.preset(d).is_none()
        {
            self.default_preset = None;
        }
        let known: Vec<u64> = self.presets.iter().map(|p| p.id).collect();
        for ov in self.overrides.iter_mut() {
            if ov.preset != NO_PRESET && !known.contains(&ov.preset) {
                ov.preset = NO_PRESET;
            }
        }
        self.proxy.listen = self.proxy.listen.trim().to_string();
        if self.proxy.listen.is_empty() {
            self.proxy.listen = default_listen();
        }
        self.proxy.upstream = self.proxy.upstream.trim().trim_end_matches('/').to_string();
        if self.proxy.upstream.is_empty() {
            self.proxy.upstream = default_upstream();
        }
        self.proxy.max_records = self.proxy.max_records.clamp(10, 100_000);
        self.proxy.memory_budget_mb = self.proxy.memory_budget_mb.clamp(16, 64 * 1024);
        if !self.ui.is_object() {
            self.ui = empty_object();
        }
    }
}

#[derive(Default)]
pub struct Loaded {
    pub config: Config,
    pub notices: Vec<String>,
    pub needs_save: bool,
    pub unread: bool,
}

#[derive(Debug)]
pub enum ReadError {
    Invalid(serde_json::Error),
    Io(std::io::Error),
}

pub(crate) fn parse<T: DeserializeOwned>(bytes: &[u8]) -> serde_json::Result<T> {
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
}

fn parse_config(bytes: &[u8]) -> serde_json::Result<Config> {
    let mut config: Config = parse(bytes)?;
    config.normalize();
    Ok(config)
}

pub fn read(path: &Path, import_legacy: bool) -> Result<Loaded, ReadError> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Loaded {
            config: parse_config(&bytes).map_err(ReadError::Invalid)?,
            ..Loaded::default()
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let legacy = import_legacy.then(|| legacy(path)).flatten();
            Ok(legacy.unwrap_or_default())
        }
        Err(e) => Err(ReadError::Io(e)),
    }
}

fn legacy(path: &Path) -> Option<Loaded> {
    let imported = |config, what: &str, from: &Path| Loaded {
        config,
        notices: vec![format!("Imported {what} from {}.", from.display())],
        needs_save: true,
        ..Loaded::default()
    };
    if let Some(old) = paths::legacy_config_path().filter(|p| p != path)
        && let Ok(bytes) = std::fs::read(&old)
        && let Ok(config) = parse_config(&bytes)
    {
        return Some(imported(config, "settings", &old));
    }
    let old = paths::legacy_rules_path()?;
    let rules: Vec<RewriteRule> = parse(&std::fs::read(&old).ok()?).ok()?;
    let mut config = Config::default();
    let id = config.alloc_id();
    config.presets.push(Preset {
        id,
        name: "default".to_string(),
        rules,
    });
    config.default_preset = Some(id);
    Some(imported(config, "rewrite rules", &old))
}

pub fn load(path: &Path, import_legacy: bool) -> Loaded {
    let (notice, moved) = match read(path, import_legacy) {
        Ok(loaded) => return loaded,
        Err(ReadError::Invalid(e)) => match move_aside(path) {
            Ok(to) => (
                format!(
                    "The config file was invalid ({e}). It was moved to {} and laminar started with defaults.",
                    to.display()
                ),
                true,
            ),
            Err(_) => (
                format!(
                    "The config file at {} is invalid ({e}); laminar started with defaults.",
                    path.display()
                ),
                false,
            ),
        },
        Err(ReadError::Io(e)) => (
            format!(
                "Could not read {}: {e}. Started with defaults.",
                path.display()
            ),
            false,
        ),
    };
    Loaded {
        notices: vec![notice],
        needs_save: moved,
        unread: !moved,
        ..Loaded::default()
    }
}

pub fn move_aside(path: &Path) -> std::io::Result<PathBuf> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("laminar_config");
    let aside = path.with_file_name(format!("{stem}.invalid-{}.json", now_ms()));
    std::fs::rename(path, &aside).map(|()| aside)
}

pub fn save(path: &Path, cfg: &Config) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text.as_bytes())
        .map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    if path.exists() {
        let _ = std::fs::copy(path, path.with_extension("json.bak"));
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("cannot replace {}: {e}", path.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preset(id: u64, name: &str) -> Preset {
        Preset {
            id,
            name: name.to_string(),
            rules: vec![],
        }
    }

    #[test]
    fn alloc_id_never_collides_with_existing() {
        let mut cfg = Config {
            presets: vec![preset(1, "a"), preset(7, "b")],
            next_id: 2,
            ..Config::default()
        };
        assert_eq!(cfg.alloc_id(), 8);
        assert_eq!(cfg.next_id, 9);
    }

    #[test]
    fn a_config_without_the_newer_fields_loads() {
        let text = r#"{
            "presets": [{"id": 3, "name": "mask", "rules": [
                {"enabled": true, "name": "r", "scope": "Messages", "is_regex": true, "find": "a+", "replace": "b"}
            ]}],
            "default_preset": 3,
            "overrides": [{"enabled": true, "match_kind": "Session", "value": "abc", "preset": 3}],
            "next_id": 4,
            "ultracode": true
        }"#;
        let mut cfg: Config = serde_json::from_str(text).unwrap();
        cfg.normalize();
        assert_eq!(cfg.presets[0].rules[0].scope, Scope::Messages);
        assert!(cfg.presets[0].rules[0].is_regex);
        assert_eq!(cfg.default_preset, Some(3));
        assert_eq!(cfg.overrides[0].match_kind, MatchKind::Session);
        assert!(cfg.ultracode);
        assert!(!cfg.rewrite, "a missing field means off");
        assert_eq!(cfg.proxy.listen, DEFAULT_LISTEN);
        assert!(cfg.ui.is_object());
    }

    #[test]
    fn plain_rules_are_stored_without_the_prompt_fields() {
        let v = serde_json::to_value(RewriteRule::default()).unwrap();
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(
            keys,
            ["enabled", "name", "scope", "is_regex", "find", "replace"]
        );
    }

    #[test]
    fn prompt_rules_round_trip() {
        let rule = RewriteRule {
            action: Action::Edit,
            target: Some(Target {
                unit: Unit::Section,
                starts: "# Harness".into(),
                source: Some(Source::System),
            }),
            edits: vec![
                Edit {
                    find: "a".into(),
                    replace: "b".into(),
                    ..Edit::default()
                },
                Edit {
                    at: At::End,
                    replace: "more".into(),
                    ..Edit::default()
                },
            ],
            ..RewriteRule::default()
        };
        let text = serde_json::to_string(&rule).unwrap();
        assert!(
            text.contains(r##""target":{"unit":"Section","starts":"# Harness","in":"System"}"##),
            "{text}"
        );
        assert!(
            text.contains(r#""edits":[{"find":"a","replace":"b"},{"at":"End","replace":"more"}]"#)
        );
        assert_eq!(serde_json::from_str::<RewriteRule>(&text).unwrap(), rule);
    }

    #[test]
    fn normalize_repairs_dangling_references() {
        let mut cfg = Config {
            presets: vec![preset(5, "only")],
            default_preset: Some(9),
            overrides: vec![Override {
                enabled: true,
                match_kind: MatchKind::Contains,
                value: "x".into(),
                preset: 9,
            }],
            next_id: 0,
            ..Config::default()
        };
        cfg.normalize();
        assert_eq!(cfg.default_preset, None);
        assert_eq!(cfg.overrides[0].preset, NO_PRESET);
        assert_eq!(cfg.next_id, 6);
    }

    #[test]
    fn presets_written_by_hand_get_numbers() {
        let text = r#"{"presets": [{"name": "a"}, {"id": 4, "name": "b"}, {"name": "c"}]}"#;
        let mut cfg: Config = serde_json::from_str(text).unwrap();
        cfg.normalize();
        let ids: Vec<u64> = cfg.presets.iter().map(|p| p.id).collect();
        assert_eq!((ids, cfg.next_id), (vec![5, 4, 6], 7));
    }

    #[test]
    fn default_config_is_empty() {
        let cfg = Config::default();
        assert!(cfg.presets.is_empty());
        assert!(cfg.overrides.is_empty());
        assert!(cfg.default_preset.is_none());
        assert!(!cfg.ultracode && !cfg.rewrite);
    }

    #[test]
    fn invalid_file_is_moved_aside_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("laminar-cfg-test-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(paths::CONFIG_FILE);
        std::fs::write(&path, "{ this is not json").unwrap();

        let loaded = load(&path, false);
        assert!(loaded.config.presets.is_empty());
        assert_eq!(loaded.notices.len(), 1);
        assert!(!path.exists(), "broken file must be moved away");
        let moved: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".invalid-"))
            .collect();
        assert_eq!(moved.len(), 1);
        assert_eq!(
            std::fs::read_to_string(moved[0].path()).unwrap(),
            "{ this is not json"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = std::env::temp_dir().join(format!("laminar-cfg-rt-{}", now_ms()));
        let path = dir.join("nested").join(paths::CONFIG_FILE);
        let mut cfg = Config::default();
        let id = cfg.alloc_id();
        cfg.presets.push(preset(id, "p"));
        cfg.default_preset = Some(id);
        cfg.ultracode = true;
        save(&path, &cfg).unwrap();
        save(&path, &cfg).unwrap();
        assert!(path.with_extension("json.bak").exists());
        let loaded = load(&path, false);
        assert!(loaded.notices.is_empty());
        assert_eq!(loaded.config, cfg);

        let text = std::fs::read(&path).unwrap();
        std::fs::write(&path, [b"\xef\xbb\xbf", &text[..]].concat()).unwrap();
        let loaded = load(&path, false);
        assert!(loaded.notices.is_empty(), "{:?}", loaded.notices);
        assert_eq!(loaded.config, cfg);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
