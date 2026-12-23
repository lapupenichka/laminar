use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::message::{block_type, role, texts_of};
use crate::redact::redact_text;
use crate::sse;
use crate::text::{clip, collapse_ws};
use crate::types::{Purpose, Usage};

const PREVIEW_CHARS: usize = 400;
const TITLE_CHARS: usize = 120;

#[derive(Clone, Debug, Default)]
pub struct RequestInfo {
    pub purpose: Purpose,
    pub model: Option<String>,
    pub stream: bool,
    pub n_messages: usize,
    pub n_tools: usize,
    pub cwd: Option<String>,
    pub preview: String,
}

pub fn analyze_request(body: &[u8]) -> RequestInfo {
    match serde_json::from_slice::<Value>(body) {
        Ok(v) => analyze_request_value(&v),
        Err(_) => RequestInfo {
            preview: preview(&collapse_ws(&String::from_utf8_lossy(body))),
            ..Default::default()
        },
    }
}

fn analyze_request_value(v: &Value) -> RequestInfo {
    let msgs = v.get("messages").and_then(Value::as_array);
    let cwd = find_cwd(v);
    RequestInfo {
        purpose: purpose_of(v, cwd.is_some()),
        model: v.get("model").and_then(Value::as_str).map(str::to_string),
        stream: v.get("stream").and_then(Value::as_bool).unwrap_or(false),
        n_messages: msgs.map_or(0, Vec::len),
        n_tools: v.get("tools").and_then(Value::as_array).map_or(0, Vec::len),
        cwd,
        preview: msgs.map(|m| user_turn_preview(m)).unwrap_or_default(),
    }
}

fn reminder_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?s)<system-reminder(?:\s[^>]*)?>.*?(?:</system-reminder>|\z)").unwrap()
    })
}

pub(crate) fn cwd_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?m)^[ \t]*(?:-[ \t]*)?(?:Primary working directory|Current working directory|Working directory)[ \t]*:[ \t]*(\S[^\r\n]*?)[ \t]*\r?$")
            .unwrap()
    })
}

fn preview(s: &str) -> String {
    clip(&redact_text(&clip(s, PREVIEW_CHARS * 4)), PREVIEW_CHARS)
}

fn clean_text(s: &str) -> String {
    let stripped = if s.contains("<system-reminder") {
        reminder_re().replace_all(s, " ").into_owned()
    } else {
        s.to_string()
    };
    collapse_ws(&stripped)
}

fn tool_names_by_id(assistant: Option<&Value>) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Some(Value::Array(blocks)) = assistant.and_then(|m| m.get("content")) {
        for b in blocks {
            if matches!(block_type(b), Some("tool_use") | Some("server_tool_use"))
                && let (Some(id), Some(name)) = (
                    b.get("id").and_then(Value::as_str),
                    b.get("name").and_then(Value::as_str),
                )
            {
                out.insert(id.to_string(), name.to_string());
            }
        }
    }
    out
}

