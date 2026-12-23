use std::str::FromStr;

use clap::{Args, ValueEnum};
use laminar_core::control::CompareCall;
use laminar_core::diff::DiffOptions;
use laminar_core::types::{Part, Purpose, RecordState, RequestKind, Summary};
use serde_json::{Value, json};

use crate::backend::Live;
use crate::render::{self, ago, clip, took};
use crate::{Fail, Long, Reply, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RequestId {
    Last,
    Number(u64),
}

impl FromStr for RequestId {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let s = s.trim();
        if s.eq_ignore_ascii_case("last") {
            return Ok(Self::Last);
        }
        let digits = s.strip_prefix('#').unwrap_or(s);
        digits
            .parse()
            .map(Self::Number)
            .map_err(|_| "expected the number of a request, or `last`".to_string())
    }
}

fn is_chat(s: &Summary) -> bool {
    s.kind == RequestKind::Messages && matches!(s.purpose, None | Some(Purpose::Chat))
}

impl RequestId {
    pub async fn find(self, live: &Live, world: &World) -> Result<u64, Fail> {
        match self {
            Self::Number(id) => Ok(id),
            Self::Last => {
                let all = live.requests().await?;
                last(&all, world.session.as_deref())
                    .map(|s| s.id)
                    .ok_or_else(|| Fail::Error(NOTHING_YET.to_string()))
            }
        }
    }
}

const NOTHING_YET: &str =
    "laminar hasn't seen a chat request yet; `laminar-cli status` tells how to connect Claude Code";

fn last<'s>(all: &'s [Summary], session: Option<&str>) -> Option<&'s Summary> {
    let own = |s: &&Summary| session.is_some() && s.session_id.as_deref() == session;
    let chats = || all.iter().rev().filter(|s| is_chat(s));
    chats().find(own).or_else(|| chats().next())
}

pub(crate) fn previous<'s>(all: &'s [Summary], cur: &Summary) -> Option<&'s Summary> {
    let service = |s: &Summary| {
        s.kind != RequestKind::Messages
            || !matches!(
                s.purpose,
                None | Some(Purpose::Chat | Purpose::Subagent | Purpose::Compact)
            )
    };
    all.iter().rev().filter(|s| s.id < cur.id).find(|prev| {
        if prev.kind != cur.kind || prev.agent_id != cur.agent_id {
            return false;
        }
        let same_chat = match &cur.session_id {
            Some(_) => prev.session_id == cur.session_id,
            None => prev.cwd == cur.cwd,
        };
        if !same_chat || cur.kind != RequestKind::Messages {
            return same_chat;
        }
        if !service(cur) || cur.purpose == Some(Purpose::Suggestion) {
            !service(prev)
        } else {
            prev.purpose == cur.purpose
        }
    })
}

#[derive(Debug, Args)]
pub(crate) struct Filter {
    #[arg(
        short = 'n',
        long,
        default_value_t = 20,
        value_name = "N",
        help = "How many"
    )]
    number: usize,
    #[arg(
        long,
        value_name = "ID",
        help = "Only those of one session, by the start of its id"
    )]
    session: Option<String>,
    #[arg(
        long,
        value_name = "TEXT",
        help = "Only those with this in the question, answer, title, model or folder"
    )]
    search: Option<String>,
    #[arg(long, help = "Only those that failed")]
    errors: bool,
    #[arg(long, value_name = "N", help = "Only those after request N")]
    after: Option<u64>,
}

fn failed(s: &Summary) -> bool {
    s.state == RecordState::Error || s.status.is_some_and(|c| c >= 400)
}

fn mentions(s: &Summary, text: &str) -> bool {
    let fields = [
        Some(&s.preview),
        Some(&s.response_preview),
        Some(&s.path),
        s.title.as_ref(),
        s.model.as_ref(),
        s.model_name.as_ref(),
        s.cwd.as_ref(),
        s.error.as_ref(),
    ];
    let mut fields = fields.into_iter().flatten();
    fields.any(|f| f.to_lowercase().contains(text))
}

