use std::path::PathBuf;

use clap::{Subcommand, ValueEnum};
use laminar_core::config::{
    Action, Config, MatchKind, Override, Preset, RewriteRule, RuleError, Scope, Source, Target,
    Unit,
};
use laminar_core::control::TestCall;
use laminar_core::diff::DiffOptions;
use laminar_core::rewrite::CompiledConfig;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::backend::{self, Live};
use crate::render::{self, clip, plural, sentence};
use crate::requests::RequestId;
use crate::{Fail, Reply, World, read_text, write_out};

const NEW_PRESET: &str = "My edits";
const DIFF_ROWS: usize = 150;

#[derive(Clone, Copy, Debug, ValueEnum)]
pub(crate) enum In {
    #[value(help = "The system prompts and all messages")]
    All,
    #[value(help = "The system prompts only")]
    System,
    #[value(help = "The messages only")]
    Messages,
    #[value(help = "The JSON body as it is; a change that breaks it is skipped")]
    Raw,
}

impl From<In> for Scope {
    fn from(v: In) -> Self {
        match v {
            In::All => Self::AllText,
            In::System => Self::System,
            In::Messages => Self::Messages,
            In::Raw => Self::Raw,
        }
    }
}

#[derive(Debug, Subcommand)]
pub(crate) enum RulesCommand {
    #[command(about = "Replace text in every request")]
    Add {
        #[arg(long, allow_hyphen_values = true, help = "The text to look for")]
        find: String,
        #[arg(
            long,
            allow_hyphen_values = true,
            default_value = "",
            help = "What to put in its place; empty to delete it"
        )]
        replace: String,
        #[arg(long = "in", value_enum, default_value = "all", help = "Where to look")]
        scope: In,
        #[arg(
            long,
            help = "`--find` is a regular expression; `--replace` may use $1, ${name}"
        )]
        regex: bool,
        #[arg(long, help = "A name for the rule")]
        name: Option<String>,
        #[arg(
            long,
            help = "Name or number of the preset to add it to, if not the default one"
        )]
        preset: Option<String>,
    },
    #[command(about = "Switch a rule on")]
    On { rule: String },
    #[command(about = "Switch a rule off but keep it")]
    Off { rule: String },
    #[command(about = "Delete a rule, by its number in `laminar-cli rules`, such as 1.2")]
    Delete { rule: String },
    #[command(about = "Choose the preset that applies to all chats, or `none`")]
    Use { preset: String },
    #[command(about = "Show what the rules do to a captured request, without sending anything")]
    Test {
        #[arg(default_value = "last")]
        id: RequestId,
        #[arg(long, help = "Show all of the difference")]
        full: bool,
    },
    #[command(about = "Print all presets and overrides as JSON")]
    Export {
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
    },
    #[command(about = "Replace all presets and overrides with those in a JSON file (- for stdin)")]
    Import { file: PathBuf },
}

#[derive(Serialize, Deserialize)]
struct Exported {
    presets: Vec<Preset>,
    #[serde(default)]
    default_preset: Option<u64>,
    #[serde(default)]
    overrides: Vec<Override>,
}

fn error<T>(message: impl Into<String>) -> Result<T, Fail> {
    Err(Fail::Error(message.into()))
}

fn locate(config: &Config, rule: &str) -> Result<(usize, usize), Fail> {
    let found = rule.split_once('.').and_then(|(p, n)| {
        let (id, n): (u64, usize) = (p.parse().ok()?, n.parse().ok()?);
        let at = config.presets.iter().position(|p| p.id == id)?;
        let n = n.checked_sub(1)?;
        (n < config.presets[at].rules.len()).then_some((at, n))
    });
    match found {
        Some(f) => Ok(f),
        None => error(format!(
            "there is no rule {rule}; `laminar-cli rules` lists them with their numbers"
        )),
    }
}

fn preset_named(config: &Config, name: &str) -> Result<u64, Fail> {
    let by_id = name.parse().ok().and_then(|id| config.preset(id));
    let by_name = config
        .presets
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case(name.trim()) || p.name == name);
    match by_id.or(by_name) {
        Some(p) => Ok(p.id),
        None => {
            let names: Vec<String> = config
                .presets
                .iter()
                .map(|p| format!("{} \"{}\"", p.id, p.name))
                .collect();
            error(format!(
                "there is no preset \"{name}\"; there are: {}",
                if names.is_empty() {
                    "none".to_string()
                } else {
                    names.join(", ")
                }
            ))
        }
    }
}

