mod backend;
mod change;
mod look;
mod parts;
mod render;
mod requests;
mod rules;
mod serve;
mod skill;

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};

use clap::{Args, Parser, Subcommand};
use laminar_core::agents::{self, Homes};
use laminar_core::paths;
use serde_json::{Value, json};

use crate::parts::Address;

#[derive(Clone, Debug)]
pub struct World {
    pub config: PathBuf,
    pub import_legacy: bool,
    pub session: Option<String>,
    pub homes: Result<Homes, String>,
    pub cli: Result<PathBuf, String>,
}

impl World {
    pub fn of_user() -> Self {
        let session = std::env::var("CLAUDE_CODE_SESSION_ID");
        Self {
            config: paths::config_path(),
            import_legacy: true,
            session: session.ok().filter(|s| !s.is_empty()),
            homes: Homes::of_user(),
            cli: agents::cli_path(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    pub code: u8,
    pub out: String,
    pub err: String,
}

pub(crate) enum Fail {
    NotRunning,
    Error(String),
}

pub(crate) struct Reply {
    pub text: String,
    pub json: Value,
}

const ABOUT: &str = "See and change what Claude Code sends to the Claude API, through laminar.";
const MORE: &str = "\
A PART is a system prompt or a section of one: 12:3.2 is section 2 of prompt 3
in request 12. Without a request (Memory, 3.2, :3) it is looked up in the last
chat request, of this very chat if Claude Code runs the command.

Exit codes: 0 done, 1 failed, 2 wrong usage, 3 laminar isn't running.";
const EDIT_USAGE: &str = "\
laminar-cli edit <PART> --replace <OLD> --with <NEW>  change a few words
       laminar-cli edit <PART> --append <TEXT>               add to the end
       laminar-cli edit <PART> --file <FILE>                 a complete new text (- for stdin)";

#[derive(Debug, Parser)]
#[command(
    name = "laminar-cli",
    bin_name = "laminar-cli",
    version,
    about = ABOUT,
    after_help = MORE,
    max_term_width = 100
)]
struct Cli {
    #[arg(long, global = true, help = "Answer in JSON")]
    json: bool,
    #[arg(
        long,
        global = true,
        value_name = "FILE",
        help = "The config file of the laminar to talk to, if not the usual one"
    )]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    #[command(about = "Whether laminar runs, its address and switches")]
    Status,
    #[command(about = "List the latest requests, newest first")]
    Requests(requests::Filter),
    #[command(about = "Show one request and its answer")]
    Show(requests::Show),
    #[command(about = "List the system prompts of a request, or print one of them")]
    Prompts {
        #[arg(help = "A part to print, or a request whose prompts to list")]
        part: Option<Address>,
        #[arg(long, help = "As Claude Code sends it, without your changes")]
        original: bool,
        #[arg(
            long,
            conflicts_with = "original",
            help = "Only what your changes do to it"
        )]
        diff: bool,
        #[command(flatten)]
        long: Long,
    },
    #[command(
        about = "Change a system prompt or a section of one, in all requests to come",
        override_usage = EDIT_USAGE
    )]
    Edit {
        #[arg(help = "Its number, such as 12:3.2, or its name, such as Memory")]
        part: Address,
        #[command(flatten)]
        how: change::How,
        #[arg(
            long,
            help = "Keep the complete new text, not just what you changed in it"
        )]
        whole: bool,
        #[command(flatten)]
        care: Care,
    },
    #[command(about = "Leave a system prompt or a section of one out of all requests to come")]
    Remove {
        #[arg(help = "Its number, such as 12:3.2, or its name, such as Memory")]
        part: Address,
        #[command(flatten)]
        care: Care,
    },
    #[command(about = "Take back the changes of a system prompt or a section of one")]
    Restore {
        #[arg(
            required_unless_present = "all",
            help = "Its number, such as 12:3.2, or its name, such as Memory"
        )]
        part: Option<Address>,
        #[arg(
            long,
            conflicts_with = "part",
            help = "Take back the changes of all system prompts"
        )]
        all: bool,
        #[arg(long, help = "Only show what would happen")]
        dry_run: bool,
    },
    #[command(about = "Show what changed between two requests, and where the prompt cache broke")]
    Compare(requests::Compare),
    #[command(about = "List and change the rules that rewrite the requests")]
    Rules {
        #[command(subcommand)]
        command: Option<rules::RulesCommand>,
    },
    #[command(about = "Turn capturing, rewriting or the Ultracode reminder on or off")]
    Set {
        #[arg(value_enum)]
        switch: change::Switch,
        #[arg(value_enum)]
        value: change::OnOff,
    },
    #[command(about = "Print laminar's log")]
    Log {
        #[arg(
            short = 'n',
            long,
            default_value_t = 50,
            value_name = "N",
            help = "How many entries"
        )]
        number: usize,
    },
    #[command(about = "Print how to use this program, for AI agents")]
    Guide,
    #[command(about = "Teach your AI agents to use laminar")]
    Skill {
        #[command(subcommand)]
        command: skill::SkillCommand,
    },
    #[command(about = "Run laminar without its window, until Ctrl+C")]
    Serve,
}

#[derive(Debug, Args)]
pub(crate) struct Long {
    #[arg(
        long,
        value_name = "FILE",
        help = "Save it to a file instead of printing it"
    )]
    out: Option<PathBuf>,
    #[arg(long, help = "Print all of it, however long it is")]
    full: bool,
}

#[derive(Clone, Copy, Debug, Args)]
pub(crate) struct Care {
    #[arg(long, help = "Only show what would happen")]
    dry_run: bool,
    #[arg(long, help = "Do it even to the parts that the API may insist on")]
    force: bool,
}

