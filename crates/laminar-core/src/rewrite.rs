pub(crate) mod rule;
mod trace;

use serde_json::Value;

use crate::config::{Config, MatchKind, Override, RuleError, Scope};
use crate::details::Details;
use crate::message::{block_type, role, texts_of};
use crate::prompts;
use crate::text::spliced;
pub use rule::CompiledRule;
use rule::joined;
pub(crate) use rule::units;
pub(crate) use trace::{Trace, Traced, trace};

pub struct CompiledPreset {
    pub id: u64,
    pub name: String,
    pub rules: Vec<CompiledRule>,
    pub errors: Vec<String>,
}

pub struct CompiledConfig {
    presets: Vec<CompiledPreset>,
    default_preset: Option<u64>,
    overrides: Vec<Override>,
    has_contains: bool,
    pub errors: Vec<RuleError>,
}

impl CompiledConfig {
    pub fn compile(cfg: &Config) -> Self {
        let mut errors = Vec::new();
        let presets = cfg
            .presets
            .iter()
            .map(|p| {
                let mut rules = Vec::new();
                let mut perrors = Vec::new();
                for (i, r) in p.rules.iter().enumerate() {
                    match CompiledRule::compile(r, i) {
                        Ok(Some(rule)) if r.enabled => rules.push(rule),
                        Ok(_) => {}
                        Err(message) => {
                            errors.push(RuleError {
                                preset_id: p.id,
                                rule_index: i,
                                message,
                            });
                            if r.enabled {
                                perrors.push(format!(
                                    "{}: invalid regex, skipped",
                                    rule::display_name(&r.name, i)
                                ));
                            }
                        }
                    }
                }
                CompiledPreset {
                    id: p.id,
                    name: p.name.clone(),
                    rules,
                    errors: perrors,
                }
            })
            .collect();
        let overrides: Vec<Override> = cfg
            .overrides
            .iter()
            .filter(|o| o.is_active())
            .cloned()
            .collect();
        let has_contains = overrides
            .iter()
            .any(|o| o.match_kind == MatchKind::Contains);
        Self {
            presets,
            default_preset: cfg.default_preset,
            overrides,
            has_contains,
            errors,
        }
    }

    pub fn preset(&self, id: u64) -> Option<&CompiledPreset> {
        self.presets.iter().find(|p| p.id == id)
    }

    pub fn resolve(
        &self,
        session: Option<&str>,
        haystack: impl FnOnce() -> String,
    ) -> Option<&CompiledPreset> {
        let text = if self.has_contains {
            haystack()
        } else {
            String::new()
        };
        let mut best: Option<(u8, u64)> = None;
        for ov in &self.overrides {
            let (hit, rank) = match ov.match_kind {
                MatchKind::Session => (session == Some(ov.value.as_str()), 2u8),
                MatchKind::Contains => (text.contains(&ov.value), 1u8),
            };
            if hit && best.is_none_or(|(r, _)| rank > r) {
                best = Some((rank, ov.preset));
            }
        }
        best.map(|(_, id)| id)
            .or(self.default_preset)
            .and_then(|id| self.preset(id))
    }
}

enum Repr {
    Original,
    Text(String),
    Json(Value),
}

pub(crate) struct Doc<'a> {
    original: &'a [u8],
    repr: Repr,
    original_is_json: Option<bool>,
    dirty: bool,
}

impl<'a> Doc<'a> {
    pub fn new(original: &'a [u8]) -> Self {
        Self {
            original,
            repr: Repr::Original,
            original_is_json: None,
            dirty: false,
        }
    }

    fn original_is_json(&mut self) -> bool {
        let original = self.original;
        *self.original_is_json.get_or_insert_with(|| {
            serde_json::from_slice::<serde::de::IgnoredAny>(original).is_ok()
        })
    }