fn check(config: &Config, which: impl Fn(&RuleError) -> bool) -> Result<(), Fail> {
    let errors = CompiledConfig::compile(config).errors;
    match errors.iter().find(|e| which(e)) {
        None => Ok(()),
        Some(e) => error(render::rule_error(e)),
    }
}

fn check_one(config: &Config, preset: u64, rule: usize) -> Result<(), Fail> {
    check(config, |e| (e.preset_id, e.rule_index) == (preset, rule))
}

fn quoted(s: &str) -> String {
    format!("\"{}\"", clip(&s.replace('\n', "\\n"), 50))
}

fn target_text(t: &Target) -> String {
    let unit = match t.unit {
        Unit::Prompt => "the prompt",
        Unit::Section => "the section",
    };
    let place = match t.source {
        None => "",
        Some(Source::System) => " in the system field",
        Some(Source::Message) => " in a system message",
        Some(Source::Reminder) => " in a reminder",
    };
    format!("{unit} {}{place}", quoted(&t.starts))
}

pub(crate) fn rule_text(r: &RewriteRule) -> String {
    let target = r.target.as_ref().map(target_text).unwrap_or_default();
    match r.action {
        Action::Replace => {
            let place = match (&r.target, r.scope) {
                (Some(_), _) => target,
                (None, Scope::AllText) => "prompts and messages".to_string(),
                (None, Scope::System) => "the system prompts".to_string(),
                (None, Scope::Messages) => "the messages".to_string(),
                (None, Scope::Raw) => "the raw JSON".to_string(),
            };
            let kind = if r.is_regex { "regex " } else { "" };
            format!(
                "replace {kind}{} with {} in {place}",
                quoted(&r.find),
                quoted(&r.replace)
            )
        }
        Action::Edit => format!(
            "make {} in {target}",
            plural(r.edits.len(), "change", "changes")
        ),
        Action::Set => format!("fix the text of {target}: {}", quoted(&r.replace)),
        Action::Remove => format!("leave out {target}"),
    }
}

fn list(config: &Config) -> String {
    let name = |id: Option<u64>| {
        let p = id.and_then(|id| config.preset(id));
        p.map_or("none".to_string(), |p| format!("{} \"{}\"", p.id, p.name))
    };
    let mut out = format!(
        "Rewriting is {}. Preset for all chats: {}.\n",
        render::onoff(config.rewrite),
        name(config.default_preset)
    );
    for p in &config.presets {
        out.push_str(&format!("\nPreset {} \"{}\"\n", p.id, p.name));
        if p.rules.is_empty() {
            out.push_str("  no rules\n");
        }
        let rows: Vec<Vec<String>> = p
            .rules
            .iter()
            .enumerate()
            .map(|(i, r)| {
                vec![
                    format!("  {}.{}", p.id, i + 1),
                    render::onoff(r.enabled).to_string(),
                    clip(&r.name, 30),
                    rule_text(r),
                ]
            })
            .collect();
        out.push_str(&render::table(&rows));
    }
    if !config.overrides.is_empty() {
        out.push_str("\nOther presets for some chats\n");
        for o in &config.overrides {
            let what = match o.match_kind {
                MatchKind::Session => "session",
                MatchKind::Contains => "text contains",
            };
            out.push_str(&format!(
                "  {}  {what} {} -> preset {}\n",
                render::onoff(o.enabled),
                quoted(&o.value),
                name(Some(o.preset))
            ));
        }
    }
    for e in CompiledConfig::compile(config).errors {
        out.push_str(&format!("\n{}\n", sentence(&render::rule_error(&e))));
    }
    out
}

fn exported(config: &Config) -> Exported {
    Exported {
        presets: config.presets.clone(),
        default_preset: config.default_preset,
        overrides: config.overrides.clone(),
    }
}

fn hint_if_off(config: &Config) -> &'static str {
    if config.rewrite {
        ""
    } else {
        "Rewriting is off, so the rules do nothing yet. Turn it on: laminar-cli set rewrite on\n"
    }
}

async fn changed(
    world: &World,
    f: impl Fn(&mut Config) -> Result<String, Fail>,
) -> Result<Reply, Fail> {
    let (what, config) = backend::change(world, f).await?;
    Ok(Reply {
        text: format!("{}.\n{}", sentence(&what), hint_if_off(&config)),
        json: json!({ "done": what, "rewrite": config.rewrite, "rules": exported(&config) }),
    })
}