fn name_list(names: &[String]) -> String {
    const SHOWN: usize = 3;
    let mut s = names
        .iter()
        .take(SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if names.len() > SHOWN {
        s.push_str(&format!(" +{}", names.len() - SHOWN));
    }
    s
}

fn user_turn_preview(msgs: &[Value]) -> String {
    let Some(pos) = msgs.iter().rposition(|m| role(m) == Some("user")) else {
        return String::new();
    };
    let prev_assistant = msgs[..pos]
        .iter()
        .rev()
        .find(|m| role(m) == Some("assistant"));
    let content = msgs[pos].get("content");
    let text = match content {
        Some(Value::String(s)) => clean_text(s),
        Some(Value::Array(blocks)) => {
            let names = tool_names_by_id(prev_assistant);
            let mut texts = Vec::new();
            let mut results = Vec::new();
            let mut attached = None;
            for b in blocks {
                match block_type(b) {
                    Some("text") => {
                        let t = clean_text(b.get("text").and_then(Value::as_str).unwrap_or(""));
                        if !t.is_empty() {
                            texts.push(t);
                        }
                    }
                    Some("tool_result") => {
                        let id = b.get("tool_use_id").and_then(Value::as_str).unwrap_or("");
                        results.push(names.get(id).cloned().unwrap_or_else(|| "tool".to_string()));
                    }
                    Some(kind @ ("image" | "document")) => attached = attached.or(Some(kind)),
                    _ => {}
                }
            }
            if !texts.is_empty() {
                texts.join(" ")
            } else if !results.is_empty() {
                format!("↳ {}", name_list(&results))
            } else {
                attached.map(|kind| format!("[{kind}]")).unwrap_or_default()
            }
        }
        _ => String::new(),
    };
    preview(&text)
}

fn message_preview(msg: &Value) -> String {
    let Some(blocks) = msg.get("content").and_then(Value::as_array) else {
        return String::new();
    };
    let mut text = String::new();
    let mut tools = Vec::new();
    let mut thinking = false;
    for b in blocks {
        match block_type(b) {
            Some("text") => {
                if text.is_empty() {
                    text = clean_text(b.get("text").and_then(Value::as_str).unwrap_or(""));
                }
            }
            Some("tool_use") | Some("server_tool_use") => tools.push(
                b.get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("tool")
                    .to_string(),
            ),
            Some("thinking") | Some("redacted_thinking") => thinking = true,
            _ => {}
        }
    }
    let out = match (text.is_empty(), tools.is_empty()) {
        (false, true) => text,
        (false, false) => format!("{} → {}", clip(&text, 240), name_list(&tools)),
        (true, false) => format!("→ {}", name_list(&tools)),
        (true, true) if thinking => "[thinking]".to_string(),
        _ => String::new(),
    };
    preview(&out)
}

fn find_cwd(v: &Value) -> Option<String> {
    let mut candidates = texts_of(v.get("system"));
    if let Some(msgs) = v.get("messages").and_then(Value::as_array) {
        for m in msgs.iter().take(2) {
            candidates.extend(texts_of(m.get("content")));
        }
    }
    candidates.into_iter().find_map(|t| {
        cwd_re()
            .captures(t)
            .map(|c| clip(&redact_text(c[1].trim()), 300))
            .filter(|s| !s.is_empty())
    })
}

const TITLE_OPENERS: [&str; 3] = [
    "You are naming a coding session",
    "Generate a concise, sentence-case title",
    "Analyze if this message indicates a new conversation topic",
];
const COMPACT_TASK: &str = "Your task is to create a detailed summary of";

fn purpose_of(v: &Value, has_cwd: bool) -> Purpose {
    let msgs = v
        .get("messages")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let system = texts_of(v.get("system"));
    let last_user = msgs
        .iter()
        .rev()
        .find(|m| role(m) == Some("user"))
        .map(|m| texts_of(m.get("content")))
        .unwrap_or_default();
    let no_tools = v
        .get("tools")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty);

    if no_tools
        && system.is_empty()
        && msgs.len() == 1
        && last_user == ["quota"]
        && v.get("max_tokens").and_then(Value::as_u64) == Some(1)
    {
        return Purpose::Quota;
    }
    let answers_with_title = v
        .pointer("/output_config/format/schema/properties")
        .and_then(Value::as_object)
        .is_some_and(|p| p.contains_key("title"));
    let asks_for_title = system
        .iter()
        .any(|t| TITLE_OPENERS.iter().any(|o| t.trim_start().starts_with(o)));
    if no_tools && (answers_with_title || asks_for_title) {
        return Purpose::Title;
    }
    if last_user
        .iter()
        .any(|t| t.trim_start().starts_with("[SUGGESTION MODE:"))
    {
        return Purpose::Suggestion;
    }
    if last_user
        .iter()
        .any(|t| t.find(COMPACT_TASK).is_some_and(|at| at < 600))
    {
        return Purpose::Compact;
    }
    let billing = system
        .iter()
        .find(|t| t.trim_start().starts_with("x-anthropic-billing-header:"));
    if billing.is_some_and(|t| t.contains("cc_is_subagent=true")) {
        return Purpose::Subagent;
    }
    let claude_code = billing.is_some()
        || system.iter().any(|t| {
            let t = t.trim_start();
            t.starts_with("You are Claude Code") || t.starts_with("You are a Claude agent")
        });
    let one_turn = msgs.iter().all(|m| role(m) != Some("assistant"));
    if claude_code && no_tools && one_turn && !has_cwd {
        return Purpose::Helper;
    }
    Purpose::Chat
}

