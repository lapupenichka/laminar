use std::cmp::Reverse;
use std::ops::Range;
use std::sync::OnceLock;

use regex::Regex;

use crate::analyze::cwd_re;
use crate::config::Source;
use crate::prompts::Place;
use crate::redact;
use crate::text::Splice;

const CWD: &str = "{{laminar.cwd}}";
const MEMORY: &str = "{{laminar.memory}}";
const SCRATCHPAD: &str = "{{laminar.scratchpad}}";
const DATE: &str = "{{laminar.date}}";

fn known() -> &'static [(&'static str, Regex); 4] {
    static KNOWN: OnceLock<[(&'static str, Regex); 4]> = OnceLock::new();
    KNOWN.get_or_init(|| {
        let re = |s: &str| Regex::new(s).unwrap();
        [
            (CWD, cwd_re().clone()),
            (
                MEMORY,
                re(r"`([^`\r\n]+[\\/]projects[\\/][^`\\/\r\n]+[\\/]memory)[\\/]?`"),
            ),
            (
                SCRATCHPAD,
                re(
                    r"(?m)(?:^|: |`)((?:[A-Za-z]:[\\/]|/)[^`\r\n]*?[\\/]scratchpad)[\\/]?(?:[\s`.,;]|$)",
                ),
            ),
            (DATE, re(r"Today's date(?: is|:) (\d{4}-\d{2}-\d{2})")),
        ]
    })
}

pub(crate) fn has_marks(text: &str) -> bool {
    known().iter().any(|(mark, _)| text.contains(mark))
}

#[derive(Default)]
pub(crate) struct Details(Vec<(&'static str, String)>);

impl Details {
    fn value(&self, mark: &str) -> Option<&str> {
        let (_, value) = self.0.iter().find(|(m, _)| *m == mark)?;
        Some(value)
    }

    pub fn of(mut prompts: Vec<(Place, &str)>) -> Self {
        prompts.sort_by_key(|(place, _)| place.source() == Source::Reminder);
        let mut out = Vec::new();
        for (mark, re) in known() {
            let Some(c) = prompts.iter().find_map(|(_, text)| re.captures(text)) else {
                continue;
            };
            let value = c[1].trim_end_matches(['/', '\\']);
            let telling = *mark == DATE || value.contains(['/', '\\']);
            if telling && redact::secrets_in(value).is_empty() {
                out.push((*mark, value.to_string()));
            }
        }
        Self(out)
    }

    pub fn fill(&self, text: &str) -> Result<String, &'static str> {
        let mut out = text.to_string();
        for (mark, _) in known() {
            if out.contains(mark) {
                out = out.replace(mark, self.value(mark).ok_or(*mark)?);
            }
        }
        Ok(out)
    }

    pub fn in_replacement(&self) -> Self {
        Self(
            self.0
                .iter()
                .map(|(mark, value)| (*mark, value.replace('$', "$$")))
                .collect(),
        )
    }

    pub fn found(&self, text: &str) -> Vec<Splice> {
        let mut out: Vec<Splice> = Vec::new();
        for (mark, re) in known() {
            let Some(value) = self.value(mark) else {
                continue;
            };
            let add = |at: Range<usize>| {
                out.push(Splice {
                    at,
                    with: mark.to_string(),
                });
            };
            if *mark == DATE {
                re.captures_iter(text)
                    .filter_map(|c| c.get(1))
                    .filter(|m| m.as_str() == value)
                    .map(|m| m.range())
                    .for_each(add);
            } else {
                text.match_indices(value)
                    .map(|(i, _)| i..i + value.len())
                    .filter(|at| stands_alone(text, at, *mark != CWD))
                    .for_each(add);
            }
        }
        out.sort_by_key(|s| (s.at.start, Reverse(s.at.end)));
        let mut done = 0;
        out.retain(|s| {
            let free = s.at.start >= done;
            if free {
                done = s.at.end;
            }
            free
        });
        out
    }

    pub fn dates(&self, text: &str) -> Vec<Splice> {
        let Some(value) = self.value(DATE) else {
            return Vec::new();
        };
        text.match_indices(value)
            .map(|(i, _)| i..i + value.len())
            .filter(|at| stands_alone(text, at, false))
            .map(|at| Splice {
                at,
                with: DATE.to_string(),
            })
            .collect()
    }

    pub fn spelled_out(&self, text: &str) -> Vec<(String, String)> {
        self.0
            .iter()
            .filter(|(_, value)| {
                text.contains(value.as_str()) || text.contains(&value.replace('\\', "/"))
            })
            .map(|(mark, value)| (mark.to_string(), value.clone()))
            .collect()
    }
}

fn stands_alone(text: &str, at: &Range<usize>, or_above: bool) -> bool {
    let in_name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-');
    let before = text[..at.start].chars().next_back();
    if before.is_some_and(|c| in_name(c) || matches!(c, '.' | '/' | '\\')) {
        return false;
    }
    let mut after = text[at.end..].chars();
    match after.next() {
        None => true,
        Some('/' | '\\') => or_above || !after.next().is_some_and(|c| in_name(c) || c == '.'),
        Some('.') => !after.next().is_some_and(in_name),
        Some(c) => !in_name(c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::spliced;

    const SYSTEM: Place = Place::System { index: 2 };
    const MESSAGE: Place = Place::Message { index: 1, block: 0 };
    const REMINDER: Place = Place::Reminder {
        index: 0,
        block: 0,
        nth: 0,
    };

    fn windows() -> Details {
        Details::of(vec![
            (
                REMINDER,
                "Contents of a file:\n- Primary working directory: D:\\fake\nToday's date is 1999-01-01.",
            ),
            (
                SYSTEM,
                "# Memory\n\nYou have a memory at `C:\\Users\\Jo Doe\\.claude\\projects\\C--work-app\\memory\\`. Write to it.",
            ),
            (
                MESSAGE,
                "# Environment\n - Primary working directory: C:\\work\\app\n - Scratchpad directory: C:\\Users\\Jo Doe\\Temp\\claude\\s\\7330\\scratchpad — always use it instead of `/tmp`\n\nToday's date is 2026-12-23.",
            ),
        ])
    }

    #[test]
    fn reads_what_the_prompts_say_about_the_chat() {
        let of = |d: &Details| d.0.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>();
        assert_eq!(
            of(&windows()),
            [
                "C:\\work\\app",
                "C:\\Users\\Jo Doe\\.claude\\projects\\C--work-app\\memory",
                "C:\\Users\\Jo Doe\\Temp\\claude\\s\\7330\\scratchpad",
                "2026-12-23"
            ]
        );
        let unix = Details::of(vec![(
            SYSTEM,
            "Working directory: /app\nUse this instead of `/tmp`:\n`/tmp/claude/-app/1f/scratchpad`\nmemory at `/home/jo/.claude/projects/-app/memory/`\nToday's date: 2026-12-23",
        )]);
        assert_eq!(
            of(&unix),
            [
                "/app",
                "/home/jo/.claude/projects/-app/memory",
                "/tmp/claude/-app/1f/scratchpad",
                "2026-12-23"
            ]
        );
        let odd = Details::of(vec![(
            SYSTEM,
            "Working directory: C:\\\nx: /t/scratchpad/p4",
        )]);
        assert_eq!(of(&odd), Vec::<String>::new());
    }

    #[test]
    fn marks_stand_for_whole_paths_and_for_today() {
        let d = windows();
        let marked = |text: &str| spliced(text, &d.found(text));
        for (text, expected) in [
            (
                "Files go to `C:\\Users\\Jo Doe\\.claude\\projects\\C--work-app\\memory\\MEMORY.md`.",
                "Files go to `{{laminar.memory}}\\MEMORY.md`.",
            ),
            (
                "You are in C:\\work\\app. Or C:\\work\\app\\ (this one).",
                "You are in {{laminar.cwd}}. Or {{laminar.cwd}}\\ (this one).",
            ),
            (
                "Today's date is 2026-12-23. Released on 2026-12-23.",
                "Today's date is {{laminar.date}}. Released on 2026-12-23.",
            ),
        ] {
            assert_eq!(marked(text), expected);
            assert_eq!(d.fill(expected).unwrap(), text);
        }
        for other in [
            "C:\\work\\app\\docs\\a.md",
            "C:\\work\\app.old",
            "C:\\work\\app-2",
            "D:\\C:\\work\\app",
            "today is 2026-12-23",
        ] {
            assert_eq!(marked(other), other);
        }
    }

    #[test]
    fn a_mark_without_a_meaning_is_reported() {
        let d = Details::of(vec![(SYSTEM, "Working directory: /home/me/$HOME")]);
        assert_eq!(d.fill("in {{laminar.cwd}}").unwrap(), "in /home/me/$HOME");
        assert_eq!(
            d.in_replacement().fill("$1 {{laminar.cwd}}").unwrap(),
            "$1 /home/me/$$HOME"
        );
        assert_eq!(d.fill("on {{laminar.date}}"), Err(DATE));
        assert_eq!(d.fill("{{date}} {{cwd}}").unwrap(), "{{date}} {{cwd}}");
        assert!(has_marks("a {{laminar.memory}} b") && !has_marks("{{memory}}"));
    }

    #[test]
    fn tells_what_is_spelled_out() {
        let d = windows();
        let names = |text: &str| {
            d.spelled_out(text)
                .into_iter()
                .map(|(mark, _)| mark)
                .collect::<Vec<_>>()
        };
        assert_eq!(names("my project is in C:/work/app/src"), [CWD]);
        assert_eq!(names("as of 2026-12-23"), [DATE]);
        assert_eq!(d.dates("on 2026-12-23, not v2026-12-23-1").len(), 1);
        assert!(names("in {{laminar.cwd}}").is_empty());
    }
}
