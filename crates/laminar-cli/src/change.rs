use std::path::PathBuf;

use clap::{Args, ValueEnum};
use laminar_core::config::{Action, RewriteRule};
use laminar_core::control::EditCall;
use laminar_core::edit::{Change, EditOutcome, EditRequest, PromptsView, State};
use laminar_core::prompts::PromptKind;
use laminar_core::types::FlagsChange;
use serde_json::json;

use crate::backend::{self, Live};
use crate::look::{OFF, rule_numbers, state_text};
use crate::parts::{self, Address, Part};
use crate::render::{self, onoff, plural};
use crate::requests::RequestId;
use crate::rules::rule_text;
use crate::{Care, Fail, Reply, World, read_text};

#[derive(Debug, Args)]
#[group(id = "how", required = true, multiple = true)]
pub(crate) struct How {
    #[arg(
        long,
        value_name = "OLD",
        requires = "with",
        allow_hyphen_values = true,
        conflicts_with_all = ["append", "file"],
        help = "The words to replace; they must occur exactly once in the part"
    )]
    replace: Option<String>,
    #[arg(
        long,
        value_name = "NEW",
        requires = "replace",
        allow_hyphen_values = true,
        help = "What to put in their place; empty to delete them"
    )]
    with: Option<String>,
    #[arg(
        long,
        value_name = "TEXT",
        allow_hyphen_values = true,
        conflicts_with = "file",
        help = "Add this at the end, on a line of its own"
    )]
    append: Option<String>,
    #[arg(
        long,
        value_name = "FILE",
        help = "Take the complete new text from a file (- for stdin)"
    )]
    file: Option<PathBuf>,
}

fn lines(s: &str) -> String {
    s.replace("\r\n", "\n")
}

impl How {
    fn apply(&self, now: &str, address: &str) -> Result<String, Fail> {
        if let Some(file) = &self.file {
            return read_text(file);
        }
        if let Some(text) = &self.append {
            let gap = if now.is_empty() { "" } else { "\n" };
            return Ok(format!("{}{gap}{}", now.trim_end(), lines(text)));
        }
        let old = lines(self.replace.as_deref().unwrap_or_default());
        let new = lines(self.with.as_deref().unwrap_or_default());
        if old.is_empty() {
            return Err(Fail::Error("--replace needs the words to replace".into()));
        }
        match now.matches(&old).count() {
            1 => Ok(now.replacen(&old, &new, 1)),
            0 => Err(Fail::Error(format!(
                "these words are not in {address}; `laminar-cli prompts {address}` prints what it says now"
            ))),
            n => Err(Fail::Error(format!(
                "these words occur {n} times in {address}; include more of the text around them"
            ))),
        }
    }
}

fn careful(part: &Part, care: Care) -> Result<(), Fail> {
    let vital = matches!(part.view.kind, PromptKind::Billing | PromptKind::Identity);
    if vital && !care.force {
        return Err(Fail::Error(format!(
            "{} is \"{}\"; the API may refuse requests if it is changed. If the user insists: --force",
            part.address(),
            part.label()
        )));
    }
    Ok(())
}

struct Edited {
    part: String,
    name: String,
    was: String,
    now: String,
    state: State,
    preset: Option<String>,
    rewrite: bool,
    outcome: EditOutcome,
    others: Vec<String>,
}

async fn carry_out(
    world: &World,
    address: &Address,
    dry_run: bool,
    make: impl FnOnce(&Part) -> Result<Change, Fail>,
) -> Result<Edited, Fail> {
    let live = Live::find(&world.config).await?;
    let id = address.request.find(&live, world).await?;
    let view = live.prompts(id).await?;
    let part = parts::find(&view, id, &address.what)?;
    let change = make(&part)?;
    let answer = live
        .edit(&EditCall {
            edit: EditRequest {
                id,
                place: part.view.place,
                section: part.section,
                change,
            },
            dry_run,
        })
        .await?;
    if let Some(e) = &answer.outcome.save.error {
        return Err(Fail::Error(format!("changed, but not saved to disk: {e}")));
    }
    let after = same_part(&answer.prompts, &part)?;
    let others = after
        .view
        .changed_by
        .iter()
        .filter(|i| !after.rules().contains(i))
        .copied()
        .collect::<Vec<_>>();
    Ok(Edited {
        part: part.address(),
        name: part.label(),
        was: part.now().to_string(),
        now: after.now().to_string(),
        state: after.state(),
        preset: answer.prompts.preset.clone(),
        rewrite: live.status().await?.flags.rewrite,
        others: rule_numbers(answer.prompts.preset_id, &others),
        outcome: answer.outcome,
    })
}