const PRINTED: usize = 20_000;

impl Long {
    pub fn give(&self, text: &str, json: Value) -> Result<Reply, Fail> {
        if let Some(file) = &self.out {
            return write_out(file, text);
        }
        let cut = text.char_indices().nth(PRINTED).map(|(i, _)| i);
        let text = match cut {
            Some(i) if !self.full => format!(
                "{}\n[... {} more characters; --out FILE saves all of it, --full prints it]\n",
                &text[..i],
                text[i..].chars().count()
            ),
            _ if text.is_empty() || text.ends_with('\n') => text.to_string(),
            _ => format!("{text}\n"),
        };
        Ok(Reply { text, json })
    }
}

pub(crate) fn write_out(file: &Path, text: &str) -> Result<Reply, Fail> {
    std::fs::write(file, text)
        .map_err(|e| Fail::Error(format!("cannot write {}: {e}", file.display())))?;
    let path = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
    Ok(Reply {
        text: format!(
            "Saved {} to {}\n",
            render::plural(text.chars().count(), "character", "characters"),
            path.display()
        ),
        json: json!({ "saved": path }),
    })
}

pub(crate) fn read_text(file: &Path) -> Result<String, Fail> {
    let cannot = |e: std::io::Error| Fail::Error(format!("cannot read {}: {e}", file.display()));
    let bytes = if file == Path::new("-") {
        let mut bytes = Vec::new();
        std::io::stdin().read_to_end(&mut bytes).map_err(cannot)?;
        bytes
    } else {
        std::fs::read(file).map_err(cannot)?
    };
    decode(&bytes).ok_or_else(|| {
        Fail::Error(format!(
            "{} is not UTF-8 text; save it as UTF-8",
            file.display()
        ))
    })
}

fn decode(bytes: &[u8]) -> Option<String> {
    let utf16 = |rest: &[u8], read: fn([u8; 2]) -> u16| {
        let (pairs, left) = rest.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().map(|p| read(*p)).collect();
        left.is_empty()
            .then(|| String::from_utf16(&units).ok())
            .flatten()
    };
    match bytes {
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),
        _ => String::from_utf8(bytes.to_vec()).ok(),
    }
}

pub async fn run<I>(args: I, mut world: World) -> Output
where
    I: IntoIterator,
    I::Item: Into<OsString> + Clone,
{
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => {
            let text = e.render().to_string();
            return if e.use_stderr() {
                Output {
                    code: 2,
                    err: text,
                    ..Output::default()
                }
            } else {
                Output {
                    out: text,
                    ..Output::default()
                }
            };
        }
    };
    if let Some(config) = cli.config {
        world.config = std::path::absolute(&config).unwrap_or(config);
    }
    match carry_out(cli.command, &world).await {
        Ok(reply) if cli.json => Output {
            out: format!("{}\n", reply.json),
            ..Output::default()
        },
        Ok(reply) => Output {
            out: reply.text,
            ..Output::default()
        },
        Err(Fail::NotRunning) => Output {
            code: 3,
            err: format!(
                "laminar isn't running: nothing answers for the config {}. Open the laminar app first.\n",
                world.config.display()
            ),
            ..Output::default()
        },
        Err(Fail::Error(e)) => Output {
            code: 1,
            err: format!("error: {}\n", e.trim_end()),
            ..Output::default()
        },
    }
}

async fn carry_out(command: Command, world: &World) -> Result<Reply, Fail> {
    match command {
        Command::Status => look::status(world).await,
        Command::Requests(filter) => requests::list(world, &filter).await,
        Command::Show(show) => requests::show(world, &show).await,
        Command::Prompts {
            part,
            original,
            diff,
            long,
        } => {
            let as_ = match (original, diff) {
                (true, _) => look::As::Original,
                (_, true) => look::As::Diff,
                _ => look::As::Now,
            };
            look::prompts(world, part, as_, &long).await
        }
        Command::Edit {
            part,
            how,
            whole,
            care,
        } => change::edit(world, &part, &how, whole, care).await,
        Command::Remove { part, care } => change::remove(world, &part, care).await,
        Command::Restore {
            part: Some(part),
            dry_run,
            ..
        } => change::restore(world, &part, dry_run).await,
        Command::Restore { dry_run, .. } => change::restore_all(world, dry_run).await,
        Command::Compare(compare) => requests::compare(world, &compare).await,
        Command::Rules { command } => rules::run(world, command).await,
        Command::Set { switch, value } => change::set(world, switch, value).await,
        Command::Log { number } => look::log(world, number).await,
        Command::Guide => skill::guide(world),
        Command::Skill { command } => skill::run(world, command),
        Command::Serve => serve::serve(world).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn the_command_line_is_well_formed() {
        Cli::command().debug_assert();
    }

    #[test]
    fn files_from_windows_shells_can_be_read() {
        let le: Vec<u8> = "a\u{416}"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(
            decode(&[&[0xff, 0xfe][..], &le].concat()).as_deref(),
            Some("aЖ")
        );
        assert_eq!(decode(b"\xef\xbb\xbfab").as_deref(), Some("ab"));
        assert_eq!(decode("Ж".as_bytes()).as_deref(), Some("Ж"));
        assert_eq!(decode(b"\xc6"), None, "cp1251 must not turn into garbage");
        assert_eq!(decode(b"\xff\xfea"), None);
    }

    #[test]
    fn long_answers_are_cut_unless_asked_for() {
        let text = "Ж".repeat(PRINTED + 5);
        let long = |full| Long { out: None, full };
        let give = |full| long(full).give(&text, Value::Null).ok().unwrap().text;
        assert!(give(false).contains("[... 5 more characters;"));
        assert_eq!(give(true), format!("{text}\n"));
    }
}
