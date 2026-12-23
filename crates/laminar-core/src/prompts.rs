use std::borrow::Cow;
use std::ops::Range;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::Source;
use crate::message::{block_type, role, text_blocks};
use crate::text::{clip, collapse_ws};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "at", rename_all = "snake_case")]
pub enum Place {
    System {
        index: usize,
    },
    Message {
        index: usize,
        block: usize,
    },
    Reminder {
        index: usize,
        block: usize,
        nth: usize,
    },
}

impl Place {
    pub fn source(self) -> Source {
        match self {
            Self::System { .. } => Source::System,
            Self::Message { .. } => Source::Message,
            Self::Reminder { .. } => Source::Reminder,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptKind {
    Billing,
    Identity,
    Instructions,
    Message,
    Reminder,
}

#[derive(Clone, Debug)]
pub struct Prompt {
    pub place: Place,
    pub kind: PromptKind,
    pub text: String,
    pub cache: Option<String>,
    pub tools: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PromptHead {
    pub place: Place,
    pub kind: PromptKind,
    pub title: String,
    pub chars: usize,
    pub cache: Option<String>,
    pub tools: Vec<String>,
    pub parts: Vec<PartHead>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PartHead {
    pub title: String,
    pub key: Option<Cow<'static, str>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub level: usize,
    pub title: String,
    pub key: Option<&'static str>,
    pub range: Range<usize>,
}

const PARTS: &[(&str, &str)] = &[
    ("agents", "Available agent types for the Agent tool:"),
    ("auto_mode", "While auto mode is active:"),
    ("date", "Today's date is"),
    (
        "deferred_tools",
        "The following deferred tools are now available via ToolSearch",
    ),
    ("git_status", "gitStatus:"),
    (
        "mcp_connecting",
        "The following MCP servers are still connecting",
    ),
    ("model", "You are powered by the model named"),
    ("new_tools", "The following tools just became available"),
    ("notification", "[SYSTEM NOTIFICATION - NOT USER INPUT]"),
    (
        "skills",
        "The following skills are available for use with the Skill tool:",
    ),
    (
        "tools_gone",
        "The following deferred tools are no longer available",
    ),
    (
        "tools_gone",
        "Definitions of the following tools were loaded earlier",
    ),
    ("tools_gone", "The following tools are no longer available"),
    ("ultracode", "Ultracode is on:"),
];

const HEADINGS: &[(&str, &str)] = &[
    ("environment", "# Environment"),
    ("mcp_instructions", "# MCP Server Instructions"),
];

const START_CHARS: usize = 80;
const START_MIN: usize = 12;
const TITLE_CHARS: usize = 120;

fn reminder_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?s)<system-reminder(?:\s[^>]*)?>(.*?)</system-reminder>").unwrap()
    })
}

fn heading_level(line: &str) -> Option<usize> {
    let n = line.bytes().take_while(|b| *b == b'#').count();
    let rest = &line[n..];
    ((1..=6).contains(&n) && rest.starts_with([' ', '\t']) && !rest.trim().is_empty()).then_some(n)
}

fn first_line(text: &str) -> &str {
    text.lines().find(|l| !l.trim().is_empty()).unwrap_or("")
}

fn known_part(line: &str) -> Option<(&'static str, &'static str)> {
    PARTS
        .iter()
        .find(|(_, start)| line.starts_with(start))
        .copied()
}

pub fn title_of(text: &str) -> String {
    let line = collapse_ws(first_line(text));
    let line = match heading_level(&line) {
        Some(n) => line[n..].trim_start(),
        None => line.as_str(),
    };
    clip(line, TITLE_CHARS)
}

pub fn start_of(text: &str) -> String {
    let line = collapse_ws(first_line(text));
    if heading_level(&line).is_some() {
        return line;
    }
    if let Some((_, start)) = known_part(&line) {
        return start.to_string();
    }
    let mut end = line
        .char_indices()
        .nth(START_CHARS)
        .map_or(line.len(), |(i, _)| i);
    if let Some(digit) = line[..end].find(|c: char| c.is_ascii_digit()) {
        end = digit;
    }
    if end == line.len() {
        return line;
    }
    let word = line[..end].rfind(' ').unwrap_or(0);
    let cut = if word >= START_MIN { word } else { end };
    let cut = if cut >= START_MIN { cut } else { line.len() };
    line[..cut].trim_end().to_string()
}

pub fn starts_like(text: &str, starts: &str) -> bool {
    let want = collapse_ws(starts);
    if want.is_empty() {
        return false;
    }
    if heading_level(&want).is_some() {
        return collapse_ws(first_line(text)) == want;
    }
    let mut have = String::with_capacity(want.len() + 32);
    for word in text.split_whitespace() {
        if !have.is_empty() {
            have.push(' ');
        }
        have.push_str(word);
        if have.len() >= want.len() {
            break;
        }
    }
    have.starts_with(&want)
}

pub fn sections(text: &str) -> Vec<Section> {
    struct Mark {
        at: usize,
        level: usize,
        title: String,
        key: Option<&'static str>,
    }
    let mut marks: Vec<Mark> = Vec::new();
    let mut fenced = false;
    let mut after_blank = true;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let trimmed = line.trim();
        let code = trimmed.starts_with("```") || trimmed.starts_with("~~~");
        if code {
            fenced = !fenced;
        }
        let paragraph = after_blank;
        after_blank = trimmed.is_empty();
        if fenced || code || trimmed.is_empty() {
            continue;
        }
        let line = line.trim_end();
        if let Some(level) = heading_level(line) {
            let key = HEADINGS
                .iter()
                .find(|(_, h)| collapse_ws(line) == *h)
                .map(|(k, _)| *k);
            marks.push(Mark {
                at: start,
                level,
                title: title_of(line),
                key,
            });
        } else if paragraph && let Some((key, _)) = known_part(line) {
            marks.push(Mark {
                at: start,
                level: 1,
                title: title_of(line),
                key: Some(key),
            });
        }
    }
    let Some(first) = marks.first().map(|m| m.at) else {
        return Vec::new();
    };
    if !text[..first].trim().is_empty() {
        marks.insert(
            0,
            Mark {
                at: 0,
                level: 1,
                title: title_of(&text[..first]),
                key: None,
            },
        );
    } else {
        marks[0].at = 0;
    }