pub(crate) async fn list(world: &World, filter: &Filter) -> Result<Reply, Fail> {
    let live = Live::find(&world.config).await?;
    let all = live.requests().await?;
    let text = filter.search.as_deref().map(str::to_lowercase);
    let fits: Vec<&Summary> = all
        .iter()
        .rev()
        .filter(|s| filter.after.is_none_or(|n| s.id > n))
        .filter(|s| !filter.errors || failed(s))
        .filter(|s| text.as_deref().is_none_or(|t| mentions(s, t)))
        .filter(|s| {
            let id = s.session_id.as_deref().unwrap_or("");
            filter.session.as_deref().is_none_or(|p| id.starts_with(p))
        })
        .collect();
    let shown = &fits[..fits.len().min(filter.number)];
    let mut out = match (all.is_empty(), fits.is_empty()) {
        (true, _) => format!("{}.\n", render::sentence(NOTHING_YET)),
        (_, true) => "No request fits.\n".to_string(),
        _ => render::requests(shown),
    };
    if shown.iter().any(|s| s.rewritten) {
        out.push_str("\n* laminar changed the request on its way out.\n");
    }
    if fits.len() > shown.len() {
        out.push_str(&format!(
            "\n{} of {}; -n shows more.\n",
            shown.len(),
            fits.len()
        ));
    }
    let own = |s: &&Summary| s.session_id.is_some() && s.session_id == world.session;
    if let Some(s) = shown.iter().copied().find(own) {
        let id = s.session_id.as_deref().unwrap_or_default();
        out.push_str(&format!("\nThis chat is session {}.\n", render::short(id)));
    }
    Ok(Reply {
        text: out,
        json: json!(shown),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Body {
    #[value(help = "As Claude Code sent it")]
    Request,
    #[value(help = "As laminar sent it on, with your changes")]
    Forwarded,
    #[value(help = "The answer")]
    Response,
    #[value(help = "The answer as the raw event stream")]
    Stream,
    #[value(help = "The headers of both, without the secrets")]
    Headers,
}

#[derive(Debug, Args)]
pub(crate) struct Show {
    #[arg(
        default_value = "last",
        help = "The number of the request, or `last` for the last chat request"
    )]
    id: RequestId,
    #[arg(
        long,
        value_enum,
        help = "Print one of its bodies instead of the overview"
    )]
    body: Option<Body>,
    #[arg(
        long,
        requires = "body",
        allow_hyphen_values = true,
        help = "Only one value in the body: messages.-1 is the last message"
    )]
    path: Option<String>,
    #[command(flatten)]
    long: Long,
}

fn pick<'v>(v: &'v Value, path: &str) -> Result<&'v Value, Fail> {
    let steps = path.replace('[', ".").replace(']', "");
    let mut at = v;
    let mut done = String::new();
    for step in steps.split('.').filter(|s| !s.is_empty()) {
        let next = match at {
            Value::Object(m) => m.get(step),
            Value::Array(a) => step.parse::<i64>().ok().and_then(|i| {
                let i = if i < 0 { i + a.len() as i64 } else { i };
                a.get(usize::try_from(i).ok()?)
            }),
            _ => None,
        };
        let Some(next) = next else {
            let have = match at {
                Value::Object(m) => {
                    let keys: Vec<&str> = m.keys().map(String::as_str).collect();
                    format!("the keys {}", clip(&keys.join(", "), 300))
                }
                Value::Array(a) => format!("a list of {}", a.len()),
                _ => "a plain value".to_string(),
            };
            let place = if done.is_empty() { "the body" } else { &done };
            return Err(Fail::Error(format!(
                "there is no \"{step}\" in {place}, which has {have}"
            )));
        };
        at = next;
        if !done.is_empty() {
            done.push('.');
        }
        done.push_str(step);
    }
    Ok(at)
}

