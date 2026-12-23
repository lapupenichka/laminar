use laminar_core::edit::{PromptsView, State};
use laminar_core::prompts::PromptKind;
use laminar_core::types::{LogLevel, ProxyState};
use serde_json::json;

use crate::backend::Live;
use crate::parts::{self, Address, Part, What};
use crate::render::{self, ago, clip, onoff, plural, row, sentence};
use crate::requests::RequestId;
use crate::{Fail, Long, Reply, World};

pub(crate) async fn status(world: &World) -> Result<Reply, Fail> {
    let live = Live::find(&world.config).await?;
    let s = live.status().await?;
    let config = live.config().await?.config;
    let all = live.requests().await?;

    let url = format!("http://{}", s.proxy.listen);
    let mut out = match s.proxy.state {
        ProxyState::Running => format!("laminar {} is running.\n", s.version),
        ProxyState::Starting => format!("laminar {} is starting.\n", s.version),
        ProxyState::Failed => format!(
            "laminar {} is open, but Claude Code cannot reach it: {}\n",
            s.version,
            s.proxy.error.as_deref().unwrap_or("unknown reason")
        ),
    };
    let rules = match config.default_preset.and_then(|id| config.preset(id)) {
        Some(p) => {
            let on = p.rules.iter().filter(|r| r.enabled).count();
            format!("{} on in \"{}\"", plural(on, "rule", "rules"), p.name)
        }
        None if config.presets.is_empty() => "no rules yet".to_string(),
        None => "no preset applies to all chats".to_string(),
    };
    out.push_str(&render::table(&[
        vec!["  address".into(), url.clone()],
        vec!["  sends to".into(), s.proxy.upstream.clone()],
        vec!["  capture".into(), onoff(s.flags.capture).into()],
        vec![
            "  rewrite".into(),
            format!("{}, {rules}", onoff(s.flags.rewrite)),
        ],
        vec!["  ultracode".into(), onoff(s.flags.ultracode).into()],
        vec![
            "  history".into(),
            plural(s.stats.count, "request", "requests"),
        ],
        vec!["  config".into(), s.config_path.clone()],
    ]));
    for e in &s.rule_errors {
        out.push_str(&format!("{}\n", sentence(&render::rule_error(e))));
    }
    for n in &s.notices {
        out.push_str(&format!("Notice: {n}\n"));
    }
    let connected = world.session.as_ref().map(|id| {
        let mut sessions = all.iter().filter_map(|r| r.session_id.as_ref());
        sessions.any(|s| s == id)
    });
    match connected {
        Some(true) => out.push_str("This chat goes through laminar.\n"),
        Some(false) if s.flags.capture => out.push_str(&format!(
            "This chat doesn't go through laminar. Claude Code has to be started with ANTHROPIC_BASE_URL={url}\n"
        )),
        _ => out.push_str(&format!(
            "To connect Claude Code, start it with ANTHROPIC_BASE_URL={url}\n"
        )),
    }
    let mut value = json!(s);
    value["url"] = json!(url);
    value["this_chat_connected"] = json!(connected);
    Ok(Reply {
        text: out,
        json: value,
    })
}