    let mut out: Vec<Section> = Vec::with_capacity(marks.len());
    let mut open: Vec<usize> = Vec::new();
    for (i, m) in marks.iter().enumerate() {
        while open.last().is_some_and(|l| *l >= m.level) {
            open.pop();
        }
        open.push(m.level);
        let end = marks[i + 1..]
            .iter()
            .find(|n| n.level <= m.level)
            .map_or(text.len(), |n| n.at);
        out.push(Section {
            level: open.len(),
            title: m.title.clone(),
            key: m.key,
            range: m.at..end,
        });
    }
    out
}

fn cache_ttl(b: &Value) -> Option<String> {
    let c = b.get("cache_control")?.as_object()?;
    let ttl = c.get("ttl").and_then(Value::as_str).unwrap_or("5m");
    Some(ttl.to_string())
}

fn kind_of(place: Place, text: &str) -> PromptKind {
    match place {
        Place::System { .. } => {
            let t = text.trim();
            if t.starts_with("x-anthropic-billing-header:") {
                PromptKind::Billing
            } else if t.len() <= 300
                && !t.contains('\n')
                && (t.starts_with("You are Claude Code") || t.starts_with("You are a Claude agent"))
            {
                PromptKind::Identity
            } else {
                PromptKind::Instructions
            }
        }
        Place::Message { .. } => PromptKind::Message,
        Place::Reminder { .. } => PromptKind::Reminder,
    }
}

fn added_tools(content: &Value) -> Vec<String> {
    let Some(blocks) = content.as_array() else {
        return Vec::new();
    };
    blocks
        .iter()
        .filter(|b| block_type(b) == Some("tool_addition"))
        .filter_map(|b| {
            let tool = b.get("tool")?;
            let tool = tool.get("definition").unwrap_or(tool);
            let name = tool.get("name").or_else(|| tool.get("tool_name"))?;
            name.as_str().map(str::to_string)
        })
        .collect()
}

struct Found<'v> {
    place: Place,
    text: &'v str,
    block: Option<&'v Value>,
    content: Option<&'v Value>,
}

