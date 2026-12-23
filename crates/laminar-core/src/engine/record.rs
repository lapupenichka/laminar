use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use bytes::Bytes;

use super::Engine;
use crate::analyze::{self, RequestInfo};
use crate::redact;
use crate::rewrite;
use crate::store::{Body, Record, Slot};
use crate::types::{Flags, LogLevel, Purpose, RecordState, RequestKind, Summary};

pub(crate) struct Prepared {
    pub forwarded: Bytes,
    pub changed: bool,
    pub preset: Option<String>,
    pub applied: Vec<String>,
    pub warnings: Vec<String>,
    pub ultracode: bool,
    pub info: Option<RequestInfo>,
}

impl Prepared {
    pub fn passthrough(body: Bytes) -> Self {
        Self {
            forwarded: body,
            changed: false,
            preset: None,
            applied: Vec::new(),
            warnings: Vec::new(),
            ultracode: false,
            info: None,
        }
    }
}

pub(crate) struct RequestMeta {
    pub started_at: u64,
    pub method: String,
    pub path: String,
    pub kind: RequestKind,
    pub session_id: Option<String>,
    pub agent_id: Option<String>,
    pub client: Option<String>,
    pub headers: Vec<(String, String)>,
}

pub(crate) enum Outcome {
    Complete,
    Failed(String),
    Cancelled,
}

pub(crate) struct StreamEnd {
    pub body: Vec<u8>,
    pub total: usize,
    pub truncated: bool,
    pub ttft: Option<Duration>,
    pub elapsed: Duration,
    pub outcome: Outcome,
}

fn ms(d: Duration) -> u64 {
    d.as_millis().min(u64::MAX as u128) as u64
}

fn tokens(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{:.1}k", n as f64 / 1e3),
        _ => format!("{:.2}M", n as f64 / 1e6),
    }
}

fn describe(s: &Summary) -> (LogLevel, String) {
    let mut parts = vec![format!("#{} {} {}", s.id, s.method, s.path)];
    if let Some(m) = &s.model_name {
        parts.push(m.clone());
    }
    if let Some(p) = s.purpose.filter(|p| *p != Purpose::Chat) {
        parts.push(p.label().to_string());
    }
    if s.kind == RequestKind::Messages {
        parts.push(format!("{} msgs", s.n_messages));
    }
    match (s.state, s.status) {
        (RecordState::Cancelled, _) => parts.push("cancelled by client".to_string()),
        (_, Some(code)) => parts.push(code.to_string()),
        (RecordState::Error, None) => parts.push("failed".to_string()),
        _ => {}
    }
    if let Some(d) = s.duration_ms {
        parts.push(format!("{:.1}s", d as f64 / 1000.0));
    }
    if let Some(u) = &s.usage {
        let mut t = String::new();
        if let Some(i) = u.input_tokens {
            t.push_str(&format!("in {}", tokens(i)));
        }
        let cached = u.cache_read_input_tokens.unwrap_or(0);
        if cached > 0 {
            t.push_str(&format!(" (+{} cached)", tokens(cached)));
        }
        if let Some(o) = u.output_tokens {
            t.push_str(&format!(" out {}", tokens(o)));
        }
        if !t.is_empty() {
            parts.push(t.trim().to_string());
        }
    }
    if s.rewritten {
        parts.push(format!("modified [{}]", s.applied_rules.join(", ")));
    }
    if let Some(e) = &s.error {
        parts.push(e.clone());
    }
    let level = match (s.state, s.status) {
        (RecordState::Error, _) => LogLevel::Error,
        (_, Some(c)) if c >= 500 => LogLevel::Error,
        (RecordState::Cancelled, _) => LogLevel::Warn,
        (_, Some(c)) if c >= 400 => LogLevel::Warn,
        _ => LogLevel::Info,
    };
    (level, parts.join(" · "))
}

impl Engine {
    pub(crate) fn prepare(
        &self,
        body: &Bytes,
        kind: RequestKind,
        session: Option<&str>,
        flags: Flags,
    ) -> Prepared {
        let mut out = Prepared::passthrough(body.clone());
        if flags.capture {
            out.info = Some(analyze::analyze_request(body));
        }
        if !kind.carries_prompt() || !(flags.rewrite || flags.ultracode) {
            return out;
        }
        let compiled = self.compiled.read().clone();
        let mut preset = None;
        if flags.rewrite {
            preset = compiled.resolve(session, || rewrite::decoded_text(body));
        }
        let new = rewrite::rewrite(body, preset, flags.ultracode);
        if let Some(b) = new.body {
            out.changed = true;
            out.forwarded = b.into();
        }
        out.preset = preset.map(|p| p.name.clone());
        out.applied = new.applied;
        out.warnings = new.warnings;
        out.ultracode = new.ultracode;
        out
    }