    fn json(&mut self) -> Option<&mut Value> {
        let parsed = match &self.repr {
            Repr::Json(_) => None,
            Repr::Original => Some(serde_json::from_slice::<Value>(self.original).ok()?),
            Repr::Text(t) => Some(serde_json::from_str::<Value>(t).ok()?),
        };
        if let Some(v) = parsed {
            self.repr = Repr::Json(v);
        }
        match &mut self.repr {
            Repr::Json(v) => Some(v),
            _ => None,
        }
    }

    fn text(&mut self) -> &mut String {
        let text = match &self.repr {
            Repr::Text(_) => None,
            Repr::Original => Some(String::from_utf8_lossy(self.original).into_owned()),
            Repr::Json(v) => Some(serde_json::to_string(v).unwrap_or_default()),
        };
        if let Some(t) = text {
            self.repr = Repr::Text(t);
        }
        match &mut self.repr {
            Repr::Text(t) => t,
            _ => unreachable!("repr was just set to text"),
        }
    }

    fn peek<R>(&self, f: impl FnOnce(&Value) -> R) -> Option<R> {
        match &self.repr {
            Repr::Json(v) => Some(f(v)),
            Repr::Original => Some(f(&serde_json::from_slice(self.original).ok()?)),
            Repr::Text(t) => Some(f(&serde_json::from_str(t).ok()?)),
        }
    }

    pub fn finish(self) -> Option<Vec<u8>> {
        if !self.dirty {
            return None;
        }
        match self.repr {
            Repr::Original => None,
            Repr::Text(t) => Some(t.into_bytes()),
            Repr::Json(v) => serde_json::to_vec(&v).ok(),
        }
    }
}

#[derive(Default, Debug)]
pub(crate) struct Applied {
    pub applied: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Default)]
pub struct Rewritten {
    pub body: Option<Vec<u8>>,
    pub applied: Vec<String>,
    pub warnings: Vec<String>,
    pub ultracode: bool,
}

pub fn rewrite(original: &[u8], preset: Option<&CompiledPreset>, ultracode: bool) -> Rewritten {
    let mut doc = Doc::new(original);
    let mut out = preset
        .map(|p| apply_preset(&mut doc, p))
        .unwrap_or_default();
    let ultracode = ultracode && inject_ultracode(&mut doc);
    if ultracode {
        out.applied.push("ultracode".to_string());
    }
    Rewritten {
        body: doc.finish().filter(|new| new != original),
        applied: out.applied,
        warnings: out.warnings,
        ultracode,
    }
}

pub(crate) fn apply_preset(doc: &mut Doc, preset: &CompiledPreset) -> Applied {
    let mut out = Applied {
        applied: Vec::new(),
        warnings: preset.errors.clone(),
    };
    let details = if preset.rules.iter().any(|r| r.open) {
        doc.peek(|v| Details::of(prompts::texts(v)))
            .unwrap_or_default()
    } else {
        Details::default()
    };
    let mut blanked = false;
    for rule in &preset.rules {
        match rule.filled(&details) {
            Ok(rule) => blanked |= apply_rule(doc, &rule, &mut out) && rule.scope_is_text(),
            Err(mark) => {
                let concerned = doc.peek(|v| rule.aim(prompts::texts(v).into_iter()).is_some());
                if concerned == Some(true) {
                    out.warnings.push(format!(
                        "{}: skipped, the request does not say what {mark} is",
                        rule.name
                    ));
                }
            }
        }
    }
    if blanked {
        tidy(doc, &mut out);
    }
    out
}

fn tidy(doc: &mut Doc, out: &mut Applied) {
    if let Some(v) = doc.json() {
        out.warnings.extend(prompts::tidy(v));
    }
}

