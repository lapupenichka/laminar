use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const SKILL: &str = include_str!("SKILL.md");
const NAME: &str = "laminar";
const CLI_LINE: &str = "  cli: ";
const SUM_LINE: &str = "  checksum: ";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Agent {
    Claude,
    Shared,
}

impl Agent {
    pub const ALL: [Self; 2] = [Self::Claude, Self::Shared];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillState {
    Missing,
    Installed,
    Outdated,
    Foreign,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SkillView {
    pub agent: Agent,
    pub path: String,
    pub state: SkillState,
}

#[derive(Clone, Debug, Serialize)]
pub struct AgentsView {
    pub command: String,
    pub skills: Vec<SkillView>,
    pub hint: String,
}

#[derive(Clone, Debug)]
pub struct Homes {
    home: PathBuf,
    claude: PathBuf,
}

impl Homes {
    pub fn of_user() -> Result<Self, String> {
        let home = std::env::home_dir()
            .filter(|h| h.is_absolute())
            .ok_or("cannot find the home directory")?;
        let mut homes = Self::at(home);
        if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()) {
            homes.claude = dir.into();
        }
        Ok(homes)
    }

    pub fn at(home: PathBuf) -> Self {
        Self {
            claude: home.join(".claude"),
            home,
        }
    }

    fn file(&self, agent: Agent) -> PathBuf {
        let base = match agent {
            Agent::Claude => self.claude.clone(),
            Agent::Shared => self.home.join(".agents"),
        };
        base.join("skills").join(NAME).join("SKILL.md")
    }
}

pub fn cli_path() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot find laminar itself: {e}"))?;
    let cli = exe.with_file_name(format!("laminar-cli{}", std::env::consts::EXE_SUFFIX));
    if !cli.is_file() {
        return Err(format!("{} is missing", cli.display()));
    }
    let unpacked = std::env::var_os("APPDIR").is_some_and(|dir| cli.starts_with(dir));
    let moved = cli
        .components()
        .any(|c| c.as_os_str() == "AppTranslocation");
    if unpacked || moved {
        keep(&cli, &crate::paths::config_dir().join("bin"))
    } else {
        Ok(cli)
    }
}

fn keep(cli: &Path, dir: &Path) -> Result<PathBuf, String> {
    let kept = dir.join("laminar-cli");
    let copy = || {
        if std::fs::read(&kept).ok() == Some(std::fs::read(cli)?) {
            return Ok(());
        }
        std::fs::create_dir_all(dir)?;
        let new = dir.join("laminar-cli.new");
        std::fs::copy(cli, &new)?;
        std::fs::rename(&new, &kept)
    };
    copy().map_err(|e: std::io::Error| format!("cannot write {}: {e}", kept.display()))?;
    Ok(kept)
}

fn slashes(cli: &Path) -> String {
    let path = cli.display().to_string();
    if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path
    }
}

fn needs_quotes(path: &str) -> bool {
    path.contains(|c: char| !c.is_alphanumeric() && !"/\\:._-".contains(c))
}

fn run_lines(cli: &Path) -> String {
    let path = slashes(cli);
    if !needs_quotes(&path) {
        format!("    {path} status")
    } else if cfg!(windows) {
        format!("- Bash: `\"{path}\" status`\n- PowerShell: `& \"{path}\" status`")
    } else {
        format!("    \"{path}\" status")
    }
}

fn command(cli: &Path) -> String {
    let path = cli.display().to_string();
    match (needs_quotes(&path), cfg!(windows)) {
        (false, _) => path,
        (true, true) => format!("& \"{path}\""),
        (true, false) => format!("\"{path}\""),
    }
}

pub fn skill(cli: &Path) -> String {
    let quoted = serde_json::to_string(&slashes(cli)).unwrap_or_default();
    let text = SKILL
        .replace("\r\n", "\n")
        .replace("{{version}}", env!("CARGO_PKG_VERSION"))
        .replace("{{cli}}", &quoted)
        .replace("{{run}}", &run_lines(cli));
    text.replace("{{checksum}}", &checksum(&text))
}