    pub(crate) fn begin(
        self: &Arc<Self>,
        meta: RequestMeta,
        original: Bytes,
        prep: &Prepared,
    ) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let info = prep.info.clone().unwrap_or_default();
        let purpose = (meta.kind == RequestKind::Messages).then_some(match info.purpose {
            Purpose::Chat if meta.agent_id.is_some() => Purpose::Subagent,
            p => p,
        });
        let warning = (!prep.warnings.is_empty()).then(|| prep.warnings.join("; "));
        let summary = Summary {
            id,
            rev: 0,
            started_at: meta.started_at,
            session_id: meta.session_id,
            agent_id: meta.agent_id,
            kind: meta.kind,
            purpose,
            title: None,
            method: meta.method,
            path: redact::redact_text(&meta.path),
            client: meta.client.as_deref().map(redact::redact_text),
            model_name: info.model.as_deref().map(analyze::model_name),
            model: info.model,
            stream: info.stream,
            n_messages: info.n_messages,
            n_tools: info.n_tools,
            cwd: info.cwd,
            preview: info.preview,
            response_preview: String::new(),
            req_bytes: original.len(),
            fwd_bytes: prep.forwarded.len(),
            resp_bytes: 0,
            resp_truncated: false,
            state: RecordState::Pending,
            status: None,
            error: None,
            ttfb_ms: None,
            ttft_ms: None,
            duration_ms: None,
            usage: None,
            stop_reason: None,
            rewritten: prep.changed,
            preset: prep.preset.clone(),
            applied_rules: prep.applied.clone(),
            rewrite_warning: warning.clone(),
            ultracode: prep.ultracode,
        };
        let forwarded = prep.changed.then(|| prep.forwarded.clone());
        let rec = Record {
            summary: summary.clone(),
            request_headers: meta.headers,
            response_headers: Vec::new(),
            original: Body::Raw(original.clone()),
            forwarded: forwarded.clone().map(Body::Raw),
            response: None,
            response_is_sse: false,
        };
        {
            let mut st = self.store.lock();
            let evicted = st.insert(rec);
            self.emit_upsert(&st, summary);
            self.emit_removed(&st, evicted);
        }
        if let Some(w) = warning {
            self.log_req(LogLevel::Warn, format!("#{id} rewrite: {w}"), Some(id));
        }
        let engine = self.clone();
        tokio::task::spawn_blocking(move || {
            engine.set_body(id, Slot::Original, Body::packed(original));
            if let Some(f) = forwarded {
                engine.set_body(id, Slot::Forwarded, Body::packed(f));
            }
        });
        id
    }

    fn set_body(&self, id: u64, slot: Slot, body: Body) {
        let mut st = self.store.lock();
        let evicted = st.set_body(id, slot, body);
        self.emit_removed(&st, evicted);
    }

    fn update(&self, id: u64, f: impl FnOnce(&mut Summary)) -> Option<Summary> {
        let mut st = self.store.lock();
        let s = st.summary_mut(id)?;
        f(s);
        s.rev += 1;
        let s = s.clone();
        self.emit_upsert(&st, s.clone());
        Some(s)
    }

    fn conclude(&self, id: u64, f: impl FnOnce(&mut Summary)) {
        if let Some(s) = self.update(id, f) {
            let (level, line) = describe(&s);
            self.log_req(level, line, Some(id));
        }
    }

    pub(crate) fn on_head(
        &self,
        id: u64,
        status: u16,
        headers: Vec<(String, String)>,
        is_sse: bool,
        ttfb: Duration,
    ) {
        self.store.lock().set_head(id, headers, is_sse);
        self.update(id, |s| {
            s.state = RecordState::Streaming;
            s.status = Some(status);
            s.ttfb_ms = Some(ms(ttfb));
        });
    }

    pub(crate) fn on_failed(&self, id: u64, error: &str, elapsed: Duration) {
        self.conclude(id, |s| {
            s.state = RecordState::Error;
            s.error = Some(redact::redact_text(error));
            s.duration_ms = Some(ms(elapsed));
        });
    }

    pub(crate) fn on_abandoned(&self, id: u64, elapsed: Duration) {
        self.conclude(id, |s| {
            s.state = RecordState::Cancelled;
            s.duration_ms = Some(ms(elapsed));
        });
    }

    pub(crate) fn on_end(self: &Arc<Self>, id: u64, end: StreamEnd) {
        let engine = self.clone();
        let work = move || engine.finish(id, end);
        match tokio::runtime::Handle::try_current() {
            Ok(h) => {
                h.spawn_blocking(work);
            }
            Err(_) => work(),
        }
    }

    fn finish(&self, id: u64, end: StreamEnd) {
        let is_sse = self.store.lock().get(id).is_some_and(|r| r.response_is_sse);
        let info = analyze::analyze_response(&end.body, is_sse);
        self.set_body(id, Slot::Response, Body::packed(end.body.into()));
        self.conclude(id, |s| {
            s.resp_bytes = end.total;
            s.resp_truncated = end.truncated;
            s.ttft_ms = end.ttft.map(ms);
            s.duration_ms = Some(ms(end.elapsed));
            s.usage = info.usage;
            s.stop_reason = info.stop_reason;
            s.response_preview = info.preview;
            if s.purpose == Some(Purpose::Title) {
                s.title = info.message.as_ref().and_then(analyze::title_from);
            }
            (s.state, s.error) = match end.outcome {
                Outcome::Complete if is_sse && info.error.is_some() => {
                    (RecordState::Error, info.error)
                }
                Outcome::Complete => (RecordState::Done, info.error),
                Outcome::Failed(e) => {
                    let failed = || redact::redact_text(&format!("response stream failed: {e}"));
                    (RecordState::Error, info.error.or_else(|| Some(failed())))
                }
                Outcome::Cancelled => (RecordState::Cancelled, None),
            };
        });
    }
}