fn walk(v: &Value) -> Vec<Found<'_>> {
    let mut out = Vec::new();
    for (index, text, block) in v.get("system").map(text_blocks).unwrap_or_default() {
        out.push(Found {
            place: Place::System { index },
            text,
            block,
            content: None,
        });
    }
    let messages = v.get("messages").and_then(Value::as_array);
    for (index, m) in messages.into_iter().flatten().enumerate() {
        let Some(content) = m.get("content") else {
            continue;
        };
        match role(m) {
            Some("system") => {
                let mut whole = Some(content);
                for (block, text, b) in text_blocks(content) {
                    out.push(Found {
                        place: Place::Message { index, block },
                        text,
                        block: b,
                        content: whole.take(),
                    });
                }
            }
            Some("user") => {
                for (block, text, _) in text_blocks(content) {
                    for (nth, c) in reminder_re().captures_iter(text).enumerate() {
                        out.push(Found {
                            place: Place::Reminder { index, block, nth },
                            text: c.get(1).expect("the group always takes part").as_str(),
                            block: None,
                            content: None,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    out
}

pub fn collect(v: &Value) -> Vec<Prompt> {
    walk(v)
        .into_iter()
        .map(|f| Prompt {
            place: f.place,
            kind: kind_of(f.place, f.text),
            text: f.text.to_string(),
            cache: f.block.and_then(cache_ttl),
            tools: f.content.map(added_tools).unwrap_or_default(),
        })
        .collect()
}

pub fn texts(v: &Value) -> Vec<(Place, &str)> {
    walk(v).into_iter().map(|f| (f.place, f.text)).collect()
}

pub fn rewrite(v: &mut Value, f: &mut dyn FnMut(Place, &str) -> Option<String>) -> bool {
    let mut changed = false;
    let mut on_text = |place: Place, t: &mut String| {
        if let Some(new) = f(place, t)
            && new != *t
        {
            *t = new;
            changed = true;
        }
    };
    if let Some(content) = v.get_mut("system") {
        each_text(content, &mut |index, t| on_text(Place::System { index }, t));
    }
    let messages = v.get_mut("messages").and_then(Value::as_array_mut);
    for (index, m) in messages.into_iter().flatten().enumerate() {
        let system = match role(m) {
            Some("system") => true,
            Some("user") => false,
            _ => continue,
        };
        let mut on_block = |block: usize, t: &mut String| {
            if system {
                on_text(Place::Message { index, block }, t);
                return;
            }
            if !t.contains("<system-reminder") {
                return;
            }
            let mut out = String::new();
            let mut done = 0;
            for (nth, c) in reminder_re().captures_iter(t).enumerate() {
                let inner = c.get(1).expect("the group always takes part");
                let mut text = inner.as_str().to_string();
                on_text(Place::Reminder { index, block, nth }, &mut text);
                if text != inner.as_str() {
                    out.push_str(&t[done..inner.start()]);
                    out.push_str(&text);
                    done = inner.end();
                }
            }
            if done > 0 {
                out.push_str(&t[done..]);
                *t = out;
            }
        };
        if let Some(content) = m.get_mut("content") {
            each_text(content, &mut on_block);
        }
    }
    changed
}

fn each_text(content: &mut Value, f: &mut dyn FnMut(usize, &mut String)) {
    match content {
        Value::String(s) => f(0, s),
        Value::Array(blocks) => {
            for (i, b) in blocks.iter_mut().enumerate() {
                if block_type(b) == Some("text")
                    && let Some(Value::String(t)) = b.get_mut("text")
                {
                    f(i, t);
                }
            }
        }
        _ => {}
    }
}

const EMPTIED: &str = "[removed]";

fn is_blank_text(b: &Value) -> bool {
    block_type(b) == Some("text")
        && b.get("text")
            .and_then(Value::as_str)
            .is_some_and(|t| t.trim().is_empty())
}

fn drop_empty_reminders(t: &mut String) {
    if !t.contains("<system-reminder") {
        return;
    }
    let mut out = String::new();
    let mut done = 0;
    for c in reminder_re().captures_iter(t) {
        if !c[1].trim().is_empty() {
            continue;
        }
        let tag = c.get(0).expect("the whole match");
        out.push_str(&t[done..tag.start()]);
        done = tag.end();
        if out.is_empty() || out.ends_with('\n') {
            let rest = &t[done..];
            done += rest.len() - rest.trim_start().len();
        }
    }
    if done > 0 {
        out.push_str(&t[done..]);
        *t = out;
    }
}

fn set_cache(b: &mut Value, mark: Value) {
    if let Value::Object(b) = b {
        b.entry("cache_control").or_insert(mark);
    }
}

fn hand_over_cache(mark: Value, blocks: &mut [Value]) -> bool {
    let carrier = blocks.iter_mut().rev().find(|b| {
        matches!(
            block_type(b),
            Some("text" | "image" | "document" | "tool_use" | "tool_result")
        )
    });
    carrier.map(|b| set_cache(b, mark)).is_some()
}

#[derive(Default)]
struct Dropped {
    empty: bool,
    orphan: Option<Value>,
}

fn drop_blank(content: &mut Value) -> Dropped {
    let blocks = match content {
        Value::String(s) => {
            return Dropped {
                empty: s.trim().is_empty(),
                orphan: None,
            };
        }
        Value::Array(blocks) if !blocks.is_empty() => blocks,
        _ => return Dropped::default(),
    };
    let mut orphan = None;
    let mut i = 0;
    while i < blocks.len() {
        if !is_blank_text(&blocks[i]) {
            i += 1;
            continue;
        }
        let gone = blocks.remove(i);
        if let Some(mark) = gone.get("cache_control").filter(|m| !m.is_null())
            && !hand_over_cache(mark.clone(), &mut blocks[..i])
        {
            orphan = Some(mark.clone());
        }
    }
    Dropped {
        empty: blocks.is_empty(),
        orphan,
    }
}

fn tidy_tool_results(content: &mut Value) -> bool {
    let mut replaced = false;
    for b in content.as_array_mut().into_iter().flatten() {
        if block_type(b) != Some("tool_result") {
            continue;
        }
        let Some(answer) = b.get_mut("content") else {
            continue;
        };
        let Dropped { empty, orphan } = drop_blank(answer);
        if empty && b.get("is_error") == Some(&Value::Bool(true)) {
            b["content"] = json!(EMPTIED);
            replaced = true;
        }
        if let Some(mark) = orphan {
            set_cache(b, mark);
        }
    }
    replaced
}

pub fn tidy(v: &mut Value) -> Vec<String> {
    let mut notes = Vec::new();
    let Some(body) = v.as_object_mut() else {
        return notes;
    };
    if body.get_mut("system").is_some_and(|s| drop_blank(s).empty) {
        body.shift_remove("system");
    }
    let Some(messages) = body.get_mut("messages").and_then(Value::as_array_mut) else {
        return notes;
    };
    let mut i = 0;
    while i < messages.len() {
        let system = role(&messages[i]) == Some("system");
        let m = &mut messages[i];
        let Some(content) = m.get_mut("content") else {
            i += 1;
            continue;
        };
        if !system {
            each_text(content, &mut |_, t| drop_empty_reminders(t));
            if tidy_tool_results(content) {
                notes.push(format!(
                    "an error of a tool in message #{i} became empty; sent as \"{EMPTIED}\""
                ));
            }
        }
        let Dropped { empty, orphan } = drop_blank(content);
        if !empty {
            i += 1;
            continue;
        }
        if system {
            let carries_more = m
                .as_object()
                .is_some_and(|o| o.keys().any(|k| k != "role" && k != "content"));
            if carries_more {
                m["content"] = json!([]);
                i += 1;
            } else {
                messages.remove(i);
            }
            if let Some(mark) = orphan
                && let Some(prev) = messages[..i]
                    .iter_mut()
                    .rev()
                    .find(|p| p.get("content").is_some_and(|c| *c != json!([])))
                && let Some(content) = prev.get_mut("content")
            {
                if let Value::String(s) = content {
                    *content = json!([{ "type": "text", "text": s }]);
                }
                if let Value::Array(blocks) = content {
                    hand_over_cache(mark, blocks);
                }
            }
        } else {
            m["content"] = match orphan {
                Some(mark) => json!([{ "type": "text", "text": EMPTIED, "cache_control": mark }]),
                None => json!(EMPTIED),
            };
            notes.push(format!("message #{i} became empty; sent as \"{EMPTIED}\""));
            i += 1;
        }
    }
    notes
}

pub fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

pub fn heads(v: &Value) -> Vec<PromptHead> {
    collect(v)
        .into_iter()
        .map(|p| PromptHead {
            place: p.place,
            kind: p.kind,
            title: title_of(&p.text),
            chars: utf16_len(&p.text),
            parts: sections(&p.text)
                .into_iter()
                .filter(|s| s.level == 1)
                .map(|s| PartHead {
                    title: s.title,
                    key: s.key.map(Cow::Borrowed),
                })
                .collect(),
            cache: p.cache,
            tools: p.tools,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Value {
        json!({
            "model": "claude-opus-5-6",
            "system": [
                {"type": "text", "text": "x-anthropic-billing-header: cc_version=2.1.356.8a5; cc_entrypoint=cli;"},
                {"type": "text", "text": "You are Claude Code, Anthropic's official CLI for Claude.", "cache_control": {"type": "ephemeral", "ttl": "1h"}},
                {"type": "text", "text": "\nYou are an agent.\n\n# Harness\n - Text is shown.\n\n# Memory\nNotes.\n\n```md\n# not a heading\n```\n\n## Files\nMore.\n\n# Environment\nWindows", "cache_control": {"type": "ephemeral", "ttl": "1h"}}
            ],
            "messages": [
                {"role": "user", "content": [
                    {"type": "text", "text": "<system-reminder>\nUse this context:\n# gitStatus\nclean\n</system-reminder>"},
                    {"type": "text", "text": "hi <system-reminder id=\"a1\">be brief</system-reminder>"}
                ]},
                {"role": "system", "output_config": {"effort": "medium"}, "content": [
                    {"type": "text", "text": "# Environment\ncwd: x\n\nYou are powered by the model named Opus 5.6.\n\nThe following skills are available for use with the Skill tool:\n\n- one: a\n- two: b\n\nToday's date is 2026-12-23."},
                    {"type": "tool_addition", "tool": {"type": "tool_definition", "definition": {"name": "Monitor", "description": "d", "input_schema": {}}}}
                ]},
                {"role": "assistant", "content": "hello"}
            ]
        })
    }

    #[test]
    fn finds_every_prompt_with_its_place_and_kind() {
        let ps = collect(&request());
        let got: Vec<(Place, PromptKind)> = ps.iter().map(|p| (p.place, p.kind)).collect();
        assert_eq!(
            got,
            vec![
                (Place::System { index: 0 }, PromptKind::Billing),
                (Place::System { index: 1 }, PromptKind::Identity),
                (Place::System { index: 2 }, PromptKind::Instructions),
                (
                    Place::Reminder {
                        index: 0,
                        block: 0,
                        nth: 0
                    },
                    PromptKind::Reminder
                ),
                (
                    Place::Reminder {
                        index: 0,
                        block: 1,
                        nth: 0
                    },
                    PromptKind::Reminder
                ),
                (Place::Message { index: 1, block: 0 }, PromptKind::Message),
            ]
        );
        assert_eq!(ps[0].cache, None);
        assert_eq!(ps[1].cache.as_deref(), Some("1h"));
        assert_eq!(ps[4].text, "be brief");
        assert_eq!(ps[5].tools, vec!["Monitor"]);
    }

    #[test]
    fn string_system_and_string_message_are_prompts_too() {
        let v = json!({"system": "Be kind.", "messages": [
            {"role": "user", "content": "hi"}, {"role": "system", "content": "Note."}
        ]});
        let ps = collect(&v);
        assert_eq!(ps.len(), 2);
        assert_eq!(ps[0].text, "Be kind.");
        assert_eq!(ps[1].place, Place::Message { index: 1, block: 0 });
    }

    #[test]
    fn sections_follow_headings_and_known_openers() {
        let ps = collect(&request());
        let show = |t: &str| -> Vec<(usize, String, Option<&'static str>)> {
            sections(t)
                .into_iter()
                .map(|s| (s.level, s.title, s.key))
                .collect()
        };
        assert_eq!(
            show(&ps[2].text),
            vec![
                (1, "You are an agent.".into(), None),
                (1, "Harness".into(), None),
                (1, "Memory".into(), None),
                (2, "Files".into(), None),
                (1, "Environment".into(), Some("environment")),
            ]
        );
        assert_eq!(
            show(&ps[5].text),
            vec![
                (1, "Environment".into(), Some("environment")),
                (
                    1,
                    "You are powered by the model named Opus 5.6.".into(),
                    Some("model")
                ),
                (
                    1,
                    "The following skills are available for use with the Skill tool:".into(),
                    Some("skills")
                ),
                (1, "Today's date is 2026-12-23.".into(), Some("date")),
            ]
        );
        assert!(sections("Just one paragraph.\n\nAnd another.").is_empty());
    }

    #[test]
    fn top_level_sections_cover_the_whole_text() {
        for p in collect(&request()) {
            let top: Vec<Section> = sections(&p.text)
                .into_iter()
                .filter(|s| s.level == 1)
                .collect();
            if top.is_empty() {
                continue;
            }
            assert_eq!(top[0].range.start, 0);
            assert_eq!(top.last().unwrap().range.end, p.text.len());
            for w in top.windows(2) {
                assert_eq!(w[0].range.end, w[1].range.start);
            }
        }
        let text = "# A\n\n## B\nx\n\n## C\ny\n\n# D\nz";
        let s = sections(text);
        assert_eq!(&text[s[0].range.clone()], "# A\n\n## B\nx\n\n## C\ny\n\n");
        assert_eq!(&text[s[1].range.clone()], "## B\nx\n\n");
    }

    #[test]
    fn starts_leave_out_what_varies() {
        assert_eq!(
            start_of("x-anthropic-billing-header: cc_version=2.1.356.8a5; cc_entrypoint=cli;"),
            "x-anthropic-billing-header:"
        );
        assert_eq!(start_of("Today's date is 2026-12-23."), "Today's date is");
        assert_eq!(start_of("\n##  Loading   tools\nbody"), "## Loading tools");
        assert_eq!(start_of("Be kind."), "Be kind.");
        let long = "You are an agent working with the user toward their goals, using your own judgment along the way.";
        let start = start_of(long);
        assert!(start.len() <= START_CHARS && long.starts_with(&start));
        assert!(!start.ends_with(' ') && long[start.len()..].starts_with(' '));
        assert_eq!(start_of("7 dwarfs"), "7 dwarfs", "nothing stable to keep");
    }

    #[test]
    fn starts_like_ignores_spacing_but_not_heading_ends() {
        assert!(starts_like("\nYou are  an\nagent.", "You are an agent"));
        assert!(!starts_like("You are", "You are an agent"));
        assert!(starts_like("#  Memory\nx", "# Memory"));
        assert!(!starts_like("# Memory use\nx", "# Memory"));
        assert!(!starts_like("anything", "  "));
    }

    #[test]
    fn rewrite_reaches_every_place_and_only_changes_what_it_is_told_to() {
        let mut v = request();
        let before = v.clone();
        assert!(!rewrite(&mut v, &mut |_, _| None));
        assert_eq!(v, before);
        let mut seen = Vec::new();
        let changed = rewrite(&mut v, &mut |place, text| {
            seen.push(place);
            matches!(place, Place::Reminder { block: 1, .. }).then(|| text.replace("brief", "long"))
        });
        assert!(changed);
        assert_eq!(
            seen,
            collect(&before).iter().map(|p| p.place).collect::<Vec<_>>(),
            "same places in the same order as collect()"
        );
        assert_eq!(
            v["messages"][0]["content"][1]["text"],
            "hi <system-reminder id=\"a1\">be long</system-reminder>"
        );
        assert_eq!(v["system"], before["system"]);
    }

    fn without(mut v: Value, pick: impl Fn(Place) -> bool) -> (Value, Vec<String>) {
        rewrite(&mut v, &mut |place, _| pick(place).then(String::new));
        let notes = tidy(&mut v);
        (v, notes)
    }

    #[test]
    fn removed_system_block_hands_its_cache_breakpoint_back() {
        let v = json!({"model": "m", "system": [
            {"type": "text", "text": "a"},
            {"type": "text", "text": "b", "cache_control": {"type": "ephemeral"}}
        ], "messages": []});
        let (v, notes) = without(v, |p| p == Place::System { index: 1 });
        assert_eq!(
            v["system"],
            json!([{"type": "text", "text": "a", "cache_control": {"type": "ephemeral"}}])
        );
        assert!(notes.is_empty());

        let (v, _) = without(request(), |p| p == Place::System { index: 2 });
        assert_eq!(v["system"].as_array().unwrap().len(), 2);
        assert_eq!(v["system"][1]["cache_control"]["ttl"], "1h");
    }

    #[test]
    fn a_system_left_without_blocks_disappears() {
        let (v, _) = without(request(), |p| matches!(p, Place::System { .. }));
        assert!(v.get("system").is_none());
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(
            keys,
            ["model", "messages"],
            "the other keys keep their order"
        );
        let (v, _) = without(json!({"system": "x", "messages": []}), |_| true);
        assert_eq!(v, json!({"messages": []}));
    }

    #[test]
    fn removed_message_goes_unless_it_carries_something_else() {
        let msg = |extra: Value| {
            let mut m = json!({"role": "system", "content": [
                {"type": "text", "text": "note", "cache_control": {"type": "ephemeral"}}
            ]});
            for (k, x) in extra.as_object().unwrap() {
                m[k] = x.clone();
            }
            json!({"messages": [{"role": "user", "content": "hi"}, m]})
        };
        let is_message = |p: Place| matches!(p, Place::Message { .. });

        let (v, notes) = without(msg(json!({})), is_message);
        assert_eq!(
            v,
            json!({"messages": [{"role": "user", "content": [
                {"type": "text", "text": "hi", "cache_control": {"type": "ephemeral"}}
            ]}]}),
            "the breakpoint moves to the message before"
        );
        assert!(notes.is_empty());

        let (v, _) = without(msg(json!({"output_config": {"effort": "low"}})), is_message);
        assert_eq!(v["messages"][1]["content"], json!([]));
        assert_eq!(v["messages"][1]["output_config"]["effort"], "low");

        let (v, _) = without(request(), is_message);
        let left = v["messages"][1]["content"].as_array().unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0]["type"], "tool_addition");
    }

    #[test]
    fn removed_reminder_takes_its_tags_along() {
        let (v, notes) = without(request(), |p| matches!(p, Place::Reminder { .. }));
        assert_eq!(
            v["messages"][0]["content"],
            json!([{"type": "text", "text": "hi "}])
        );
        assert!(notes.is_empty());

        let only = json!({"messages": [
            {"role": "user", "content": "<system-reminder>x</system-reminder>\n"},
            {"role": "assistant", "content": "ok"}
        ]});
        let (v, notes) = without(only, |_| true);
        assert_eq!(v["messages"][0]["content"], EMPTIED, "turns stay in place");
        assert_eq!(notes.len(), 1);
    }

    #[test]
    fn an_emptied_answer_of_a_tool_stays_valid() {
        let cache = json!({"type": "ephemeral"});
        let result = |content: Value, error: bool| {
            let mut b = json!({"type": "tool_result", "tool_use_id": "t", "content": content});
            if error {
                b["is_error"] = json!(true);
            }
            b
        };
        let image = json!({"type": "image", "source": {}});
        let blank = json!({"type": "text", "text": " \n", "cache_control": cache});
        let mut v = json!({"messages": [{"role": "user", "content": [
            result(json!([blank, image]), false),
            result(json!([blank]), false),
            result(json!([blank]), true),
            result(json!(""), false),
            result(json!(""), true),
            result(json!("said"), true),
        ]}]});
        let notes = tidy(&mut v);
        let mut marked = [
            result(json!([image]), false),
            result(json!([]), false),
            result(json!(EMPTIED), true),
        ];
        for b in &mut marked {
            b["cache_control"] = cache.clone();
        }
        let [a, b, c] = marked;
        assert_eq!(
            v["messages"][0]["content"],
            json!([
                a,
                b,
                c,
                result(json!(""), false),
                result(json!(EMPTIED), true),
                result(json!("said"), true)
            ])
        );
        assert_eq!(notes.len(), 1);
    }

    #[test]
    fn only_texts_are_prompts() {
        let mut v =
            json!({"system": [{"type": "other", "text": "a"}, {"type": "text", "text": "b"}]});
        assert_eq!(texts(&v), [(Place::System { index: 1 }, "b")]);
        rewrite(&mut v, &mut |_, _| Some("c".into()));
        assert_eq!(v["system"][0]["text"], "a");
        assert_eq!(v["system"][1]["text"], "c");
    }

    #[test]
    fn heads_name_the_parts() {
        let h = heads(&request());
        assert_eq!(h[2].title, "You are an agent.");
        assert_eq!(h[2].parts.len(), 4);
        assert_eq!(h[5].parts[2].key.as_deref(), Some("skills"));
        assert_eq!(h[1].chars, 57);
    }
}