fn same_part<'v>(after: &'v PromptsView, part: &Part) -> Result<Part<'v>, Fail> {
    let view = after.prompts.get(part.prompt);
    let view = view.filter(|v| part.section.is_none_or(|k| k < v.sections.len()));
    view.map(|view| Part { view, ..*part }).ok_or_else(|| {
        Fail::Error("changed, but the request looks different now; look at it again".to_string())
    })
}

const DIFF_ROWS: usize = 80;

fn report(e: &Edited, dry_run: bool) -> Reply {
    let touched = e.outcome.changes_rules();
    let mut out = String::new();
    let what = format!("{} ({})", e.part, e.name);
    if !touched {
        out.push_str(&format!("Nothing to do: {what} is like that already.\n"));
    } else {
        let d = render::text_diff(&e.was, &e.now);
        let word = match (e.state, dry_run) {
            (State::Removed, false) => "Left out",
            (State::Removed, true) => "Would leave out",
            (State::Same, false) => "Restored",
            (State::Same, true) => "Would restore",
            (State::Changed, false) => "Changed",
            (State::Changed, true) => "Would change",
        };
        out.push_str(&format!("{word} {what}.\n"));
        if e.state != State::Removed && !d.identical {
            let more = format!("`laminar-cli prompts {} --diff --full` shows them", e.part);
            out.push_str(&render::diff(&d, Some(DIFF_ROWS), &more));
        }
        if let Some(rule) = &e.outcome.added {
            let preset = e.preset.as_deref().unwrap_or("My edits");
            out.push_str(&format!(
                "Rule in \"{preset}\": {}. It applies to all chats from the next request on.\n",
                rule_text(rule)
            ));
        }
        for (mark, value) in &e.outcome.fixed {
            out.push_str(&format!(
                "Note: the new text says {value}, which belongs to this chat, and all chats will get it. If each should get its own, write {mark} there instead.\n"
            ));
        }
    }
    if e.state != State::Same && e.outcome.added.is_none() && !e.others.is_empty() {
        out.push_str(&format!(
            "Other rules still change this prompt: {}. See `laminar-cli rules`.\n",
            e.others.join(", ")
        ));
    }
    if dry_run {
        out.push_str("Nothing was changed: this was a dry run.\n");
    } else if !e.rewrite {
        out.push_str(OFF);
    }
    Reply {
        text: out,
        json: json!({
            "part": e.part,
            "name": e.name,
            "state": state_word(e.state),
            "now": e.now,
            "done": touched && !dry_run,
            "added": e.outcome.added,
            "dropped": e.outcome.dropped,
            "fixed": e.outcome.fixed,
            "rewrite": e.rewrite,
        }),
    }
}

fn state_word(s: State) -> &'static str {
    match state_text(s) {
        "" => "same",
        word => word,
    }
}

pub(crate) async fn edit(
    world: &World,
    address: &Address,
    how: &How,
    whole: bool,
    care: Care,
) -> Result<Reply, Fail> {
    let edited = carry_out(world, address, care.dry_run, |part| {
        careful(part, care)?;
        let text = how.apply(part.now(), &part.address())?;
        if text.trim().is_empty() {
            return Err(Fail::Error(format!(
                "that would leave nothing of it; to leave it out: laminar-cli remove {}",
                part.address()
            )));
        }
        Ok(Change::Write { text, whole })
    })
    .await?;
    Ok(report(&edited, care.dry_run))
}

pub(crate) async fn remove(world: &World, address: &Address, care: Care) -> Result<Reply, Fail> {
    let edited = carry_out(world, address, care.dry_run, |part| {
        careful(part, care)?;
        Ok(Change::Remove)
    })
    .await?;
    Ok(report(&edited, care.dry_run))
}

pub(crate) async fn restore(
    world: &World,
    address: &Address,
    dry_run: bool,
) -> Result<Reply, Fail> {
    let edited = carry_out(world, address, dry_run, |_| Ok(Change::Restore)).await?;
    Ok(report(&edited, dry_run))
}

fn is_edit(r: &RewriteRule) -> bool {
    r.action != Action::Replace
}