pub(crate) async fn run(world: &World, command: Option<RulesCommand>) -> Result<Reply, Fail> {
    let Some(command) = command else {
        let config = backend::config(world).await?;
        return Ok(Reply {
            text: list(&config),
            json: json!({ "rewrite": config.rewrite, "rules": exported(&config) }),
        });
    };
    match command {
        RulesCommand::Add {
            find,
            replace,
            scope,
            regex,
            name,
            preset,
        } => {
            if find.is_empty() {
                return error("--find needs a text");
            }
            let rule = RewriteRule {
                name: name.unwrap_or_else(|| clip(&find, 30)),
                scope: scope.into(),
                is_regex: regex,
                find,
                replace,
                ..RewriteRule::default()
            };
            changed(world, |config| add(config, preset.as_deref(), &rule)).await
        }
        RulesCommand::On { rule } => changed(world, |config| switch(config, &rule, true)).await,
        RulesCommand::Off { rule } => changed(world, |config| switch(config, &rule, false)).await,
        RulesCommand::Delete { rule } => {
            changed(world, |config| {
                let (p, n) = locate(config, &rule)?;
                let gone = config.presets[p].rules.remove(n);
                Ok(format!("deleted rule {rule}: {}", rule_text(&gone)))
            })
            .await
        }
        RulesCommand::Use { preset } => {
            changed(world, |config| {
                if preset == "none" {
                    config.default_preset = None;
                    return Ok("no preset applies to all chats any more".to_string());
                }
                let id = preset_named(config, &preset)?;
                config.default_preset = Some(id);
                Ok(format!("preset {id} applies to all chats"))
            })
            .await
        }
        RulesCommand::Test { id, full } => test(world, id, full).await,
        RulesCommand::Export { out } => {
            let rules = exported(&backend::config(world).await?);
            let text =
                serde_json::to_string_pretty(&rules).map_err(|e| Fail::Error(e.to_string()))?;
            match out {
                Some(file) => write_out(&file, &text),
                None => Ok(Reply {
                    text: format!("{text}\n"),
                    json: json!(rules),
                }),
            }
        }
        RulesCommand::Import { file } => {
            let text = read_text(&file)?;
            let new: Exported = serde_json::from_str(&text)
                .map_err(|e| Fail::Error(format!("this is not what `rules export` writes: {e}")))?;
            changed(world, |config| {
                config.presets = new.presets.clone();
                config.default_preset = new.default_preset;
                config.overrides = new.overrides.clone();
                config.normalize();
                check(config, |_| true)?;
                Ok(format!(
                    "imported {}",
                    plural(config.presets.len(), "preset", "presets")
                ))
            })
            .await
        }
    }
}

fn add(config: &mut Config, preset: Option<&str>, rule: &RewriteRule) -> Result<String, Fail> {
    let id = match (preset, config.default_preset) {
        (Some(name), _) => preset_named(config, name)?,
        (None, Some(id)) => id,
        (None, None) => {
            let id = config.alloc_id();
            config.presets.push(Preset {
                id,
                name: NEW_PRESET.to_string(),
                rules: Vec::new(),
            });
            config.default_preset = Some(id);
            id
        }
    };
    let mut presets = config.presets.iter_mut();
    let p = presets.find(|p| p.id == id).expect("found or made above");
    p.rules.push(rule.clone());
    let (name, count) = (p.name.clone(), p.rules.len());
    check_one(config, id, count - 1)?;
    Ok(format!(
        "added rule {id}.{count} to \"{name}\": {}",
        rule_text(rule)
    ))
}

fn switch(config: &mut Config, rule: &str, on: bool) -> Result<String, Fail> {
    let (p, n) = locate(config, rule)?;
    if on {
        check_one(config, config.presets[p].id, n)?;
    }
    config.presets[p].rules[n].enabled = on;
    Ok(format!("switched rule {rule} {}", render::onoff(on)))
}

async fn test(world: &World, id: RequestId, full: bool) -> Result<Reply, Fail> {
    let live = Live::find(&world.config).await?;
    let id = id.find(&live, world).await?;
    let flags = live.status().await?.flags;
    let run = live
        .test(&TestCall {
            id,
            preset: None,
            ultracode: flags.ultracode,
            options: DiffOptions::default(),
        })
        .await?;
    let mut text = match &run.preset {
        Some(p) => format!("Request {id} with the rules of \"{p}\":\n"),
        None => format!("Request {id}: no preset applies to it.\n"),
    };
    for w in &run.warnings {
        text.push_str(&format!("Warning: {w}\n"));
    }
    let rows = (!full).then_some(DIFF_ROWS);
    text.push_str(&render::diff(&run.diff, rows, "--full shows everything"));
    Ok(Reply {
        text,
        json: json!(run),
    })
}
