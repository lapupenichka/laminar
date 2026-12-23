use std::path::PathBuf;

pub(crate) const CONFIG_FILE: &str = "laminar_config.json";

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn xdg_config_dir() -> Option<PathBuf> {
    env_path("XDG_CONFIG_HOME").or_else(|| env_path("HOME").map(|h| h.join(".config")))
}

pub fn config_dir() -> PathBuf {
    let base = if cfg!(windows) {
        env_path("APPDATA")
    } else if cfg!(target_os = "macos") {
        env_path("HOME").map(|h| h.join("Library").join("Application Support"))
    } else {
        xdg_config_dir()
    };
    base.unwrap_or_else(|| PathBuf::from(".")).join("laminar")
}

pub fn config_path() -> PathBuf {
    env_path("LAMINAR_CONFIG").unwrap_or_else(|| config_dir().join(CONFIG_FILE))
}

pub(crate) fn legacy_config_path() -> Option<PathBuf> {
    let dir = xdg_config_dir().filter(|_| cfg!(target_os = "macos"))?;
    Some(dir.join("laminar").join(CONFIG_FILE))
}

pub(crate) fn legacy_rules_path() -> Option<PathBuf> {
    if let Some(p) = env_path("LAMINAR_RULES") {
        return Some(p);
    }
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join("laminar_rules.json"))
}
