use clap::{Subcommand, ValueEnum};
use laminar_core::agents::{self, Agent, SkillState};
use serde_json::json;

use crate::{Fail, Reply, World, render};

#[derive(Debug, Subcommand)]
pub(crate) enum SkillCommand {
    #[command(about = "Where the skill is installed")]
    Status,
    #[command(about = "Install the skill, or bring it up to date")]
    Install {
        #[arg(value_enum)]
        agent: Which,
    },
    #[command(about = "Remove the skill")]
    Remove {
        #[arg(value_enum)]
        agent: Which,
    },
    #[command(about = "Print the skill file")]
    Print,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub(crate) enum Which {
    #[value(help = "Claude Code (~/.claude/skills)")]
    Claude,
    #[value(help = "Codex, Gemini CLI, Cursor and others (~/.agents/skills)")]
    Shared,
    #[value(help = "Both")]
    All,
}

impl Which {
    fn agents(self) -> &'static [Agent] {
        match self {
            Self::Claude => &[Agent::Claude],
            Self::Shared => &[Agent::Shared],
            Self::All => &Agent::ALL,
        }
    }
}

pub(crate) fn guide(world: &World) -> Result<Reply, Fail> {
    let cli = world.cli.clone().map_err(Fail::Error)?;
    let text = agents::guide(&cli);
    Ok(Reply {
        json: json!({ "guide": text }),
        text,
    })
}

pub(crate) fn run(world: &World, command: SkillCommand) -> Result<Reply, Fail> {
    let cli = world.cli.clone().map_err(Fail::Error)?;
    let homes = world.homes.clone().map_err(Fail::Error)?;
    let mut text = String::new();
    match command {
        SkillCommand::Print => {
            let text = agents::skill(&cli);
            return Ok(Reply {
                json: json!({ "skill": text }),
                text,
            });
        }
        SkillCommand::Status => {
            let rows: Vec<Vec<String>> = agents::view(&homes, &cli)
                .iter()
                .map(|v| {
                    let state = match v.state {
                        SkillState::Missing => "not installed",
                        SkillState::Installed => "installed",
                        SkillState::Outdated => "of another version or place of laminar",
                        SkillState::Foreign => "somebody else's, or changed by hand",
                    };
                    vec![v.path.clone(), state.to_string()]
                })
                .collect();
            text = render::table(&rows);
        }
        SkillCommand::Install { agent } => {
            for a in agent.agents() {
                let path = agents::install(&homes, *a, &cli).map_err(Fail::Error)?;
                text.push_str(&format!("Installed {}\n", path.display()));
            }
            text.push_str("New chats know it at once; in Claude Code, /laminar starts it.\n");
        }
        SkillCommand::Remove { agent } => {
            for a in agent.agents() {
                if let Some(path) = agents::remove(&homes, *a).map_err(Fail::Error)? {
                    text.push_str(&format!("Removed {}\n", path.display()));
                }
            }
            if text.is_empty() {
                text.push_str("There was nothing to remove.\n");
            }
        }
    }
    Ok(Reply {
        text,
        json: json!(agents::view(&homes, &cli)),
    })
}