pub(crate) async fn show(world: &World, show: &Show) -> Result<Reply, Fail> {
    let live = Live::find(&world.config).await?;
    let id = show.id.find(&live, world).await?;
    let d = live.request(id).await?;
    let Some(body) = show.body else {
        return show.long.give(&overview(&d.summary), json!(d.summary));
    };
    let missing = |what: &str| Fail::Error(format!("request {id} has no {what}"));
    let text = match body {
        Body::Request => d.request,
        Body::Forwarded => d.forwarded.unwrap_or(d.request),
        Body::Response => d.response.ok_or_else(|| missing("answer yet"))?,
        Body::Stream => d.response_raw.ok_or_else(|| missing("event stream"))?,
        Body::Headers => serde_json::to_string_pretty(&json!({
            "request": pairs(&d.request_headers),
            "response": pairs(&d.response_headers),
        }))
        .unwrap_or_default(),
    };
    let value: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!(text));
    let Some(path) = &show.path else {
        return show.long.give(&text, value);
    };
    let picked = pick(&value, path)?;
    let text = match picked {
        Value::String(s) => s.clone(),
        v => serde_json::to_string_pretty(v).unwrap_or_default(),
    };
    show.long.give(&text, picked.clone())
}

fn pairs(headers: &[(String, String)]) -> Vec<String> {
    headers.iter().map(|(k, v)| format!("{k}: {v}")).collect()
}

fn overview(s: &Summary) -> String {
    let id = s.id;
    let model = match s.model_name.as_ref().or(s.model.as_ref()) {
        Some(m) => format!(", {m}"),
        None => String::new(),
    };
    let mut out = format!(
        "Request {id}: {}{model}, {}\n",
        render::purpose(s),
        ago(s.started_at)
    );
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut add = |k: &str, v: String| rows.push(vec![format!("  {k}"), v]);

    if let Some(session) = &s.session_id {
        let title = s.title.as_ref().map(|t| format!(" \"{t}\""));
        add("session", format!("{session}{}", title.unwrap_or_default()));
    }
    if let Some(cwd) = &s.cwd {
        add("folder", cwd.clone());
    }
    let mut result = render::result(s);
    if let Some(r) = &s.stop_reason {
        result.push_str(&format!(", {r}"));
    }
    if let Some(ms) = s.duration_ms {
        result.push_str(&format!(", {}", took(ms)));
    }
    if let Some(ms) = s.ttft_ms {
        result.push_str(&format!(" (first words after {})", took(ms)));
    }
    add("result", result);
    if let Some(e) = &s.error {
        add("error", clip(e, 500));
    }
    if let Some(t) = s.usage.as_ref().map(render::tokens) {
        add(
            "tokens",
            format!(
                "{} in ({} read from the cache, {} written to it, {} neither), {} out",
                t.input, t.cache_read, t.cache_write, t.new, t.output
            ),
        );
    }
    if s.kind.carries_prompt() {
        add(
            "contents",
            format!(
                "{}, {}",
                render::plural(s.n_messages, "message", "messages"),
                render::plural(s.n_tools, "tool", "tools")
            ),
        );
    }
    add(
        "size",
        format!(
            "request {} bytes, answer {} bytes",
            s.req_bytes, s.resp_bytes
        ),
    );
    if s.rewritten {
        let rules = s.applied_rules.join(", ");
        add("changed", format!("by laminar: {}", clip(&rules, 300)));
    }
    if let Some(w) = &s.rewrite_warning {
        add("warning", clip(w, 500));
    }
    if !s.preview.is_empty() {
        add("question", clip(&s.preview, 500));
    }
    if !s.response_preview.is_empty() {
        add("answer", clip(&s.response_preview, 500));
    }
    out.push_str(&render::table(&rows));
    if s.kind.carries_prompt() {
        out.push_str(&format!(
            "\nMore: laminar-cli prompts {id} | laminar-cli compare {id} | laminar-cli show {id} --body request\n"
        ));
    }
    out
}