fn checksum(text: &str) -> String {
    let mut sum: u64 = 0xcbf2_9ce4_8422_2325;
    for line in text.lines().filter(|l| !l.starts_with(SUM_LINE)) {
        for byte in line.bytes().chain(std::iter::once(b'\n')) {
            sum = (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("\"{sum:016x}\"")
}

fn is_ours(text: &str) -> bool {
    let sum = text.lines().find_map(|l| l.strip_prefix(SUM_LINE));
    sum == Some(checksum(text).as_str())
}

pub fn guide(cli: &Path) -> String {
    let text = skill(cli);
    match text.find("\n---\n") {
        Some(i) => text[i + 5..].trim_start().to_string(),
        None => text,
    }
}

fn hint(cli: &Path) -> String {
    let path = slashes(cli);
    let run = match (needs_quotes(&path), cfg!(windows)) {
        (false, _) => format!("`{path} guide`"),
        (true, true) => format!("`\"{path}\" guide` (in PowerShell with `&` in front)"),
        (true, false) => format!("`\"{path}\" guide`"),
    };
    format!(
        "laminar shows and changes what Claude Code sends to the Claude API, system prompts included. To use it, run {run} and follow what it prints."
    )
}

fn cli_in(text: &str) -> Option<PathBuf> {
    let line = text.lines().find_map(|l| l.strip_prefix(CLI_LINE))?;
    serde_json::from_str::<String>(line).ok().map(PathBuf::from)
}

fn read(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(text.replace("\r\n", "\n"))
}

pub fn view(homes: &Homes, cli: &Path) -> Vec<SkillView> {
    Agent::ALL
        .into_iter()
        .map(|agent| {
            let path = homes.file(agent);
            let state = match read(&path) {
                None if path.exists() => SkillState::Foreign,
                None => SkillState::Missing,
                Some(text) if text == skill(cli) => SkillState::Installed,
                Some(text) if is_ours(&text) => SkillState::Outdated,
                Some(_) => SkillState::Foreign,
            };
            SkillView {
                agent,
                path: path.display().to_string(),
                state,
            }
        })
        .collect()
}

pub fn overview(homes: &Homes, cli: &Path) -> AgentsView {
    AgentsView {
        command: command(cli),
        skills: view(homes, cli),
        hint: hint(cli),
    }
}

fn left_alone(path: &Path) -> String {
    format!(
        "{} is somebody else's or was changed by hand, so it was left alone; delete it if it isn't needed",
        path.display()
    )
}

pub fn install(homes: &Homes, agent: Agent, cli: &Path) -> Result<PathBuf, String> {
    let path = homes.file(agent);
    if path.exists() && !read(&path).is_some_and(|t| is_ours(&t)) {
        return Err(left_alone(&path));
    }
    let write = || {
        std::fs::create_dir_all(path.parent().expect("a file in a folder"))?;
        std::fs::write(&path, skill(cli))
    };
    write().map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(path)
}

pub fn remove(homes: &Homes, agent: Agent) -> Result<Option<PathBuf>, String> {
    let path = homes.file(agent);
    match read(&path) {
        None if !path.exists() => return Ok(None),
        Some(text) if is_ours(&text) => {}
        _ => return Err(left_alone(&path)),
    }
    std::fs::remove_file(&path).map_err(|e| format!("cannot delete {}: {e}", path.display()))?;
    if let Some(dir) = path.parent() {
        let _ = std::fs::remove_dir(dir);
    }
    Ok(Some(path))
}

pub fn refresh(homes: &Homes, cli: &Path) {
    for agent in Agent::ALL {
        let Some(text) = read(&homes.file(agent)).filter(|t| is_ours(t)) else {
            continue;
        };
        let theirs = cli_in(&text).filter(|c| slashes(c) != slashes(cli));
        if text != skill(cli) && !theirs.is_some_and(|c| c.is_file()) {
            let _ = install(homes, agent, cli);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("laminar-agents-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn cli(&self, name: &str) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, "").unwrap();
            path
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn state(homes: &Homes, cli: &Path, agent: Agent) -> SkillState {
        let views = view(homes, cli);
        views.iter().find(|v| v.agent == agent).unwrap().state
    }

    #[test]
    fn the_skill_is_complete_and_within_the_limits() {
        let text = skill(Path::new("/opt/my apps/laminar-cli"));
        for ours in ["{{version}}", "{{cli}}", "{{run}}", "{{checksum}}"] {
            assert!(!text.contains(ours), "{ours} was left: {text}");
        }
        assert!(text.starts_with("---\nname: laminar\n"));
        let line = |k: &str| {
            let l = text.lines().find(|l| l.starts_with(k)).unwrap();
            l[k.len()..].trim().to_string()
        };
        let description = line("description:");
        assert!((1..=1024).contains(&description.chars().count()));
        assert!(!description.contains(": "), "not plain YAML: {description}");
        assert!(text.lines().count() < 500);
        assert!(is_ours(&text));
        assert_eq!(
            cli_in(&text).unwrap(),
            PathBuf::from("/opt/my apps/laminar-cli")
        );

        let guide = guide(Path::new("/opt/laminar-cli"));
        assert!(guide.starts_with("# laminar\n"), "{guide}");
        assert!(!guide.contains("checksum"));
    }

    #[test]
    fn quotes_only_where_a_shell_needs_them() {
        let plain = Path::new("/opt/laminar/laminar-cli");
        assert!(skill(plain).contains("\n    /opt/laminar/laminar-cli status\n"));
        assert!(hint(plain).contains("`/opt/laminar/laminar-cli guide`"));
        assert_eq!(command(plain), "/opt/laminar/laminar-cli");
        for odd in ["/opt/my apps/laminar-cli", "/opt/a&b/laminar-cli"] {
            let quoted = format!("\"{odd}\"");
            let odd = Path::new(odd);
            assert!(skill(odd).contains(&format!("{quoted} status")));
            assert!(hint(odd).contains(&format!("{quoted} guide")));
            assert!(command(odd).ends_with(&quoted));
        }
        #[cfg(windows)]
        {
            let cli = Path::new(r"C:\Users\Иван\laminar-cli.exe");
            assert!(skill(cli).contains("\n    C:/Users/Иван/laminar-cli.exe status\n"));
            assert_eq!(command(cli), r"C:\Users\Иван\laminar-cli.exe");
            assert_eq!(command(Path::new(r"C:\a b\x.exe")), r#"& "C:\a b\x.exe""#);
        }
    }

    #[test]
    fn a_program_without_a_fixed_place_is_copied() {
        let tmp = Temp::new("keep");
        let cli = tmp.cli("unpacked");
        let bin = tmp.0.join("config/bin");
        for version in ["one", "one", "two"] {
            std::fs::write(&cli, version).unwrap();
            let kept = keep(&cli, &bin).unwrap();
            assert_eq!(kept, bin.join("laminar-cli"));
            assert_eq!(std::fs::read_to_string(&kept).unwrap(), version);
        }
        assert_eq!(std::fs::read_dir(&bin).unwrap().count(), 1);
        assert!(keep(&tmp.0.join("nothing"), &bin).is_err());
    }

    #[test]
    fn installing_and_removing() {
        let tmp = Temp::new("install");
        let homes = Homes::at(tmp.0.clone());
        let cli = tmp.cli("laminar-cli");
        for agent in Agent::ALL {
            assert_eq!(state(&homes, &cli, agent), SkillState::Missing);
            assert_eq!(remove(&homes, agent), Ok(None));
            let file = install(&homes, agent, &cli).unwrap();
            assert!(file.ends_with("skills/laminar/SKILL.md"));
            assert_eq!(state(&homes, &cli, agent), SkillState::Installed);
        }
        assert!(tmp.0.join(".claude/skills/laminar/SKILL.md").is_file());
        assert!(tmp.0.join(".agents/skills/laminar/SKILL.md").is_file());

        let gone = remove(&homes, Agent::Claude).unwrap().unwrap();
        assert!(!gone.exists() && !gone.parent().unwrap().exists());
        assert!(tmp.0.join(".claude/skills").is_dir());
        assert_eq!(state(&homes, &cli, Agent::Shared), SkillState::Installed);
    }

    #[test]
    fn a_file_of_the_user_is_never_touched() {
        let tmp = Temp::new("foreign");
        let homes = Homes::at(tmp.0.clone());
        let cli = tmp.cli("laminar-cli");
        let file = install(&homes, Agent::Claude, &cli).unwrap();
        let own = skill(&cli) + "\nMine.\n";
        std::fs::write(&file, &own).unwrap();

        assert_eq!(state(&homes, &cli, Agent::Claude), SkillState::Foreign);
        assert!(install(&homes, Agent::Claude, &cli).is_err());
        assert!(remove(&homes, Agent::Claude).is_err());
        refresh(&homes, &tmp.cli("other-cli"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), own);

        std::fs::write(&file, skill(&cli).replace('\n', "\r\n")).unwrap();
        let extra = file.with_file_name("notes.md");
        std::fs::write(&extra, "x").unwrap();
        remove(&homes, Agent::Claude).unwrap();
        assert!(extra.is_file());
    }

    #[test]
    fn a_moved_or_updated_laminar_fixes_its_skill() {
        let tmp = Temp::new("refresh");
        let homes = Homes::at(tmp.0.clone());
        let old = tmp.cli("old-cli");
        let new = tmp.cli("new-cli");
        let file = install(&homes, Agent::Claude, &old).unwrap();

        refresh(&homes, &new);
        assert_eq!(state(&homes, &old, Agent::Claude), SkillState::Installed);
        assert_eq!(state(&homes, &new, Agent::Claude), SkillState::Outdated);

        let text = skill(&old);
        let other = text.replace("Good to know", "Nice to know");
        let other = other.replace(&checksum(&text), &checksum(&other));
        std::fs::write(&file, other).unwrap();
        assert_eq!(state(&homes, &old, Agent::Claude), SkillState::Outdated);
        refresh(&homes, &old);
        assert_eq!(state(&homes, &old, Agent::Claude), SkillState::Installed);

        std::fs::remove_file(&old).unwrap();
        refresh(&homes, &new);
        assert_eq!(state(&homes, &new, Agent::Claude), SkillState::Installed);
        assert_eq!(state(&homes, &new, Agent::Shared), SkillState::Missing);
    }
}
