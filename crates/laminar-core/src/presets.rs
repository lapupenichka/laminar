use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::{self, Config, Override, Preset};
use crate::redact;
use crate::text::{clip, decode};

const MAX_BYTES: u64 = 16 << 20;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RulesFile {
    pub presets: Vec<Preset>,
    #[serde(default)]
    pub default_preset: Option<u64>,
    #[serde(default)]
    pub overrides: Vec<Override>,
}

impl RulesFile {
    pub fn of(config: &Config) -> Self {
        Self {
            presets: config.presets.clone(),
            default_preset: config.default_preset,
            overrides: config.overrides.clone(),
        }
    }

    pub fn read(text: &str) -> Result<Self, String> {
        config::parse(text.as_bytes()).map_err(|e| e.to_string())
    }
}

pub fn read(text: &str) -> Result<Vec<Preset>, String> {
    let presets = RulesFile::read(text)?.presets;
    if presets.is_empty() {
        return Err("there are no presets in it".to_string());
    }
    Ok(presets)
}

pub fn open(path: &Path) -> Result<Vec<Preset>, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("it is larger than 16 MB".to_string());
    }
    read(&decode(&bytes).ok_or("it is not UTF-8 text")?)
}

pub fn file_with(preset: &Preset) -> Value {
    json!({ "presets": [{ "name": preset.name, "rules": preset.rules }] })
}

pub fn save(preset: &Preset, path: &Path) -> Result<(), String> {
    std::fs::write(path, format!("{:#}\n", file_with(preset)))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

pub fn file_name(preset: &Preset) -> String {
    let words = preset
        .name
        .split(|c: char| c.is_whitespace() || c.is_control() || r#"<>:"/\|?*"#.contains(c));
    let name = words
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let name: String = name.chars().take(60).collect();
    match name.trim_matches(['.', '-']) {
        "" => "laminar-preset.json".to_string(),
        name => format!("laminar-{name}.json"),
    }
}

pub fn add(config: &mut Config, new: &Preset) -> (u64, bool) {
    let same = |p: &&Preset| p.name == new.name && p.rules == new.rules;
    if let Some(p) = config.presets.iter().find(same) {
        return (p.id, false);
    }
    let taken = |name: &str| config.presets.iter().any(|p| p.name == name);
    let mut name = new.name.clone();
    let mut n = 2;
    while !name.is_empty() && taken(&name) {
        name = format!("{} ({n})", new.name);
        n += 1;
    }
    let id = config.alloc_id();
    config.presets.push(Preset {
        id,
        name,
        rules: new.rules.clone(),
    });
    (id, true)
}

fn home_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(
            r#"(?:^|[^\w./\\~-])((?:[A-Za-z]:|/[A-Za-z])?[/\\]{1,2}(?:Users|home)[/\\]{1,2}[^\s/\\"'`<>|:*?,;(){}\[\]]+)"#,
        )
        .unwrap()
    })
}

