use std::str::FromStr;

use laminar_core::edit::{PromptView, PromptsView, State};
use laminar_core::prompts::{Place, PromptKind};

use crate::Fail;
use crate::requests::RequestId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Address {
    pub request: RequestId,
    pub what: What,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum What {
    All,
    Number {
        prompt: usize,
        section: Option<usize>,
    },
    Name(String),
}

fn number(s: &str) -> Option<usize> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

impl FromStr for Address {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let s = s.trim();
        if s.is_empty() {
            return Err("expected a part, such as 12:3.2 or Memory".to_string());
        }
        if let Ok(request) = s.parse() {
            return Ok(Self {
                request,
                what: What::All,
            });
        }
        let (request, rest) = match s.split_once(':') {
            Some(("", rest)) => (RequestId::Last, rest.trim()),
            Some((r, rest)) => match r.parse() {
                Ok(request) => (request, rest.trim()),
                Err(_) => (RequestId::Last, s),
            },
            None => (RequestId::Last, s),
        };
        let (prompt, section) = match rest.split_once('.') {
            Some((p, k)) => (number(p), Some(number(k))),
            None => (number(rest), None),
        };
        let what = match (prompt, section) {
            _ if rest.is_empty() => What::All,
            (Some(prompt), None) => What::Number {
                prompt,
                section: None,
            },
            (Some(prompt), Some(Some(section))) => What::Number {
                prompt,
                section: Some(section),
            },
            _ => What::Name(rest.to_string()),
        };
        Ok(Self { request, what })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Part<'v> {
    pub request: u64,
    pub prompt: usize,
    pub section: Option<usize>,
    pub view: &'v PromptView,
}

fn slice16(text: &str, [start, end]: [usize; 2]) -> &str {
    let mut units = 0;
    let (mut from, mut to) = (text.len(), text.len());
    for (i, c) in text.char_indices() {
        if units == start {
            from = i;
        }
        if units >= end {
            to = i;
            break;
        }
        units += c.len_utf16();
    }
    &text[from.min(to)..to]
}

impl<'v> Part<'v> {
    pub fn address(&self) -> String {
        match self.section {
            None => format!("{}:{}", self.request, self.prompt + 1),
            Some(k) => format!("{}:{}.{}", self.request, self.prompt + 1, k + 1),
        }
    }

    pub fn state(&self) -> State {
        match self.section {
            None => self.view.state,
            Some(k) => self.view.sections[k].state,
        }
    }

    pub fn level(&self) -> usize {
        self.section.map_or(0, |k| self.view.sections[k].level)
    }

    pub fn rules(&self) -> &'v [usize] {
        match self.section {
            None => &self.view.rules,
            Some(k) => &self.view.sections[k].rules,
        }
    }

    pub fn original(&self) -> &'v str {
        match self.section {
            None => &self.view.text,
            Some(k) => slice16(&self.view.text, self.view.sections[k].at).trim_end(),
        }
    }

    pub fn now(&self) -> &'v str {
        let whole = match self.view.state {
            State::Removed => "",
            _ => self.view.next.as_deref().unwrap_or(&self.view.text),
        };
        match self.section {
            None => whole,
            Some(_) if whole.is_empty() => "",
            Some(k) => slice16(whole, self.view.sections[k].next_at).trim_end(),
        }
    }

    pub fn label(&self) -> String {
        match self.section {
            None => kind_label(self.view.kind).to_string(),
            Some(k) => section_label(self.view, k),
        }
    }

    pub fn title(&self) -> &'v str {
        match self.section {
            None => &self.view.title,
            Some(k) => &self.view.sections[k].title,
        }
    }

    fn names(&self) -> Vec<String> {
        let id = match self.section {
            None => kind_id(self.view.kind),
            Some(k) => self.view.sections[k].key.as_deref().unwrap_or(""),
        };
        let title = match self.section {
            None if self.view.sections.len() > 1 => "",
            _ => self.title(),
        };
        [&self.label(), title, id]
            .iter()
            .map(|n| plain(n))
            .filter(|n| !n.is_empty())
            .collect()
    }
}

fn plain(name: &str) -> String {
    name.trim_start_matches('#')
        .replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub(crate) fn kind_id(kind: PromptKind) -> &'static str {
    match kind {
        PromptKind::Billing => "billing",
        PromptKind::Identity => "identity",
        PromptKind::Instructions => "instructions",
        PromptKind::Message => "message",
        PromptKind::Reminder => "reminder",
    }
}

fn kind_label(kind: PromptKind) -> &'static str {
    match kind {
        PromptKind::Billing => "Service line",
        PromptKind::Identity => "Who Claude is",
        PromptKind::Instructions => "Instructions",
        PromptKind::Message => "System message",
        PromptKind::Reminder => "Reminder",
    }
}

const SECTIONS: &[(&str, &str)] = &[
    ("agents", "Subagent types"),
    ("auto_mode", "Auto mode"),
    ("date", "Today's date"),
    ("deferred_tools", "Deferred tools"),
    ("environment", "Environment"),
    ("git_status", "Git status"),
    ("mcp_connecting", "MCP servers still connecting"),
    ("mcp_instructions", "MCP server instructions"),
    ("model", "Model"),
    ("new_tools", "New tools"),
    ("notification", "Notification"),
    ("skills", "Skills"),
    ("tools_gone", "Tools no longer available"),
    ("ultracode", "Ultracode"),
];