pub fn title_from(message: &Value) -> Option<String> {
    let text = texts_of(message.get("content")).concat();
    let v: Value = serde_json::from_str(text.trim()).ok()?;
    let title = redact_text(&collapse_ws(v.get("title")?.as_str()?));
    (!title.is_empty()).then(|| clip(&title, TITLE_CHARS))
}

pub fn model_name(id: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    let re = R.get_or_init(|| {
        Regex::new(concat!(
            r"^(?:[\w.\-]+[./])?claude-(?:(\d{1,2}(?:-\d{1,2})?)-)?([a-z]+)",
            r"(?:-(\d{1,2}(?:-\d{1,2})?))?(?:[-@]\d{8}|-latest)?(?:-v\d+(?::\d+)?)?(\[\w+\])?$",
        ))
        .unwrap()
    });
    let Some(c) = re.captures(id.trim()) else {
        return id.to_string();
    };
    let Some(version) = c.get(3).or_else(|| c.get(1)) else {
        return id.to_string();
    };
    let family = &c[2];
    let mut name = family[..1].to_uppercase();
    name.push_str(&family[1..]);
    name.push(' ');
    name.push_str(&version.as_str().replace('-', "."));
    if let Some(variant) = c.get(4) {
        name.push(' ');
        name.push_str(variant.as_str());
    }
    name
}

#[derive(Clone, Debug, Default)]
pub struct ResponseInfo {
    pub usage: Option<Usage>,
    pub stop_reason: Option<String>,
    pub preview: String,
    pub error: Option<String>,
    pub message: Option<Value>,
    pub events: usize,
}