pub fn personal_in(preset: &Preset) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut note = |found: &str| {
        if !out.iter().any(|x| x == found) {
            out.push(found.to_string());
        }
    };
    let texts = preset.rules.iter().flat_map(|r| {
        let target = r.target.iter().map(|t| &t.starts);
        let edits = r.edits.iter().flat_map(|e| [&e.find, &e.replace]);
        [&r.name, &r.find, &r.replace]
            .into_iter()
            .chain(target)
            .chain(edits)
    });
    for text in std::iter::once(&preset.name).chain(texts) {
        for (at, kind) in redact::secrets_in(text) {
            let found = &text[at];
            if kind == redact::SECRET {
                note(&clip(found, 12));
            } else if !["noreply@", "git@"].iter().any(|p| found.starts_with(p)) {
                note(found);
            }
        }
        for c in home_re().captures_iter(text) {
            note(&c[1]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Action, Edit, RewriteRule, Source, Target, Unit};

    fn preset(name: &str, find: &str) -> Preset {
        Preset {
            id: 7,
            name: name.to_string(),
            rules: vec![RewriteRule {
                name: String::new(),
                find: find.to_string(),
                ..RewriteRule::default()
            }],
        }
    }

    #[test]
    fn a_preset_goes_through_a_file() {
        let mut p = preset("Short answers", "a");
        p.rules.push(RewriteRule {
            action: Action::Edit,
            target: Some(Target {
                unit: Unit::Section,
                starts: "# Tone".into(),
                source: Some(Source::System),
            }),
            edits: vec![Edit {
                find: "\"x\"\n".into(),
                replace: "ж".into(),
                ..Edit::default()
            }],
            ..RewriteRule::default()
        });
        let text = format!("{:#}", file_with(&p));
        assert!(text.starts_with("{\n  \"presets\": [\n"), "{text}");
        for private in ["\"id\"", "default_preset", "overrides"] {
            assert!(!text.contains(private), "{text}");
        }
        let file = RulesFile::read(&format!("\u{feff}{text}")).unwrap();
        assert_eq!(file.presets[0].name, p.name);
        assert_eq!(file.presets[0].rules, p.rules);
        assert_eq!((file.default_preset, file.overrides.len()), (None, 0));
    }

    #[test]
    fn a_whole_config_is_read_too() {
        let mut cfg = Config::default();
        for name in ["a", "b"] {
            add(&mut cfg, &preset(name, name));
        }
        let file = RulesFile::read(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(file.presets, cfg.presets);
        for (text, reason) in [
            ("not json", "expected"),
            ("{\"name\": \"x\"}", "missing field `presets`"),
            ("{\"presets\": []}", "no presets"),
        ] {
            let said = read(text).unwrap_err();
            assert!(said.contains(reason), "{text}: {said}");
        }
    }

    #[test]
    fn files_are_opened_with_care() {
        let dir = std::env::temp_dir().join(format!("laminar-presets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("preset.json");
        let p = preset("p", "a");
        save(&p, &file).unwrap();
        assert_eq!(open(&file).unwrap()[0].rules, p.rules);
        std::fs::write(&file, b"\x89PNG").unwrap();
        assert_eq!(open(&file).unwrap_err(), "it is not UTF-8 text");
        File::create(&file).unwrap().set_len(MAX_BYTES + 1).unwrap();
        assert_eq!(open(&file).unwrap_err(), "it is larger than 16 MB");
        for unreadable in [dir.clone(), dir.join("missing.json")] {
            assert!(open(&unreadable).is_err());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn added_presets_leave_the_others_alone() {
        let mut cfg = Config::default();
        let mut put = |name: &str, find: &str| {
            let (id, new) = add(&mut cfg, &preset(name, find));
            (id, new, cfg.preset(id).unwrap().name.clone())
        };
        assert_eq!(put("p", "a"), (1, true, "p".into()));
        assert_eq!(put("p", "a"), (1, false, "p".into()));
        assert_eq!(put("p", "b"), (2, true, "p (2)".into()));
        assert_eq!(put("p", "c"), (3, true, "p (3)".into()));
        assert_eq!(put("", "a"), (4, true, String::new()));
        assert_eq!(put("", "b"), (5, true, String::new()));
        assert_eq!(cfg.presets.len(), 5);
        assert_eq!(cfg.default_preset, None);
        assert_eq!(cfg.presets[0].rules, preset("p", "a").rules);
    }

    #[test]
    fn file_names_work_everywhere() {
        for (name, file) in [
            ("My edits", "laminar-My-edits.json"),
            ("Мои  правки", "laminar-Мои-правки.json"),
            ("a/b\\c: \"d\"?\n", "laminar-a-b-c-d.json"),
            ("../..", "laminar-preset.json"),
            ("v1.2.", "laminar-v1.2.json"),
            ("", "laminar-preset.json"),
        ] {
            assert_eq!(file_name(&preset(name, "")), file, "{name:?}");
        }
        assert!(file_name(&preset(&"ж".repeat(300), "")).chars().count() < 80);
    }

    #[test]
    fn tells_what_is_personal() {
        let found = |text: &str| personal_in(&preset("p", text));
        assert_eq!(
            found("mail me@host.io, key sk-ant-api03-ABCDEFGHIJKLMNOP"),
            ["me@host.io", "sk-ant-api03…"]
        );
        for (text, path) in [
            ("in C:\\Users\\jo\\work", "C:\\Users\\jo"),
            ("\"D:\\\\Users\\\\jo\\\\work\"", "D:\\\\Users\\\\jo"),
            ("`C:/Users/jo`", "C:/Users/jo"),
            ("/c/Users/jo/x and /c/Users/jo/y", "/c/Users/jo"),
            ("/home/jo/.claude", "/home/jo"),
            ("(/Users/jo)", "/Users/jo"),
        ] {
            assert_eq!(found(text), [path], "{text}");
        }
        for nothing in [
            "{{laminar.cwd}} and ~/.claude",
            "https://host.io/home/page",
            "/home/<name>, C:\\Users\\{name}",
            "Co-Authored-By: Claude <noreply@anthropic.com>",
            "git@github.com:a/b.git",
        ] {
            assert_eq!(found(nothing), Vec::<String>::new(), "{nothing}");
        }
        let mut p = preset("me@host.io", "");
        p.rules[0].edits = vec![Edit {
            replace: "/home/jo".into(),
            ..Edit::default()
        }];
        assert_eq!(personal_in(&p), ["me@host.io", "/home/jo"]);
    }
}