fn section_label(p: &PromptView, k: usize) -> String {
    let s = &p.sections[k];
    let known = s
        .key
        .as_deref()
        .and_then(|key| SECTIONS.iter().find(|(id, _)| *id == key));
    match known {
        Some((_, label)) => label.to_string(),
        None if s.key.is_none() && !slice16(&p.text, s.at).starts_with('#') => {
            "Introduction".to_string()
        }
        None => s.title.clone(),
    }
}

pub(crate) fn place_path(p: Place) -> String {
    match p {
        Place::System { index } => format!("system[{index}]"),
        Place::Message { index, block: 0 } => format!("messages[{index}]"),
        Place::Message { index, block } => format!("messages[{index}].content[{block}]"),
        Place::Reminder { index, block, nth } => {
            let nth = match nth {
                0 => String::new(),
                n => format!(" ({})", n + 1),
            };
            format!("messages[{index}].content[{block}]{nth}")
        }
    }
}

pub(crate) fn all(view: &PromptsView, request: u64) -> Vec<Part<'_>> {
    let mut out = Vec::new();
    for (prompt, p) in view.prompts.iter().enumerate() {
        let part = |section| Part {
            request,
            prompt,
            section,
            view: p,
        };
        out.push(part(None));
        out.extend((0..p.sections.len()).map(|k| part(Some(k))));
    }
    out
}

pub(crate) fn find<'v>(view: &'v PromptsView, request: u64, what: &What) -> Result<Part<'v>, Fail> {
    let parts = all(view, request);
    let see = format!("`laminar-cli prompts {request}` lists what it has");
    let name = match what {
        What::All => {
            return Err(Fail::Error(format!(
                "{request} is a whole request; name a part of it, such as {request}:3. {see}"
            )));
        }
        What::Number { prompt, section } => {
            let found = parts
                .iter()
                .find(|p| p.prompt + 1 == *prompt && p.section.map(|k| k + 1) == *section);
            return found.copied().ok_or_else(|| {
                let section = section.map(|k| format!(".{k}")).unwrap_or_default();
                Fail::Error(format!("there is no {request}:{prompt}{section}; {see}"))
            });
        }
        What::Name(name) => plain(name),
    };
    let tests: [fn(&str, &str) -> bool; 3] = [
        |have, want| have == want,
        |have, want| have.starts_with(want),
        |have, want| have.contains(want),
    ];
    for test in tests {
        let hits: Vec<&Part> = parts
            .iter()
            .filter(|p| p.names().iter().any(|n| test(n, &name)))
            .collect();
        match hits.as_slice() {
            [] => {}
            [one] => return Ok(**one),
            many => {
                let list: Vec<String> = many
                    .iter()
                    .map(|p| match p.section {
                        None => format!("  {}  {}", p.address(), p.label()),
                        Some(_) => format!(
                            "  {}  {} ({})",
                            p.address(),
                            p.label(),
                            kind_label(p.view.kind)
                        ),
                    })
                    .collect();
                return Err(Fail::Error(format!(
                    "{} parts of request {request} fit that name; use the number of one:\n{}",
                    many.len(),
                    list.join("\n")
                )));
            }
        }
    }
    Err(Fail::Error(format!(
        "request {request} has no system prompt or section named \"{name}\"; {see}"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        let parse = |s: &str| s.parse::<Address>().unwrap();
        use RequestId::{Last, Number};
        let number = |request, prompt, section| Address {
            request,
            what: What::Number { prompt, section },
        };
        let name = |request, n: &str| Address {
            request,
            what: What::Name(n.to_string()),
        };
        let all = |request| Address {
            request,
            what: What::All,
        };
        assert_eq!(parse("12:3.2"), number(Number(12), 3, Some(2)));
        assert_eq!(parse("#12:3"), number(Number(12), 3, None));
        assert_eq!(parse("last:3"), number(Last, 3, None));
        assert_eq!(parse(":3"), number(Last, 3, None));
        assert_eq!(parse(" 3.2 "), number(Last, 3, Some(2)));
        assert_eq!(parse("Memory"), name(Last, "Memory"));
        assert_eq!(parse("12:# Memory"), name(Number(12), "# Memory"));
        assert_eq!(parse("Note: read this"), name(Last, "Note: read this"));
        assert_eq!(parse("v1.2 notes"), name(Last, "v1.2 notes"));
        assert_eq!(parse("12"), all(Number(12)));
        assert_eq!(parse("12:"), all(Number(12)));
        assert_eq!(parse("last"), all(Last));
        assert!("".parse::<Address>().is_err());
    }

    #[test]
    fn slices_count_like_javascript() {
        let text = "a😀бв";
        assert_eq!(slice16(text, [0, 1]), "a");
        assert_eq!(slice16(text, [1, 3]), "😀");
        assert_eq!(slice16(text, [3, 5]), "бв");
        assert_eq!(slice16(text, [5, 5]), "");
        assert_eq!(slice16("", [0, 0]), "");
    }
}