fn apply_rule(doc: &mut Doc, rule: &CompiledRule, out: &mut Applied) -> bool {
    let changed = if rule.scope_is_text() {
        let Some(v) = doc.json() else {
            out.warnings
                .push(format!("{}: skipped (body is not JSON)", rule.name));
            return false;
        };
        if rule.target.is_some() {
            let Some(aim) = rule.aim(prompts::texts(v).into_iter()) else {
                return false;
            };
            let missing = aim.missing + rule.lost;
            if missing > 0 {
                out.warnings.push(format!(
                    "{}: {missing} of its changes did not find their place in the text",
                    rule.name
                ));
            }
            prompts::rewrite(v, &mut |place, text| {
                let hits = rule.hits(place, text, &aim);
                (!hits.is_empty()).then(|| spliced(text, &joined(hits)))
            })
        } else {
            apply_in_scope(v, rule)
        }
    } else {
        let must_stay_json = doc.original_is_json();
        let s = doc.text();
        match rule.apply(s) {
            Some(ns)
                if must_stay_json
                    && serde_json::from_str::<serde::de::IgnoredAny>(&ns).is_err() =>
            {
                out.warnings.push(format!(
                    "{}: skipped (raw edit would break JSON)",
                    rule.name
                ));
                false
            }
            Some(ns) => {
                *s = ns;
                true
            }
            None => false,
        }
    };
    if changed {
        doc.dirty = true;
        out.applied.push(rule.name.clone());
    }
    changed
}

fn apply_in_scope(v: &mut Value, rule: &CompiledRule) -> bool {
    let mut changed = false;
    if matches!(rule.scope, Scope::System | Scope::AllText)
        && let Some(sys) = v.get_mut("system")
    {
        changed |= apply_to_content(sys, &mut |s| rule.apply(s));
    }
    if let Some(Value::Array(msgs)) = v.get_mut("messages") {
        for m in msgs.iter_mut() {
            let system = role(m) == Some("system");
            if (rule.scope != Scope::System || system)
                && let Some(c) = m.get_mut("content")
            {
                changed |= apply_to_content(c, &mut |s| rule.apply(s));
            }
        }
    }
    changed
}