#[derive(Debug, Args)]
pub(crate) struct Compare {
    #[arg(
        num_args = 0..=2,
        value_name = "ID",
        help = "One request to compare with the one before it in the same chat, or two"
    )]
    ids: Vec<RequestId>,
    #[arg(
        long,
        value_enum,
        default_value = "forwarded",
        help = "What to compare"
    )]
    body: Side,
    #[arg(long, help = "Print all of the difference")]
    full: bool,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Side {
    #[value(help = "The requests as Claude Code sent them")]
    Request,
    #[value(help = "The requests as laminar sent them on")]
    Forwarded,
    #[value(help = "The answers")]
    Response,
}

const DIFF_ROWS: usize = 150;

pub(crate) async fn compare(world: &World, c: &Compare) -> Result<Reply, Fail> {
    let live = Live::find(&world.config).await?;
    let all = live.requests().await?;
    let get = |id: u64| {
        let found = all.iter().find(|s| s.id == id);
        found.ok_or_else(|| Fail::Error(format!("request {id} is not in the history")))
    };
    let second = match c.ids.last() {
        Some(id) => id.find(&live, world).await?,
        None => RequestId::Last.find(&live, world).await?,
    };
    let b = get(second)?;
    let a = match c.ids.as_slice() {
        [first, _] => get(first.find(&live, world).await?)?,
        _ => previous(&all, b).ok_or_else(|| {
            Fail::Error(format!(
                "request {second} is the first of its chat; name two requests to compare"
            ))
        })?,
    };
    let part = match c.body {
        Side::Request => Part::Request,
        Side::Forwarded => Part::Forwarded,
        Side::Response => Part::Response,
    };
    let result = live
        .compare(&CompareCall {
            a: (a.id, part),
            b: (b.id, part),
            options: DiffOptions::default(),
        })
        .await?;

    let about = |s: &Summary| {
        let mut line = format!(
            "request {}, {}, {}",
            s.id,
            render::purpose(s),
            ago(s.started_at)
        );
        if let Some(t) = s.usage.as_ref().map(render::tokens) {
            line.push_str(&format!(
                ", {} tokens in, {} of them from the cache",
                t.input, t.cache_read
            ));
        }
        line
    };
    let mut out = format!("- {}\n+ {}\n\n", about(a), about(b));
    if let Some(s) = &result.structure {
        out.push_str(&render::structure(s));
        out.push_str(&format!("{}\n\n", render::cache_break(s)));
    }
    let rows = (!c.full).then_some(DIFF_ROWS);
    out.push_str(&render::diff(&result.diff, rows, "--full shows everything"));
    Ok(Reply {
        text: out,
        json: json!({ "a": a, "b": b, "result": result }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        assert_eq!("12".parse(), Ok(RequestId::Number(12)));
        assert_eq!("#12".parse(), Ok(RequestId::Number(12)));
        assert_eq!("Last".parse(), Ok(RequestId::Last));
        assert!("12:3".parse::<RequestId>().is_err());
        assert!("".parse::<RequestId>().is_err());
        assert!("-1".parse::<RequestId>().is_err());
    }

    #[test]
    fn paths_into_a_body() {
        let v = json!({"messages": [{"role": "user"}, {"role": "assistant", "content": [{"text": "hi"}]}]});
        let at = |p: &str| pick(&v, p).ok().cloned();
        assert_eq!(at("messages.-1.content.0.text"), Some(json!("hi")));
        assert_eq!(at("messages[0].role"), Some(json!("user")));
        assert_eq!(at(""), Some(v.clone()));
        assert_eq!(at("messages.-3"), None);
        assert_eq!(at("messages.0.role.x"), None);
        let Err(Fail::Error(e)) = pick(&v, "messages.1.contents") else {
            panic!("must fail");
        };
        assert_eq!(
            e,
            "there is no \"contents\" in messages.1, which has the keys role, content"
        );
    }
}