pub(crate) async fn restore_all(world: &World, dry_run: bool) -> Result<Reply, Fail> {
    let mut preset = None;
    if let Ok(live) = Live::find(&world.config).await
        && let Ok(id) = RequestId::Last.find(&live, world).await
    {
        preset = live.prompts(id).await?.preset_id;
    }
    let list = |rules: &[RewriteRule]| {
        rules
            .iter()
            .filter(|r| is_edit(r))
            .map(|r| format!("  {}\n", rule_text(r)))
            .collect::<String>()
    };
    let config = backend::config(world).await?;
    let preset = preset.or(config.default_preset);
    let Some(p) = preset.and_then(|id| config.preset(id)) else {
        return Ok(nothing_to_restore());
    };
    let gone: Vec<&RewriteRule> = p.rules.iter().filter(|r| is_edit(r)).collect();
    if gone.is_empty() {
        return Ok(nothing_to_restore());
    }
    let count = plural(gone.len(), "change", "changes");
    let json = json!({ "dropped": gone, "done": !dry_run });
    if dry_run {
        return Ok(Reply {
            text: format!(
                "Would take back {count} in \"{}\":\n{}Nothing was changed: this was a dry run.\n",
                p.name,
                list(&p.rules)
            ),
            json,
        });
    }
    backend::change(world, |config| {
        let p = config.presets.iter_mut().find(|p| Some(p.id) == preset);
        if let Some(p) = p {
            p.rules.retain(|r| !is_edit(r));
        }
        Ok("restored all system prompts".to_string())
    })
    .await?;
    Ok(Reply {
        text: format!("Took back {count} in \"{}\":\n{}", p.name, list(&p.rules)),
        json,
    })
}

fn nothing_to_restore() -> Reply {
    Reply {
        text: "Nothing to take back: no rule changes a system prompt.\n".to_string(),
        json: json!({ "dropped": [], "done": false }),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Switch {
    #[value(help = "Keep the requests to look at")]
    Capture,
    #[value(help = "Apply the rules to the requests")]
    Rewrite,
    #[value(help = "Add Claude Code's Ultracode reminder to the requests")]
    Ultracode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum OnOff {
    On,
    Off,
}

pub(crate) async fn set(world: &World, switch: Switch, value: OnOff) -> Result<Reply, Fail> {
    let on = value == OnOff::On;
    let name = match switch {
        Switch::Capture => "Capture",
        Switch::Rewrite => "Rewrite",
        Switch::Ultracode => "Ultracode",
    };
    let only = |s| (switch == s).then_some(on);
    let flags = match Live::find(&world.config).await {
        Ok(live) => {
            let change = FlagsChange {
                capture: only(Switch::Capture),
                rewrite: only(Switch::Rewrite),
                ultracode: only(Switch::Ultracode),
            };
            json!(live.set_flags(&change).await?)
        }
        Err(_) if switch == Switch::Capture => return Err(Fail::NotRunning),
        Err(_) => {
            let (_, config) = backend::change(world, |config| {
                config.rewrite = only(Switch::Rewrite).unwrap_or(config.rewrite);
                config.ultracode = only(Switch::Ultracode).unwrap_or(config.ultracode);
                Ok(String::new())
            })
            .await?;
            json!({ "rewrite": config.rewrite, "ultracode": config.ultracode })
        }
    };
    Ok(Reply {
        text: format!("{name} is {}.\n", onoff(on)),
        json: flags,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn how(replace: Option<(&str, &str)>, append: Option<&str>) -> How {
        How {
            replace: replace.map(|r| r.0.to_string()),
            with: replace.map(|r| r.1.to_string()),
            append: append.map(str::to_string),
            file: None,
        }
    }

    fn done(how: How, now: &str) -> Result<String, String> {
        how.apply(now, "1:2").map_err(|e| match e {
            Fail::Error(e) => e,
            Fail::NotRunning => unreachable!(),
        })
    }

    #[test]
    fn words_must_be_found_exactly_once() {
        let r = |a, b| how(Some((a, b)), None);
        assert_eq!(done(r("b", "x"), "a b c").unwrap(), "a x c");
        assert_eq!(done(r("a\r\nb", ""), "a\nb c").unwrap(), " c");
        assert!(done(r("z", "x"), "a b").unwrap_err().contains("not in 1:2"));
        assert!(done(r("a", "x"), "a a").unwrap_err().contains("2 times"));
        assert!(done(r("", "x"), "a").is_err());
    }

    #[test]
    fn appending_starts_a_new_line() {
        assert_eq!(
            done(how(None, Some("- c")), "- a\n- b\n").unwrap(),
            "- a\n- b\n- c"
        );
        assert_eq!(done(how(None, Some("x")), "").unwrap(), "x");
    }
}