pub(crate) async fn log(world: &World, number: usize) -> Result<Reply, Fail> {
    let live = Live::find(&world.config).await?;
    let all = live.log().await?;
    let latest = &all[all.len().saturating_sub(number)..];
    let rows: Vec<Vec<String>> = latest
        .iter()
        .map(|e| {
            let level = match e.level {
                LogLevel::Info => "",
                LogLevel::Warn => "warning",
                LogLevel::Error => "error",
            };
            vec![ago(e.ts), level.to_string(), clip(&e.message, 500)]
        })
        .collect();
    Ok(Reply {
        text: render::table(&rows),
        json: json!(latest),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum As {
    Now,
    Original,
    Diff,
}

const DIFF_ROWS: usize = 150;
const MORE: &str = "--full shows everything";

pub(crate) fn state_text(s: State) -> &'static str {
    match s {
        State::Same => "",
        State::Changed => "changed",
        State::Removed => "left out",
    }
}

fn in_json(p: &Part) -> serde_json::Value {
    json!({
        "part": p.address(),
        "name": p.label(),
        "title": p.title(),
        "kind": parts::kind_id(p.view.kind),
        "place": parts::place_path(p.view.place),
        "level": p.level(),
        "state": p.state(),
        "chars": p.original().chars().count(),
    })
}

pub(crate) fn rule_numbers(preset: Option<u64>, positions: &[usize]) -> Vec<String> {
    let Some(preset) = preset else {
        return Vec::new();
    };
    positions
        .iter()
        .map(|i| format!("{preset}.{}", i + 1))
        .collect()
}

pub(crate) async fn prompts(
    world: &World,
    address: Option<Address>,
    as_: As,
    long: &Long,
) -> Result<Reply, Fail> {
    let live = Live::find(&world.config).await?;
    let address = address.unwrap_or(Address {
        request: RequestId::Last,
        what: What::All,
    });
    let id = address.request.find(&live, world).await?;
    let view = live.prompts(id).await?;
    let rows = (!long.full && long.out.is_none()).then_some(DIFF_ROWS);
    if address.what != What::All {
        let part = parts::find(&view, id, &address.what)?;
        let mut value = in_json(&part);
        value["original"] = json!(part.original());
        value["now"] = json!(part.now());
        value["rules"] = json!(rule_numbers(view.preset_id, part.rules()));
        return long.give(&text_of(&part, view.preset_id, as_, rows), value);
    }
    let list = parts::all(&view, id);
    let text = if as_ == As::Diff {
        differences(&list, rows)
    } else {
        listing(&live, id, &view, &list).await?
    };
    long.give(&text, json!(list.iter().map(in_json).collect::<Vec<_>>()))
}

fn text_of(part: &Part, preset: Option<u64>, as_: As, rows: Option<usize>) -> String {
    match as_ {
        As::Original => part.original().to_string(),
        As::Now if part.state() == State::Removed => {
            let own = match part.rules() {
                [] => &part.view.changed_by,
                own => own,
            };
            format!(
                "[Left out by rule {}. --original shows what Claude Code sends.]",
                rule_numbers(preset, own).join(", ")
            )
        }
        As::Now => part.now().to_string(),
        As::Diff => {
            let d = render::text_diff(part.original(), part.now());
            render::diff(&d, rows, MORE)
        }
    }
}

fn differences(list: &[Part], rows: Option<usize>) -> String {
    let changed: Vec<String> = list
        .iter()
        .filter(|p| p.section.is_none() && p.state() != State::Same)
        .map(|p| {
            let d = render::text_diff(p.original(), p.now());
            let diff = render::diff(&d, rows, MORE);
            format!("{} {}\n{diff}", p.address(), p.label())
        })
        .collect();
    match changed.as_slice() {
        [] => "Your rules change no system prompt of this request.".to_string(),
        _ => changed.join("\n"),
    }
}

async fn listing(
    live: &Live,
    id: u64,
    view: &PromptsView,
    list: &[Part<'_>],
) -> Result<String, Fail> {
    let mut out = String::new();
    if let Some(s) = live.requests().await?.iter().find(|s| s.id == id) {
        let model = s.model_name.as_deref().unwrap_or("unknown model");
        out.push_str(&format!(
            "Request {id}: {}, {model}, {}\n",
            render::purpose(s),
            ago(s.started_at)
        ));
    }
    if list.is_empty() {
        out.push_str("It has no system prompts.\n");
    } else {
        let mut rows = vec![row(["PART", "CHARS", "NOW", "NAME"])];
        for p in list {
            rows.push(vec![
                p.address(),
                p.original().chars().count().to_string(),
                state_text(p.state()).to_string(),
                format!("{}{}", "  ".repeat(p.level()), name_of(p)),
            ]);
        }
        out.push_str(&render::table(&rows));
    }
    if let Some(p) = &view.preset {
        out.push_str(&format!("\nThe preset \"{p}\" applies to it.\n"));
    }
    let changed = list.iter().any(|p| p.state() != State::Same);
    if changed && !live.status().await?.flags.rewrite {
        out.push_str(OFF);
    }
    Ok(out)
}

pub(crate) const OFF: &str = "Rewriting is off, so Claude Code's own texts are sent. To turn it on: laminar-cli set rewrite on\n";

fn name_of(p: &Part) -> String {
    let label = p.label();
    if p.section.is_some() {
        return clip(&label, 80);
    }
    match p.view.kind {
        PromptKind::Billing | PromptKind::Identity => format!("{label} (don't change)"),
        _ if p.view.sections.len() > 1 => label,
        _ => format!("{label}: {}", clip(p.title(), 70)),
    }
}