fn apply_to_content(content: &mut Value, f: &mut dyn FnMut(&str) -> Option<String>) -> bool {
    let mut changed = false;
    match content {
        Value::String(s) => {
            if let Some(ns) = f(s) {
                *s = ns;
                changed = true;
            }
        }
        Value::Array(arr) => {
            for blk in arr.iter_mut() {
                match block_type(blk) {
                    Some("text") => {
                        if let Some(Value::String(t)) = blk.get_mut("text")
                            && let Some(nt) = f(t)
                        {
                            *t = nt;
                            changed = true;
                        }
                    }
                    Some("tool_result") => {
                        if let Some(c) = blk.get_mut("content") {
                            changed |= apply_to_content(c, f);
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    changed
}

pub const ULTRACODE_REMINDER: &str = "Ultracode is on: optimize for the most exhaustive, correct answer — not the fastest or cheapest. Use the Workflow tool on every substantive task; token cost is not a constraint. See the **Ultracode** section and quality patterns in the workflow authoring reference. Solo only on conversational/trivial turns.";
const ULTRACODE_ANCHOR: &str = "\n\nToday's date is ";
const ULTRACODE_SENTINEL: &str = "Ultracode is on:";

fn inject_ultracode(doc: &mut Doc) -> bool {
    let Some(v) = doc.json() else { return false };
    let system = texts_of(v.get("system"));
    if system.iter().any(|t| t.contains(ULTRACODE_SENTINEL)) {
        return false;
    }
    let mut done = false;
    let mut inject = |s: &str| -> Option<String> {
        if done {
            return None;
        }
        let pos = s.find(ULTRACODE_ANCHOR)?;
        done = true;
        if s[..pos].contains(ULTRACODE_SENTINEL) {
            return None;
        }
        let mut out = String::with_capacity(s.len() + ULTRACODE_REMINDER.len() + 2);
        out.push_str(&s[..pos]);
        out.push_str("\n\n");
        out.push_str(ULTRACODE_REMINDER);
        out.push_str(&s[pos..]);
        Some(out)
    };
    let mut changed = false;
    if let Some(sys) = v.get_mut("system") {
        changed |= apply_to_content(sys, &mut inject);
    }
    if let Some(Value::Array(msgs)) = v.get_mut("messages") {
        for m in msgs.iter_mut() {
            if let Some(c) = m.get_mut("content") {
                changed |= apply_to_content(c, &mut inject);
            }
        }
    }
    if changed {
        doc.dirty = true;
    }
    changed
}

pub fn decoded_text(original: &[u8]) -> String {
    fn collect(v: &Value, out: &mut String) {
        match v {
            Value::String(s) => {
                out.push_str(s);
                out.push('\n');
            }
            Value::Array(a) => a.iter().for_each(|x| collect(x, out)),
            Value::Object(o) => o.values().for_each(|x| collect(x, out)),
            _ => {}
        }
    }
    match serde_json::from_slice::<Value>(original) {
        Ok(v) => {
            let mut out = String::new();
            collect(&v, &mut out);
            out
        }
        Err(_) => String::from_utf8_lossy(original).into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Action, At, Edit, Preset, RewriteRule, Target, Unit};

    fn rule(name: &str, scope: Scope, find: &str, replace: &str) -> RewriteRule {
        RewriteRule {
            name: name.to_string(),
            scope,
            find: find.to_string(),
            replace: replace.to_string(),
            ..RewriteRule::default()
        }
    }

    fn compiled(rules: Vec<RewriteRule>) -> CompiledConfig {
        let mut cfg = Config::default();
        cfg.presets.push(Preset {
            id: 1,
            name: "p".into(),
            rules,
        });
        cfg.default_preset = Some(1);
        cfg.normalize();
        CompiledConfig::compile(&cfg)
    }

    fn run(body: &[u8], rules: Vec<RewriteRule>) -> (Vec<u8>, Vec<String>, Vec<String>) {
        let c = compiled(rules);
        let p = c.preset(1).unwrap();
        let mut doc = Doc::new(body);
        let a = apply_preset(&mut doc, p);
        (
            doc.finish().unwrap_or_else(|| body.to_vec()),
            a.applied,
            a.warnings,
        )
    }

    #[test]
    fn marks_are_filled_in_from_the_request() {
        let body = |at: &str| {
            format!(r#"{{"system":[{{"type":"text","text":"You are an agent.\n\n# Place\nWorking directory: {at}\n\n# Style\nBe brief."}}],"messages":[{{"role":"user","content":"go to FOO"}}]}}"#)
                .into_bytes()
        };
        let style = |action: Action| RewriteRule {
            name: "style".into(),
            action,
            target: Some(Target {
                unit: Unit::Section,
                starts: "# Style".into(),
                source: None,
            }),
            replace: "# Style\nWork in {{laminar.cwd}}.".into(),
            edits: vec![
                Edit {
                    find: "Be brief".into(),
                    replace: "Be short".into(),
                    ..Edit::default()
                },
                Edit {
                    at: At::End,
                    replace: " Stay in {{laminar.cwd}}.".into(),
                    ..Edit::default()
                },
            ],
            ..RewriteRule::default()
        };
        let foo = |scope, find: &str, regex| RewriteRule {
            is_regex: regex,
            ..rule("foo", scope, find, "{{laminar.cwd}}")
        };
        let text = |b: &[u8]| String::from_utf8(b.to_vec()).unwrap();

        let (b, applied, w) = run(
            &body("/home/$me/a"),
            vec![style(Action::Edit), foo(Scope::Messages, "FOO", false)],
        );
        assert!(
            text(&b).contains("Be short. Stay in /home/$me/a."),
            "{}",
            text(&b)
        );
        assert!(text(&b).contains("go to /home/$me/a"));
        assert_eq!((applied.len(), w.len()), (2, 0));
        let (b, _, _) = run(
            &body("/home/$me/a"),
            vec![foo(Scope::Messages, "F(O+)", true)],
        );
        assert!(text(&b).contains("go to /home/$me/a"));
        let (b, _, _) = run(&body("/b"), vec![style(Action::Set)]);
        assert!(text(&b).contains("# Style\\nWork in /b."));

        let unknown = body("/");
        let (b, applied, w) = run(
            &unknown,
            vec![style(Action::Set), foo(Scope::Messages, "FOO", false)],
        );
        assert_eq!(b, unknown);
        assert!(applied.is_empty());
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(w[0].contains("{{laminar.cwd}}"), "{w:?}");
        let (b, _, w) = run(&unknown, vec![style(Action::Edit)]);
        assert!(text(&b).contains("Be short.") && !text(&b).contains("laminar"));
        assert_eq!(w.len(), 1, "{w:?}");
        let (b, _, _) = run(&unknown, vec![foo(Scope::Raw, "FOO", false)]);
        assert!(text(&b).contains("go to {{laminar.cwd}}"));
    }

    fn ultra(body: &[u8]) -> (bool, Vec<u8>) {
        let mut doc = Doc::new(body);
        let changed = inject_ultracode(&mut doc);
        (changed, doc.finish().unwrap_or_else(|| body.to_vec()))
    }

    #[test]
    fn system_scope_changes_only_system_text() {
        let body = br#"{"model":"m","system":[{"type":"text","text":"HELLO there"}],"messages":[{"role":"user","content":"HELLO"}]}"#;
        let (out, applied, _) = run(body, vec![rule("r", Scope::System, "HELLO", "BYE")]);
        assert_eq!(applied, vec!["r"]);
        let v: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["system"][0]["text"], "BYE there");
        assert_eq!(v["messages"][0]["content"], "HELLO");
    }

    #[test]
    fn rewriting_preserves_key_order() {
        let body = br#"{"model":"m","system":[{"type":"text","text":"HELLO"}],"messages":[]}"#;
        let (out, _, _) = run(body, vec![rule("r", Scope::System, "HELLO", "BYE")]);
        let s = String::from_utf8(out).unwrap();
        let (mi, si, gi) = (
            s.find("\"model\"").unwrap(),
            s.find("\"system\"").unwrap(),
            s.find("\"messages\"").unwrap(),
        );
        assert!(mi < si && si < gi, "key order changed: {s}");
    }

    #[test]
    fn untouched_body_is_forwarded_byte_for_byte() {
        let body = b"{\"model\" : \"m\",   \"messages\":[]}";
        let (out, applied, _) = run(body, vec![rule("r", Scope::AllText, "ZZZ", "Q")]);
        assert!(applied.is_empty());
        assert_eq!(out, body);
    }

    #[test]
    fn raw_scope_hits_anywhere() {
        let body = br#"{"metadata":{"user_id":"secret-123"},"messages":[]}"#;
        let (out, applied, _) = run(body, vec![rule("r", Scope::Raw, "secret-123", "X")]);
        assert_eq!(applied, vec!["r"]);
        assert!(
            String::from_utf8(out)
                .unwrap()
                .contains("\"user_id\":\"X\"")
        );
    }

    #[test]
    fn raw_rule_that_breaks_json_is_skipped_and_reported() {
        let body = br#"{"messages":[{"role":"user","content":"hi"}]}"#;
        let (out, applied, warnings) = run(
            body,
            vec![rule(
                "r",
                Scope::Raw,
                "\"content\":\"hi\"",
                "\"content\":\"hi",
            )],
        );
        assert!(applied.is_empty());
        assert_eq!(out, body);
        assert!(warnings[0].contains("break JSON"));
    }

    #[test]
    fn regex_rule_with_groups() {
        let mut r = rule("r", Scope::Messages, r"\bfoo(\d+)\b", "BAR$1");
        r.is_regex = true;
        let body = br#"{"messages":[{"role":"user","content":"foo12 and foo999"}]}"#;
        let (out, _, _) = run(body, vec![r]);
        let v: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["messages"][0]["content"], "BAR12 and BAR999");
    }

    #[test]
    fn invalid_regex_is_reported_at_compile_time_and_per_request() {
        let mut r = rule("bad", Scope::Messages, r"(unclosed", "X");
        r.is_regex = true;
        let c = compiled(vec![r]);
        assert_eq!(c.errors.len(), 1);
        assert_eq!(c.errors[0].rule_index, 0);
        let body = br#"{"messages":[{"role":"user","content":"x"}]}"#;
        let (out, applied, warnings) = run(
            body,
            vec![{
                let mut r = rule("bad", Scope::Messages, r"(unclosed", "X");
                r.is_regex = true;
                r
            }],
        );
        assert!(applied.is_empty());
        assert_eq!(out, body);
        assert!(warnings[0].contains("invalid regex"));
    }

    #[test]
    fn regex_matching_without_change_does_not_dirty() {
        let mut r = rule("same", Scope::Messages, "a", "a");
        r.is_regex = true;
        let body = br#"{"messages":[{"role":"user","content":"a"}]}"#;
        let (out, applied, _) = run(body, vec![r]);
        assert!(applied.is_empty());
        assert_eq!(out, body);
    }

    #[test]
    fn text_rule_reaches_tool_result_output_but_not_tool_input() {
        let body = br#"{"messages":[{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"cmd":"ls /home/me/proj"}}]},{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":[{"type":"text","text":"cwd /home/me/proj"}]}]}]}"#;
        let (out, _, _) = run(
            body,
            vec![rule("mask", Scope::Messages, "/home/me/proj", "<cwd>")],
        );
        let v: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(
            v["messages"][1]["content"][0]["content"][0]["text"],
            "cwd <cwd>"
        );
        assert_eq!(
            v["messages"][0]["content"][0]["input"]["cmd"],
            "ls /home/me/proj"
        );
    }

    #[test]
    fn rules_apply_in_listed_order_across_raw_and_json() {
        let body = br#"{"messages":[{"role":"user","content":"a"}]}"#;
        let (out, applied, _) = run(
            body,
            vec![
                rule("r1", Scope::Messages, "a", "b"),
                rule("r2", Scope::Raw, "\"b\"", "\"c\""),
                rule("r3", Scope::Messages, "c", "d"),
            ],
        );
        let v: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["messages"][0]["content"], "d");
        assert_eq!(applied, vec!["r1", "r2", "r3"]);
    }

    #[test]
    fn disabled_and_empty_rules_are_ignored() {
        let mut off = rule("off", Scope::AllText, "a", "b");
        off.enabled = false;
        let body = br#"{"messages":[{"role":"user","content":"a"}]}"#;
        let (out, applied, _) = run(body, vec![off, rule("empty", Scope::AllText, "", "b")]);
        assert!(applied.is_empty());
        assert_eq!(out, body);
    }

    #[test]
    fn non_json_body_skips_json_rules_with_warning() {
        let (out, applied, warnings) =
            run(b"not json a", vec![rule("r", Scope::AllText, "a", "b")]);
        assert!(applied.is_empty());
        assert_eq!(out, b"not json a");
        assert!(warnings[0].contains("not JSON"));
    }

    #[test]
    fn ultracode_injects_once_before_date_in_env_message() {
        let body = br##"{"system":[{"type":"text","text":"You are an agent."}],"messages":[{"role":"user","content":"do a thing"},{"role":"user","content":[{"type":"text","text":"# Environment\ncwd: x\n\nToday's date is 2026-12-20."}]}]}"##;
        let (changed, out) = ultra(body);
        assert!(changed);
        let v: Value = serde_json::from_slice(&out).unwrap();
        let env = v["messages"][1]["content"][0]["text"].as_str().unwrap();
        assert!(env.contains("turns.\n\nToday's date is 2026-12-20."));
        assert_eq!(env.matches(ULTRACODE_SENTINEL).count(), 1);
        assert_eq!(v["system"][0]["text"], "You are an agent.");
        assert_eq!(v["messages"][0]["content"], "do a thing");
    }

    #[test]
    fn ultracode_finds_anchor_in_top_level_system_first() {
        let body = br##"{"system":[{"type":"text","text":"# Environment\n\nToday's date is 2026-12-20."}],"messages":[{"role":"user","content":"x\n\nToday's date is 2026-12-20."}]}"##;
        let (changed, out) = ultra(body);
        assert!(changed);
        let v: Value = serde_json::from_slice(&out).unwrap();
        assert!(
            v["system"][0]["text"]
                .as_str()
                .unwrap()
                .contains(ULTRACODE_SENTINEL)
        );
        assert!(
            !v["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains(ULTRACODE_SENTINEL)
        );
    }

    #[test]
    fn ultracode_does_not_double_when_already_present() {
        let body = br##"{"messages":[{"role":"user","content":[{"type":"text","text":"Ultracode is on: already here\n\nToday's date is 2026-12-20."}]}]}"##;
        let (changed, out) = ultra(body);
        assert!(!changed);
        assert_eq!(out, body);
    }

    #[test]
    fn ultracode_ignores_mentions_in_conversation_text() {
        let body = br##"{"system":[{"type":"text","text":"env\n\nToday's date is 2026-12-20."}],"messages":[{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":"const X = \"Ultracode is on: ...\";"}]}]}"##;
        let (changed, _) = ultra(body);
        assert!(changed);
    }

    #[test]
    fn ultracode_noop_without_anchor() {
        let (changed, _) = ultra(br#"{"messages":[{"role":"user","content":"hello"}]}"#);
        assert!(!changed);
    }

    #[test]
    fn decoded_text_has_single_backslash_paths() {
        let text =
            decoded_text(br#"{"messages":[{"role":"user","content":"cwd C:\\Users\\Me\\proj"}]}"#);
        assert!(text.contains(r"C:\Users\Me\proj"));
    }

    fn picked(
        default: Option<u64>,
        overrides: &[(bool, MatchKind, &str, u64)],
        text: &str,
    ) -> Option<String> {
        let presets = [(1, "default"), (2, "project"), (3, "chat")];
        let mut cfg = Config {
            presets: presets
                .map(|(id, name)| Preset {
                    id,
                    name: name.into(),
                    rules: vec![],
                })
                .to_vec(),
            default_preset: default,
            overrides: overrides
                .iter()
                .map(|(enabled, match_kind, value, preset)| Override {
                    enabled: *enabled,
                    match_kind: *match_kind,
                    value: value.to_string(),
                    preset: *preset,
                })
                .collect(),
            ..Config::default()
        };
        cfg.normalize();
        let c = CompiledConfig::compile(&cfg);
        c.resolve(Some("this"), || text.into())
            .map(|p| p.name.clone())
    }

    #[test]
    fn an_override_for_the_session_beats_one_for_the_text() {
        use MatchKind::{Contains, Session};
        let text = r"cwd is C:\Users\Me\proj\src";
        let path = r"C:\Users\Me\proj";
        let both = [
            (true, Contains, path, 2),
            (true, Session, "this", 3),
            (true, Session, "another", 1),
        ];
        assert_eq!(picked(Some(1), &both, text).unwrap(), "chat");
        assert_eq!(picked(Some(1), &both[..1], text).unwrap(), "project");
        assert_eq!(picked(Some(1), &both[..1], "elsewhere").unwrap(), "default");
        assert_eq!(picked(Some(1), &both[2..], text).unwrap(), "default");
        assert_eq!(picked(None, &both[..1], "elsewhere"), None);
    }

    #[test]
    fn unfinished_overrides_do_nothing() {
        use MatchKind::Contains;
        let idle = [
            (false, Contains, "x", 2),
            (true, Contains, "", 2),
            (true, Contains, "x", crate::config::NO_PRESET),
        ];
        assert_eq!(picked(Some(1), &idle, "xy").unwrap(), "default");
    }
}
