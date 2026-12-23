use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Engine;
use crate::analyze::{self, Structure};
use crate::diff::{self, DiffOptions, DiffResult};
use crate::edit::{self, PromptsView};
use crate::prompts::{self, PromptHead};
use crate::redact::{self, Masked};
use crate::rewrite::{self, CompiledConfig, CompiledPreset, Rewritten};
use crate::store::{Body, Record};
use crate::types::{Detail, Part, now_ms};

const RAW_STREAM_CAP: usize = 4 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
pub struct Comparison {
    pub structure: Option<Structure>,
    pub diff: DiffResult,
}

#[derive(Serialize, Deserialize)]
pub struct DryRun {
    pub preset: Option<String>,
    pub applied: Vec<String>,
    pub warnings: Vec<String>,
    pub ultracode: bool,
    pub changed: bool,
    pub diff: DiffResult,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportPart {
    Request,
    Forwarded,
    Response,
    Bundle,
}

fn clip_utf8(bytes: &[u8], max: usize) -> String {
    if bytes.len() <= max {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut s = String::from_utf8_lossy(&bytes[..max]).into_owned();
    s.push_str(&format!("\n… ({} more bytes)", bytes.len() - max));
    s
}

fn assembled(body: &[u8]) -> (Masked, usize) {
    let info = analyze::analyze_response(body, true);
    (
        Masked::json(info.message.unwrap_or(Value::Null)),
        info.events,
    )
}

fn heads(body: &Masked) -> Vec<PromptHead> {
    match body {
        Masked::Json(v) => prompts::heads(v),
        Masked::Text(_) => Vec::new(),
    }
}

pub(super) fn preset_for<'c>(
    compiled: &'c CompiledConfig,
    r: &Record,
    body: &[u8],
) -> Option<&'c CompiledPreset> {
    let session = r.summary.session_id.as_deref();
    compiled.resolve(session, || rewrite::decoded_text(body))
}

impl Engine {
    pub(super) fn record(&self, id: u64) -> Result<Record, String> {
        let r = self.store.lock().get(id).cloned();
        r.ok_or_else(|| format!("request #{id} is no longer in the history"))
    }

    pub fn detail(&self, id: u64) -> Option<Detail> {
        let r = self.record(id).ok()?;
        let request = Masked::of(&r.original.bytes());
        let forwarded = r.forwarded.map(|f| Masked::of(&f.bytes()));
        let mut response_raw = None;
        let mut response_events = 0;
        let response = r.response.map(|body| {
            let body = body.bytes();
            if !r.response_is_sse {
                return Masked::of(&body);
            }
            response_raw = Some(redact::redact_text(&clip_utf8(&body, RAW_STREAM_CAP)));
            let (message, events) = assembled(&body);
            response_events = events;
            message
        });
        Some(Detail {
            summary: r.summary,
            request_headers: r.request_headers,
            response_headers: r.response_headers,
            prompts: heads(&request),
            request_is_json: request.is_json(),
            request: request.pretty(),
            forwarded_prompts: forwarded.as_ref().map(heads).unwrap_or_default(),
            forwarded: forwarded.map(|f| f.pretty()),
            response_is_json: response.as_ref().is_some_and(Masked::is_json),
            response: response.map(|r| r.pretty()),
            response_raw,
            response_events,
        })
    }

    fn part(&self, id: u64, part: Part) -> Result<Masked, String> {
        let r = self.record(id)?;
        let body = match part {
            Part::Request => Some(&r.original),
            Part::Forwarded => Some(r.sent()),
            Part::Response => r.response.as_ref(),
        };
        let body = body
            .map(Body::bytes)
            .ok_or_else(|| format!("request #{id} has no response yet"))?;
        if part == Part::Response && r.response_is_sse {
            return Ok(assembled(&body).0);
        }
        Ok(Masked::of(&body))
    }

    pub fn compare(
        &self,
        a: (u64, Part),
        b: (u64, Part),
        opts: DiffOptions,
    ) -> Result<Comparison, String> {
        let requests = a.1 != Part::Response && b.1 != Part::Response;
        let (a, b) = (self.part(a.0, a.1)?, self.part(b.0, b.1)?);
        let structure = match (&a, &b) {
            (Masked::Json(a), Masked::Json(b)) if requests => {
                Some(analyze::compare_structure(a, b))
            }
            _ => None,
        };
        Ok(Comparison {
            structure,
            diff: diff::diff_bodies(&a, &b, &opts),
        })
    }

    pub fn dry_run(
        &self,
        id: u64,
        preset_id: Option<u64>,
        ultracode: bool,
        opts: DiffOptions,
    ) -> Result<DryRun, String> {
        let r = self.record(id)?;
        let body = r.original.bytes();
        let compiled = self.compiled.read().clone();
        let (preset, new) = if r.summary.kind.carries_prompt() {
            let preset = match preset_id {
                Some(id) => compiled.preset(id),
                None => preset_for(&compiled, &r, &body),
            };
            (preset, rewrite::rewrite(&body, preset, ultracode))
        } else {
            let never = "this kind of request is never rewritten".to_string();
            let same = Rewritten {
                warnings: vec![never],
                ..Rewritten::default()
            };
            (None, same)
        };
        let after = new.body.as_deref().unwrap_or(&body);
        Ok(DryRun {
            preset: preset.map(|p| p.name.clone()),
            changed: new.body.is_some(),
            diff: diff::diff_bodies(&Masked::of(&body), &Masked::of(after), &opts),
            applied: new.applied,
            warnings: new.warnings,
            ultracode: new.ultracode,
        })
    }

    pub fn prompts(&self, id: u64) -> Result<PromptsView, String> {
        let compiled = self.compiled.read().clone();
        self.view_with(id, &compiled)
    }

    pub(super) fn view_with(
        &self,
        id: u64,
        compiled: &CompiledConfig,
    ) -> Result<PromptsView, String> {
        let r = self.record(id)?;
        let body = r.original.bytes();
        let preset = preset_for(compiled, &r, &body);
        edit::view(&body, preset, &r.sent().bytes(), r.summary.ultracode)
            .ok_or_else(|| format!("request #{id} is not JSON"))
    }

    pub fn export(&self, id: u64, part: ExportPart, path: &Path) -> Result<(), String> {
        let d = self
            .detail(id)
            .ok_or_else(|| format!("request #{id} is no longer in the history"))?;
        let as_value = |s: &str| {
            serde_json::from_str::<Value>(s).unwrap_or_else(|_| Value::String(s.to_string()))
        };
        let text = match part {
            ExportPart::Request => d.request,
            ExportPart::Forwarded => d.forwarded.unwrap_or(d.request),
            ExportPart::Response => d.response.ok_or("no response was captured")?,
            ExportPart::Bundle => serde_json::to_string_pretty(&json!({
                "laminar": self.version,
                "exported_at": now_ms(),
                "redacted": true,
                "summary": d.summary,
                "request_headers": d.request_headers,
                "response_headers": d.response_headers,
                "request": as_value(&d.request),
                "forwarded": d.forwarded.as_deref().map(as_value),
                "response": d.response.as_deref().map(as_value),
                "response_stream": d.response_raw,
            }))
            .map_err(|e| e.to_string())?,
        };
        std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
    }
}