pub fn analyze_response(body: &[u8], is_sse: bool) -> ResponseInfo {
    let mut info = ResponseInfo::default();
    let text = String::from_utf8_lossy(body);
    let message = if is_sse {
        let a = sse::assemble(&sse::parse(&text));
        info.error = a.error;
        info.events = a.events;
        a.message
    } else if let Ok(v) = serde_json::from_str::<Value>(&text) {
        v
    } else {
        info.preview = preview(&collapse_ws(&text));
        return info;
    };
    match message.get("type").and_then(Value::as_str) {
        Some("error") => {
            let e = message.get("error").unwrap_or(&message);
            info.error = Some(sse::error_text(e));
        }
        Some("message") => {
            info.usage = message.get("usage").and_then(Usage::read);
            info.stop_reason = message
                .get("stop_reason")
                .and_then(Value::as_str)
                .map(str::to_string);
            info.preview = message_preview(&message);
        }
        _ => info.usage = Usage::read(&message),
    }
    info.error = info.error.as_deref().map(redact_text);
    info.message = Some(message);
    info
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SeqCmp {
    pub a: usize,
    pub b: usize,
    pub first_diff: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolsCmp {
    pub a: usize,
    pub b: usize,
    pub first_diff: Option<usize>,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParamChange {
    pub key: String,
    pub a: Option<String>,
    pub b: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CacheBreak {
    pub section: String,
    pub index: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Structure {
    pub model: [Option<String>; 2],
    pub tools: ToolsCmp,
    pub system: SeqCmp,
    pub messages: SeqCmp,
    pub params: Vec<ParamChange>,
    pub cache_break: Option<CacheBreak>,
}

fn without_cache_control(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.iter()
                .filter(|(k, _)| k.as_str() != "cache_control")
                .map(|(k, x)| (k.clone(), without_cache_control(x)))
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(without_cache_control).collect()),
        other => other.clone(),
    }
}

fn system_blocks(v: &Value) -> Vec<Value> {
    match v.get("system") {
        Some(Value::String(s)) => vec![json!({"type": "text", "text": s})],
        Some(Value::Array(a)) => a.iter().map(without_cache_control).collect(),
        _ => Vec::new(),
    }
}

fn messages_of(v: &Value) -> Vec<Value> {
    let mut msgs = array_of(v, "messages");
    for m in &mut msgs {
        if let Some(content) = m.get_mut("content")
            && let Value::String(s) = content
        {
            *content = json!([{"type": "text", "text": s}]);
        }
    }
    msgs
}

fn array_of(v: &Value, key: &str) -> Vec<Value> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|a| a.iter().map(without_cache_control).collect())
        .unwrap_or_default()
}

fn seq_cmp(a: &[Value], b: &[Value]) -> SeqCmp {
    SeqCmp {
        a: a.len(),
        b: b.len(),
        first_diff: a.iter().zip(b.iter()).position(|(x, y)| x != y),
    }
}

const PARAM_CHARS: usize = 200;

fn changed_values(a: Option<&Value>, b: Option<&Value>) -> [Option<String>; 2] {
    let full = |v: &Value| match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let (a, b) = (a.map(full), b.map(full));
    let same = match (&a, &b) {
        (Some(a), Some(b)) => a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count(),
        _ => 0,
    };
    let skip = if same > PARAM_CHARS / 4 { same - 20 } else { 0 };
    [a, b].map(|v| {
        v.map(|s| match s.char_indices().nth(skip) {
            Some((i, _)) if skip > 0 => format!("…{}", clip(&s[i..], PARAM_CHARS)),
            _ => clip(&s, PARAM_CHARS),
        })
    })
}

pub fn compare_structure(a: &Value, b: &Value) -> Structure {
    let model = [
        a.get("model").and_then(Value::as_str).map(str::to_string),
        b.get("model").and_then(Value::as_str).map(str::to_string),
    ];

    let (ta, tb) = (array_of(a, "tools"), array_of(b, "tools"));
    let tool_name = |t: &Value| {
        t.get("name")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_string()
    };
    let names_a: BTreeSet<String> = ta.iter().map(tool_name).collect();
    let names_b: BTreeSet<String> = tb.iter().map(tool_name).collect();
    let changed = ta
        .iter()
        .filter_map(|x| {
            let name = tool_name(x);
            tb.iter()
                .find(|y| tool_name(y) == name)
                .filter(|y| *y != x)
                .map(|_| name)
        })
        .collect();
    let tseq = seq_cmp(&ta, &tb);
    let tools = ToolsCmp {
        a: ta.len(),
        b: tb.len(),
        first_diff: tseq
            .first_diff
            .or_else(|| (ta.len() != tb.len()).then(|| ta.len().min(tb.len()))),
        added: names_b.difference(&names_a).cloned().collect(),
        removed: names_a.difference(&names_b).cloned().collect(),
        changed,
    };

    let mut system = seq_cmp(&system_blocks(a), &system_blocks(b));
    if system.first_diff.is_none() && system.a != system.b {
        system.first_diff = Some(system.a.min(system.b));
    }
    let messages = seq_cmp(&messages_of(a), &messages_of(b));

    let skip = ["model", "system", "messages", "tools"];
    let keys: BTreeSet<&String> = a
        .as_object()
        .into_iter()
        .chain(b.as_object())
        .flat_map(|m| m.keys())
        .filter(|k| !skip.contains(&k.as_str()))
        .collect();
    let params: Vec<ParamChange> = keys
        .into_iter()
        .filter_map(|k| {
            let (x, y) = (a.get(k), b.get(k));
            (x != y).then(|| {
                let [a, b] = changed_values(x, y);
                ParamChange {
                    key: k.clone(),
                    a,
                    b,
                }
            })
        })
        .collect();

    let cache_break = if model[0] != model[1] {
        Some(CacheBreak {
            section: "model".into(),
            index: None,
        })
    } else if let Some(i) = tools.first_diff {
        Some(CacheBreak {
            section: "tools".into(),
            index: Some(i),
        })
    } else if let Some(i) = system.first_diff {
        Some(CacheBreak {
            section: "system".into(),
            index: Some(i),
        })
    } else if let Some(p) = params
        .iter()
        .find(|p| p.key == "tool_choice" || p.key == "thinking")
    {
        Some(CacheBreak {
            section: p.key.clone(),
            index: None,
        })
    } else {
        messages.first_diff.map(|i| CacheBreak {
            section: "messages".into(),
            index: Some(i),
        })
    };

    Structure {
        model,
        tools,
        system,
        messages,
        params,
        cache_break,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_skips_system_reminders() {
        let v = json!({"model": "m", "messages": [
            {"role": "user", "content": [
                {"type": "text", "text": "<system-reminder>\nbig context\n</system-reminder>"},
                {"type": "text", "text": "  fix the   bug\nplease "}
            ]}
        ]});
        let info = analyze_request_value(&v);
        assert_eq!(info.preview, "fix the bug please");
        assert_eq!(info.n_messages, 1);
    }

    #[test]
    fn preview_skips_reminders_with_attributes_and_masks_secrets() {
        let v = json!({"messages": [{"role": "user", "content": [
            {"type": "text", "text": "<system-reminder id=\"a1\">context</system-reminder>use sk-ant-api03-ABCDEFGHIJKLMNOP"}
        ]}]});
        assert_eq!(
            analyze_request_value(&v).preview,
            format!("use {}", crate::redact::SECRET)
        );
    }

    fn cc_system(rest: &str, extra: &str) -> Value {
        json!([
            {"type": "text", "text": format!("x-anthropic-billing-header: cc_version=2.1.356.8a5; cc_entrypoint=cli;{extra}")},
            {"type": "text", "text": "You are Claude Code, Anthropic's official CLI for Claude."},
            {"type": "text", "text": rest}
        ])
    }

    #[test]
    fn tells_claude_codes_own_requests_from_the_chat() {
        let purpose = |v: Value| analyze_request_value(&v).purpose;
        let user = |t: &str| json!({"role": "user", "content": [{"type": "text", "text": t}]});
        let tools = json!([{"name": "Bash"}]);

        let quota = json!({"model": "claude-haiku-4-5-20251001", "max_tokens": 1,
            "messages": [{"role": "user", "content": "quota"}], "metadata": {"user_id": "x"}});
        assert_eq!(purpose(quota.clone()), Purpose::Quota);
        let mut asked = quota;
        asked["max_tokens"] = json!(1024);
        assert_eq!(purpose(asked), Purpose::Chat, "a person may type that too");

        assert_eq!(
            purpose(json!({"tools": [], "system": cc_system("Name it.", ""),
                "output_config": {"format": {"type": "json_schema", "schema": {"properties": {"title": {"type": "string"}}}}},
                "messages": [user("<session>\nfix it\n</session>")]})),
            Purpose::Title
        );
        assert_eq!(
            purpose(
                json!({"system": cc_system("You are naming a coding session so the user can pick it.", ""),
                "messages": [user("x")]})
            ),
            Purpose::Title
        );

        let env = "# Environment\n - Primary working directory: /home/me/app";
        let chat = |last: &str| {
            json!({"tools": tools, "system": cc_system(env, ""), "messages": [
                user("hi"), {"role": "assistant", "content": "hello"}, user(last)
            ]})
        };
        assert_eq!(purpose(chat("fix the bug")), Purpose::Chat);
        assert_eq!(
            purpose(chat("[SUGGESTION MODE: Suggest what the user might type.]")),
            Purpose::Suggestion
        );
        assert_eq!(
            purpose(chat(
                "CRITICAL: Respond with TEXT ONLY.\n\nYour task is to create a detailed summary of the conversation so far."
            )),
            Purpose::Compact
        );

        assert_eq!(
            purpose(
                json!({"tools": tools, "system": cc_system("You are a file search specialist.", " cc_is_subagent=true;"),
                "messages": [user("find it")]})
            ),
            Purpose::Subagent
        );
        assert_eq!(
            purpose(
                json!({"system": cc_system("Extract the file paths.", ""), "messages": [user("ls")]})
            ),
            Purpose::Helper
        );
        assert_eq!(
            purpose(json!({"system": cc_system(env, ""), "messages": [user("hi")]})),
            Purpose::Chat,
            "a chat started without tools still knows where it runs"
        );
        assert_eq!(
            purpose(json!({"system": "Be brief.", "messages": [user("hi")]})),
            Purpose::Chat,
            "other clients have no errands to run"
        );
    }

    #[test]
    fn reads_the_session_title_from_the_answer() {
        let m = json!({"content": [{"type": "text", "text": "{\"title\":\"Fix login  bug\"}"}]});
        assert_eq!(title_from(&m).as_deref(), Some("Fix login bug"));
        assert_eq!(title_from(&json!({"content": "not json"})), None);
        assert_eq!(title_from(&json!({"content": "{\"title\":\"\"}"})), None);
    }

    #[test]
    fn model_ids_become_names() {
        for (id, name) in [
            ("claude-opus-5-6", "Opus 5.6"),
            ("claude-haiku-4-5-20251001", "Haiku 4.5"),
            ("claude-sonnet-4-20250514", "Sonnet 4"),
            ("claude-3-5-sonnet-20241022", "Sonnet 3.5"),
            ("claude-3-7-sonnet-latest", "Sonnet 3.7"),
            ("claude-opus-5-6[1m]", "Opus 5.6 [1m]"),
            ("us.anthropic.claude-opus-4-1-20250805-v1:0", "Opus 4.1"),
            ("claude-opus-4-1@20250805", "Opus 4.1"),
            ("claude-test", "claude-test"),
            ("claude-instant-1.2", "claude-instant-1.2"),
            ("some-other-model", "some-other-model"),
        ] {
            assert_eq!(model_name(id), name, "{id}");
        }
    }

    #[test]
    fn preview_names_tool_results() {
        let v = json!({"messages": [
            {"role": "user", "content": "go"},
            {"role": "assistant", "content": [
                {"type": "tool_use", "id": "a", "name": "Bash", "input": {}},
                {"type": "tool_use", "id": "b", "name": "Read", "input": {}}
            ]},
            {"role": "user", "content": [
                {"type": "tool_result", "tool_use_id": "a", "content": "ok"},
                {"type": "tool_result", "tool_use_id": "b", "content": "ok"}
            ]}
        ]});
        assert_eq!(analyze_request_value(&v).preview, "↳ Bash, Read");
    }

    #[test]
    fn finds_cwd_in_environment_section() {
        let v = json!({"system": [
            {"type": "text", "text": "You are Claude Code."},
            {"type": "text", "text": "# Environment\n - Primary working directory: C:\\Users\\me\\proj\n - Platform: win32"}
        ], "messages": []});
        assert_eq!(find_cwd(&v).as_deref(), Some(r"C:\Users\me\proj"));
        let v = json!({"system": "x", "messages": [{"role": "user", "content": "Working directory: /home/me/app\n"}]});
        assert_eq!(find_cwd(&v).as_deref(), Some("/home/me/app"));
        let v = json!({"system": "Working directory: /srv/me@host.io/app"});
        assert_eq!(
            find_cwd(&v).unwrap(),
            format!("/srv/{}/app", crate::redact::EMAIL)
        );
    }

    #[test]
    fn message_preview_shows_text_then_tools() {
        let m = json!({"content": [
            {"type": "thinking", "thinking": "hmm"},
            {"type": "text", "text": "Checking the files."},
            {"type": "tool_use", "name": "Glob", "input": {}}
        ]});
        assert_eq!(message_preview(&m), "Checking the files. → Glob");
        assert_eq!(
            message_preview(&json!({"content": [{"type": "thinking", "thinking": "x"}]})),
            "[thinking]"
        );
    }

    #[test]
    fn json_error_response_is_reported() {
        let info = analyze_response(
            br#"{"type":"error","error":{"type":"rate_limit_error","message":"slow down"}}"#,
            false,
        );
        assert_eq!(info.error.as_deref(), Some("rate_limit_error: slow down"));

        let info = analyze_response(
            br#"{"type":"error","error":{"message":"wrong key sk-ant-api03-ABCDEFGHIJKL"}}"#,
            false,
        );
        assert_eq!(
            info.error.unwrap(),
            format!("error: wrong key {}", crate::redact::SECRET)
        );
    }

    #[test]
    fn count_tokens_response_sets_input_tokens() {
        let info = analyze_response(br#"{"input_tokens": 1234}"#, false);
        assert_eq!(info.usage.unwrap().input_tokens, Some(1234));
    }

    #[test]
    fn structure_finds_cache_break_and_ignores_cache_control() {
        let a = json!({
            "model": "m", "max_tokens": 100,
            "tools": [{"name": "Bash", "description": "run"}],
            "system": [{"type": "text", "text": "sys", "cache_control": {"type": "ephemeral"}}],
            "messages": [
                {"role": "user", "content": [{"type": "text", "text": "hi", "cache_control": {"type": "ephemeral"}}]}
            ]
        });
        let mut b = a.clone();
        b["system"][0]
            .as_object_mut()
            .unwrap()
            .remove("cache_control");
        b["messages"][0]["content"][0]
            .as_object_mut()
            .unwrap()
            .remove("cache_control");
        b["messages"]
            .as_array_mut()
            .unwrap()
            .push(json!({"role": "assistant", "content": "yo"}));
        let s = compare_structure(&a, &b);
        assert_eq!(s.cache_break, None, "appending messages keeps the prefix");
        assert_eq!(
            s.messages,
            SeqCmp {
                a: 1,
                b: 2,
                first_diff: None
            }
        );

        b["system"][0]["text"] = json!("changed");
        b["max_tokens"] = json!(200);
        b["tools"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name": "Edit"}));
        let s = compare_structure(&a, &b);
        assert_eq!(
            s.cache_break,
            Some(CacheBreak {
                section: "tools".into(),
                index: Some(1)
            })
        );
        assert_eq!(s.tools.added, vec!["Edit"]);
        assert_eq!(s.system.first_diff, Some(0));
        assert_eq!(s.params[0].key, "max_tokens");
    }

    #[test]
    fn long_parameters_are_cut_around_their_difference() {
        let safeguards =
            |last: &str| json!({"safeguards": [{"context": "x".repeat(900), "last": last}]});
        let s = compare_structure(&safeguards("one"), &safeguards("two"));
        let (a, b) = (
            s.params[0].a.clone().unwrap(),
            s.params[0].b.clone().unwrap(),
        );
        assert!(a.starts_with('…') && a.contains("\"last\":\"one\""), "{a}");
        assert!(b.starts_with('…') && b.contains("\"last\":\"two\""), "{b}");

        let s = compare_structure(
            &json!({"note": "ж".repeat(300)}),
            &json!({"note": "ж".repeat(320)}),
        );
        assert_eq!(
            s.params[0].a.as_deref(),
            Some(format!("…{}", "ж".repeat(20)).as_str())
        );
        assert_eq!(
            s.params[0].b.as_deref(),
            Some(format!("…{}", "ж".repeat(40)).as_str())
        );

        let s = compare_structure(&json!({"max_tokens": 1}), &json!({}));
        assert_eq!(
            (s.params[0].a.as_deref(), s.params[0].b.as_deref()),
            (Some("1"), None)
        );
    }

    #[test]
    fn string_and_single_block_content_are_the_same_message() {
        let a = json!({"messages": [
            {"role": "system", "content": [{"type": "text", "text": "note", "cache_control": {"type": "ephemeral"}}]}
        ]});
        let b = json!({"messages": [{"role": "system", "content": "note"}]});
        assert_eq!(compare_structure(&a, &b).cache_break, None);
        let c = json!({"messages": [{"role": "system", "content": "another note"}]});
        assert_eq!(compare_structure(&a, &c).messages.first_diff, Some(0));
    }
}
