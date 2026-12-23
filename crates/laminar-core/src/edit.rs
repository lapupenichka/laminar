mod anchor;

use std::borrow::Cow;
use std::collections::HashSet;
use std::ops::Range;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::{Action, Edit, RewriteRule, Source, Target, Unit};
use crate::details::Details;
use crate::diff::{self, DiffOptions, DiffResult};
use crate::engine::SaveOutcome;
use crate::prompts::{self, Place, PromptKind};
use crate::redact;
use crate::rewrite::{CompiledPreset, CompiledRule, Trace, Traced, trace, units};
use crate::text::{Splice, clip, spliced};
use anchor::{Context, Shown, anchored, changed_lines, changes_between};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Same,
    Changed,
    Removed,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PromptsView {
    pub preset_id: Option<u64>,
    pub preset: Option<String>,
    pub prompts: Vec<PromptView>,
    pub stale: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PromptView {
    pub place: Place,
    pub kind: PromptKind,
    pub title: String,
    pub cache: Option<String>,
    pub tools: Vec<String>,
    pub state: State,
    pub text: String,
    pub next: Option<String>,
    pub diff: Option<DiffResult>,
    pub sections: Vec<SectionView>,
    pub rules: Vec<usize>,
    pub changed_by: Vec<usize>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SectionView {
    pub level: usize,
    pub title: String,
    pub key: Option<Cow<'static, str>>,
    pub state: State,
    pub at: [usize; 2],
    pub next_at: [usize; 2],
    pub rules: Vec<usize>,
}

fn state_of(before: &str, after: &str) -> State {
    if after.trim().is_empty() && !before.trim().is_empty() {
        State::Removed
    } else if before.trim_end() == after.trim_end() {
        State::Same
    } else {
        State::Changed
    }
}

fn prompt_view(t: Traced) -> PromptView {
    let before = Shown::new(&t.prompt.text);
    let after = Shown::new(&t.after);
    let state = if t.after == t.prompt.text {
        State::Same
    } else if t.after.trim().is_empty() {
        State::Removed
    } else {
        State::Changed
    };
    let utf16 = |s: &Shown, r: &Range<usize>| {
        [r.start, r.end].map(|raw| prompts::utf16_len(&s.text[..s.shown_at(raw)]))
    };
    let sections = t
        .sections
        .iter()
        .zip(&t.spans)
        .zip(&t.section_rules)
        .map(|((s, span), rules)| SectionView {
            level: s.level,
            title: redact::redact_text(&s.title),
            key: s.key.map(Cow::Borrowed),
            state: state_of(&t.prompt.text[s.range.clone()], &t.after[span.clone()]),
            at: utf16(&before, &s.range),
            next_at: utf16(&after, span),
            rules: rules.clone(),
        })
        .collect();
    let diff = (state == State::Changed).then(|| {
        let whole = DiffOptions {
            context: None,
            ..DiffOptions::default()
        };
        diff::diff_text(&before.text, &after.text, &whole)
    });
    PromptView {
        place: t.prompt.place,
        kind: t.prompt.kind,
        title: redact::redact_text(&prompts::title_of(&t.prompt.text)),
        cache: t.prompt.cache,
        tools: t.prompt.tools,
        state,
        next: (state == State::Changed).then_some(after.text),
        text: before.text,
        diff,
        sections,
        rules: t.rules,
        changed_by: t.changed_by,
    }
}

fn prompt_texts(body: &[u8]) -> Vec<String> {
    serde_json::from_slice::<Value>(body)
        .map(|v| prompts::collect(&v).into_iter().map(|p| p.text).collect())
        .unwrap_or_default()
}

pub(crate) fn view(
    body: &[u8],
    preset: Option<&CompiledPreset>,
    sent: &[u8],
    ultracode: bool,
) -> Option<PromptsView> {
    let rules = preset.map_or(&[][..], |p| &p.rules);
    let t = trace(body, rules.iter(), ultracode)?;
    Some(PromptsView {
        preset_id: preset.map(|p| p.id),
        preset: preset.map(|p| p.name.clone()),
        stale: prompt_texts(&t.body) != prompt_texts(sent),
        prompts: t.prompts.into_iter().map(prompt_view).collect(),
    })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Change {
    Write { text: String, whole: bool },
    Remove,
    Restore,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EditRequest {
    pub id: u64,
    pub place: Place,
    pub section: Option<usize>,
    pub change: Change,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EditOutcome {
    #[serde(flatten)]
    pub save: SaveOutcome,
    pub preset_id: Option<u64>,
    pub dropped: Vec<RewriteRule>,
    pub added: Option<RewriteRule>,
    pub fixed: Vec<(String, String)>,
}

impl EditOutcome {
    pub fn changes_rules(&self) -> bool {
        self.added.is_some() || !self.dropped.is_empty()
    }
}

#[derive(Debug)]
pub(crate) struct Plan {
    pub drop: Vec<usize>,
    pub add: Option<RewriteRule>,
    pub fixed: Vec<(String, String)>,
}

const SHORT: usize = 200;
const NAME_CHARS: usize = 60;

const NOT_THERE: &str = "this text is no longer in the request";

fn unit_text(t: &Traced, section: Option<usize>) -> Option<&str> {
    match section {
        None => Some(&t.after),
        Some(k) => t.spans.get(k).map(|s| t.after[s.clone()].trim_end()),
    }
}

pub(crate) fn plan(
    body: &[u8],
    preset: Option<&CompiledPreset>,
    place: Place,
    section: Option<usize>,
    change: &Change,
) -> Result<Plan, String> {
    let rules = preset.map_or(&[][..], |p| &p.rules);
    let now = trace(body, rules.iter(), false).ok_or("the request is not JSON")?;
    let t = now.get(place).ok_or(NOT_THERE)?;
    let own = match section {
        None => t.rules.clone(),
        Some(k) => t.section_rules.get(k).ok_or(NOT_THERE)?.clone(),
    };
    let others: Vec<&CompiledRule> = rules.iter().filter(|r| !own.contains(&r.index)).collect();
    let nothing = |own| {
        Ok(Plan {
            drop: own,
            add: None,
            fixed: Vec::new(),
        })
    };
    let wanted = match change {
        Change::Restore => return nothing(own),
        Change::Remove => None,
        Change::Write { text, .. } if text.trim().is_empty() => None,
        Change::Write { text, whole } => Some((text, *whole)),
    };

    let base = trace(body, others.iter().copied(), false).ok_or(NOT_THERE)?;
    let raw = base
        .get(place)
        .and_then(|t| unit_text(t, section))
        .ok_or(NOT_THERE)?;
    if raw.trim().is_empty() {
        return Err("another rule already leaves this text out".to_string());
    }
    let rule = RewriteRule {
        name: name_for(raw),
        target: Some(target_for(&base, place, section, raw)),
        action: Action::Remove,
        ..RewriteRule::default()
    };
    let works = |rule: &RewriteRule, want: &str| {
        let Ok(Some(new)) = CompiledRule::compile(rule, usize::MAX) else {
            return false;
        };
        trace(body, others.iter().copied().chain([&new]), false)
            .and_then(|t| Some(unit_text(t.get(place)?, section)? == want))
            .unwrap_or(false)
    };
    let Some((text, whole)) = wanted else {
        return if works(&rule, "") {
            Ok(Plan {
                drop: own,
                add: Some(rule),
                fixed: Vec::new(),
            })
        } else {
            Err(cannot_tell())
        };
    };

    let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
    if section.is_some() {
        text.truncate(text.trim_end().len());
    }
    let details = &base.details;
    let marked = |text: &str| spliced(text, &details.found(text));
    let text = taken_over(details, &Shown::new(raw).text, &text);
    let before = raw;
    let raw = marked(raw);
    let shown = Shown::new(&raw);
    let changes = shown.to_raw(changes_between(&shown.text, &text));
    if changes.is_empty() {
        return nothing(own);
    }
    let new = spliced(&raw, &changes);
    let want = details
        .fill(&new)
        .map_err(|mark| format!("this request does not say what {mark} is"))?;
    let edit = |edits: Vec<Edit>| RewriteRule {
        action: Action::Edit,
        edits,
        ..rule.clone()
    };
    let set = RewriteRule {
        action: Action::Set,
        replace: new.clone(),
        ..rule.clone()
    };
    let target = rule.target.as_ref().expect("set above");
    let rivals: Vec<String> = base
        .prompts
        .iter()
        .flat_map(|t| {
            units(target, t.prompt.place, &t.after)
                .into_iter()
                .map(|u| &t.after[u.own])
        })
        .filter(|t| *t != before)
        .map(marked)
        .collect();
    let mut candidates = Vec::new();
    if !whole {
        let secrets: Vec<Range<usize>> = redact::secrets_in(&raw)
            .into_iter()
            .map(|(r, _)| r)
            .collect();
        let context = Context {
            text: &raw,
            secrets: &secrets,
            rivals: &[],
            edges: true,
        };
        let small = |edits: &Vec<Edit>| {
            let quoted: usize = edits.iter().map(|e| e.find.len()).sum();
            quoted <= raw.len() / 2 || raw.len() <= SHORT
        };
        candidates.push(anchored(&context, changes.clone()));
        candidates.push(anchored(
            &Context {
                rivals: &rivals,
                edges: false,
                ..context
            },
            changes,
        ));
        candidates.retain(small);
    }
    let exact = vec![Edit {
        find: raw,
        replace: new,
        ..Edit::default()
    }];
    let rule = candidates
        .into_iter()
        .map(edit)
        .chain([set, edit(exact)])
        .find(|rule| works(rule, &want))
        .ok_or_else(cannot_tell)?;
    let says: Vec<&str> = std::iter::once(&rule.replace)
        .chain(rule.edits.iter().map(|e| &e.replace))
        .map(String::as_str)
        .collect();
    Ok(Plan {
        drop: own,
        fixed: details.spelled_out(&says.join("\n")),
        add: Some(rule),
    })
}

fn taken_over(details: &Details, old: &str, new: &str) -> String {
    let changed = changed_lines(old, new);
    let within = |s: &Splice, r: &Range<usize>| r.start <= s.at.start && s.at.end <= r.end;
    let mut spare = details.found(old);
    spare.retain(|s| changed.iter().any(|(o, _)| within(s, o)));
    let (mut marks, kept): (Vec<Splice>, Vec<Splice>) = details
        .found(new)
        .into_iter()
        .partition(|s| !changed.iter().any(|(_, n)| within(s, n)));
    let dates = details.dates(new).into_iter();
    for s in kept
        .into_iter()
        .chain(dates.filter(|s| changed.iter().any(|(_, n)| within(s, n))))
    {
        let free = marks
            .iter()
            .all(|m| m.at.end <= s.at.start || s.at.end <= m.at.start);
        if free && let Some(i) = spare.iter().position(|had| had.with == s.with) {
            spare.swap_remove(i);
            marks.push(s);
        }
    }
    marks.sort_by_key(|s| s.at.start);
    spliced(new, &marks)
}

fn cannot_tell() -> String {
    "laminar cannot tell this part from the rest of the request; edit the whole prompt instead"
        .to_string()
}

fn name_for(raw: &str) -> String {
    clip(&redact::redact_text(&prompts::title_of(raw)), NAME_CHARS)
}

fn target_for(base: &Trace, place: Place, section: Option<usize>, raw: &str) -> Target {
    let mut target = Target {
        unit: match section {
            None => Unit::Prompt,
            Some(_) => Unit::Section,
        },
        starts: prompts::start_of(raw),
        source: None,
    };
    let sources: HashSet<Source> = base
        .prompts
        .iter()
        .filter(|t| !units(&target, t.prompt.place, &t.after).is_empty())
        .map(|t| t.prompt.place.source())
        .collect();
    if sources.iter().any(|s| *s != place.source()) {
        target.source = Some(place.source());
    }
    target
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::anchor::tests::Dice;
    use super::*;
    use crate::config::{At, Config, Preset};
    use crate::rewrite::{CompiledConfig, Doc, apply_preset};

    const AGENT: &str = "\nYou are an agent working with the user toward their goals.\n\n# Harness\n - Text you output is shown to the user.\n - Tools run behind a permission mode.\n\n# Memory\nYou have a memory.\n\n## Files\nOne fact per file.\n\n# Environment\n - Platform: win32\n\n# Style\nBe brief.";

    fn body() -> Vec<u8> {
        json!({
            "model": "claude-opus-5-6",
            "system": [
                {"type": "text", "text": "x-anthropic-billing-header: cc_version=2.1.356.8a5; cc_entrypoint=cli;"},
                {"type": "text", "text": "You are Claude Code, Anthropic's official CLI for Claude.", "cache_control": {"type": "ephemeral"}},
                {"type": "text", "text": AGENT, "cache_control": {"type": "ephemeral"}}
            ],
            "messages": [
                {"role": "user", "content": [
                    {"type": "text", "text": "<system-reminder>\nUse this context:\n# userEmail\nThe address is me@host.io. Keep it private.\n# currentDate\nTuesday\n</system-reminder>"},
                    {"type": "text", "text": "hi"}
                ]},
                {"role": "system", "content": "# Environment\r\n - Shell: PowerShell\r\n\r\nToday's date is 2026-12-23."}
            ]
        })
        .to_string()
        .into_bytes()
    }

    const PROMPT: Place = Place::System { index: 2 };
    const NOTE: Place = Place::Message { index: 1, block: 0 };
    const REMINDER: Place = Place::Reminder {
        index: 0,
        block: 0,
        nth: 0,
    };

    fn compiled(rules: &[RewriteRule]) -> CompiledConfig {
        CompiledConfig::compile(&Config {
            presets: vec![Preset {
                id: 1,
                name: "p".into(),
                rules: rules.to_vec(),
            }],
            default_preset: Some(1),
            ..Config::default()
        })
    }

    fn write(text: &str) -> Change {
        Change::Write {
            text: text.into(),
            whole: false,
        }
    }

    fn after(
        rules: &[RewriteRule],
        place: Place,
        section: Option<usize>,
        change: Change,
    ) -> Result<Vec<RewriteRule>, String> {
        let c = compiled(rules);
        let p = plan(&body(), c.preset(1), place, section, &change)?;
        let mut out: Vec<RewriteRule> = rules
            .iter()
            .enumerate()
            .filter(|(i, _)| !p.drop.contains(i))
            .map(|(_, r)| r.clone())
            .collect();
        out.extend(p.add);
        Ok(out)
    }

    fn sent(rules: &[RewriteRule]) -> Value {
        let c = compiled(rules);
        let b = body();
        let mut doc = Doc::new(&b);
        let a = apply_preset(&mut doc, c.preset(1).unwrap());
        assert_eq!(a.warnings, Vec::<String>::new());
        serde_json::from_slice(&doc.finish().unwrap_or(b)).unwrap()
    }

    fn seen(rules: &[RewriteRule]) -> PromptsView {
        let c = compiled(rules);
        view(&body(), c.preset(1), &body(), false).unwrap()
    }

    fn find(v: &PromptsView, place: Place) -> &PromptView {
        v.prompts.iter().find(|p| p.place == place).unwrap()
    }

    fn section_text(p: &PromptView, k: usize) -> String {
        let text: Vec<u16> = p.next.as_ref().unwrap_or(&p.text).encode_utf16().collect();
        let [a, b] = p.sections[k].next_at;
        String::from_utf16(&text[a..b])
            .unwrap()
            .trim_end()
            .to_string()
    }

    #[test]
    fn an_edited_line_becomes_a_small_change_of_its_section() {
        let v = seen(&[]);
        let p = find(&v, PROMPT);
        let titles: Vec<&str> = p.sections.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "You are an agent working with the user toward their goals.",
                "Harness",
                "Memory",
                "Files",
                "Environment",
                "Style"
            ]
        );
        let old = section_text(p, 1);
        let new = old.replace("shown to the user", "hidden");
        let rules = after(&[], PROMPT, Some(1), write(&new)).unwrap();
        assert_eq!(rules.len(), 1);
        let r = &rules[0];
        assert_eq!((r.action, r.name.as_str()), (Action::Edit, "Harness"));
        assert_eq!(
            r.target,
            Some(Target {
                unit: Unit::Section,
                starts: "# Harness".into(),
                source: None
            })
        );
        assert_eq!(r.edits.len(), 1);
        assert!(r.edits[0].find.len() < 40, "{:?}", r.edits);
        assert_eq!(
            sent(&rules)["system"][2]["text"],
            AGENT.replace("shown to the user", "hidden")
        );

        let v = seen(&rules);
        let p = find(&v, PROMPT);
        assert_eq!(p.state, State::Changed);
        assert_eq!(p.sections[1].state, State::Changed);
        assert_eq!(p.sections[1].rules, [0]);
        assert_eq!(p.sections[2].state, State::Same);
        assert_eq!(p.changed_by, [0]);
        assert_eq!(section_text(p, 1), new);
        assert_eq!(section_text(p, 5), "# Style\nBe brief.");
        assert!(v.stale, "the captured request went out without the rule");
        assert_eq!(
            (
                p.diff.as_ref().unwrap().added,
                p.diff.as_ref().unwrap().removed
            ),
            (1, 1)
        );
    }

    #[test]
    fn a_second_edit_replaces_the_first() {
        let once = after(
            &[],
            PROMPT,
            Some(1),
            write(
                "# Harness\n - Text you output is hidden.\n - Tools run behind a permission mode.",
            ),
        )
        .unwrap();
        let twice = after(
            &once,
            PROMPT,
            Some(1),
            write("# Harness\n - Text you output is hidden.\n - Tools just run."),
        )
        .unwrap();
        assert_eq!(twice.len(), 1);
        assert_eq!(
            sent(&twice)["system"][2]["text"],
            AGENT
                .replace("shown to the user", "hidden")
                .replace("run behind a permission mode", "just run")
        );
        let back = after(
            &twice,
            PROMPT,
            Some(1),
            write("# Harness\n - Text you output is shown to the user.\n - Tools run behind a permission mode."),
        )
        .unwrap();
        assert!(back.is_empty());
        assert!(
            after(&twice, PROMPT, Some(1), Change::Restore)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn sections_and_whole_prompts_can_be_removed_and_restored() {
        let rules = after(&[], PROMPT, Some(2), Change::Remove).unwrap();
        assert_eq!(rules[0].action, Action::Remove);
        let text = sent(&rules)["system"][2]["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(!text.contains("# Memory") && !text.contains("## Files"));
        assert!(text.contains("permission mode.\n\n# Environment"));
        let v = seen(&rules);
        let states: Vec<State> = find(&v, PROMPT).sections.iter().map(|s| s.state).collect();
        use State::*;
        assert_eq!(states, [Same, Same, Removed, Removed, Same, Same]);

        let rules = after(&rules, PROMPT, Some(5), Change::Remove).unwrap();
        let text = sent(&rules)["system"][2]["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(text.ends_with(" - Platform: win32"));
        let rules = after(&rules, PROMPT, Some(2), Change::Restore).unwrap();
        assert_eq!(rules.len(), 1);

        let rules = after(&[], PROMPT, None, write("  \n")).unwrap();
        assert_eq!(rules[0].action, Action::Remove);
        assert_eq!(sent(&rules)["system"].as_array().unwrap().len(), 2);
        assert_eq!(find(&seen(&rules), PROMPT).state, State::Removed);
    }

    #[test]
    fn whole_prompt_and_section_edits_add_up() {
        let whole = AGENT.replace("One fact", "Two facts") + "\n\n# Extra\nSpeak Russian.";
        let rules = after(&[], PROMPT, None, write(&whole)).unwrap();
        assert_eq!(rules[0].action, Action::Edit);
        assert_eq!(rules[0].edits.last().unwrap().at, At::End);
        let v = seen(&rules);
        let p = find(&v, PROMPT);
        assert_eq!(p.rules, [0]);
        assert_eq!(section_text(p, 3), "## Files\nTwo facts per file.");

        let rules = after(&rules, PROMPT, Some(4), Change::Remove).unwrap();
        assert_eq!(rules.len(), 2);
        let want = whole.replace("# Environment\n - Platform: win32\n\n", "");
        assert_eq!(sent(&rules)["system"][2]["text"], want);
        let more = want.replace("Speak Russian", "Speak English");
        let rules = after(&rules, PROMPT, None, write(&more)).unwrap();
        assert_eq!(rules.len(), 2);
        assert_eq!(sent(&rules)["system"][2]["text"], more);
    }

    #[test]
    fn the_same_heading_in_two_places_is_told_apart() {
        let rules = after(&[], PROMPT, Some(4), Change::Remove).unwrap();
        assert_eq!(
            rules[0].target.as_ref().unwrap().source,
            Some(Source::System)
        );
        let out = sent(&rules);
        assert!(
            !out["system"][2]["text"]
                .as_str()
                .unwrap()
                .contains("# Environment")
        );
        assert!(
            out["messages"][1]["content"]
                .as_str()
                .unwrap()
                .contains("# Environment")
        );
    }

    #[test]
    fn masked_text_survives_an_edit_around_it() {
        let v = seen(&[]);
        let p = find(&v, REMINDER);
        assert_eq!(p.sections[1].title, "userEmail");
        let old = section_text(p, 1);
        assert_eq!(
            old,
            format!(
                "# userEmail\nThe address is {}. Keep it private.",
                redact::EMAIL
            )
        );
        let new = old
            .replace("The address", "Their address")
            .replace("private", "to yourself");
        for whole in [false, true] {
            let change = Change::Write {
                text: new.clone(),
                whole,
            };
            let rules = after(&[], REMINDER, Some(1), change).unwrap();
            let text = sent(&rules)["messages"][0]["content"][0]["text"]
                .as_str()
                .unwrap()
                .to_string();
            assert!(
                text.contains(
                    "# userEmail\nTheir address is me@host.io. Keep it to yourself.\n# currentDate"
                ),
                "{text}"
            );
            let quoted = rules[0].edits.iter().any(|e| e.find.contains("me@host.io"));
            assert!(!quoted, "{:?}", rules[0].edits);
        }
        let gone = old.replace(redact::EMAIL, "a secret");
        let rules = after(&[], REMINDER, Some(1), write(&gone)).unwrap();
        assert!(!sent(&rules).to_string().contains("me@host.io"));
        let cut = old.replace("<email redacted>", "<email>");
        let rules = after(&[], REMINDER, Some(1), write(&cut)).unwrap();
        let text = sent(&rules).to_string();
        assert!(text.contains("The address is <email>. Keep") && !text.contains("me@host.io"));
    }

    #[test]
    fn windows_line_ends_are_kept_where_nothing_changed() {
        let v = seen(&[]);
        let p = find(&v, NOTE);
        assert!(!p.text.contains('\r'));
        let old = section_text(p, 0);
        assert_eq!(old, "# Environment\n - Shell: PowerShell");
        let rules = after(
            &[],
            NOTE,
            Some(0),
            write(&old.replace("PowerShell", "bash")),
        )
        .unwrap();
        assert_eq!(
            sent(&rules)["messages"][1]["content"],
            "# Environment\r\n - Shell: bash\r\n\r\nToday's date is 2026-12-23."
        );
    }

    #[test]
    fn short_volatile_texts_are_matched_by_what_stays() {
        let rules = after(&[], NOTE, Some(1), Change::Remove).unwrap();
        assert_eq!(rules[0].target.as_ref().unwrap().starts, "Today's date is");
        assert_eq!(
            sent(&rules)["messages"][1]["content"],
            "# Environment\r\n - Shell: PowerShell"
        );
        let billing = after(&[], Place::System { index: 0 }, None, Change::Remove).unwrap();
        assert_eq!(
            billing[0].target.as_ref().unwrap().starts,
            "x-anthropic-billing-header:"
        );
    }

    #[test]
    fn a_rewrite_from_scratch_is_kept_whole() {
        let rules = after(
            &[],
            PROMPT,
            None,
            write("You are a pirate. Answer in rhymes."),
        )
        .unwrap();
        assert_eq!(rules[0].action, Action::Set);
        assert_eq!(
            sent(&rules)["system"][2]["text"],
            "You are a pirate. Answer in rhymes."
        );
        let v = seen(&rules);
        assert_eq!(
            find(&v, PROMPT).next.as_deref(),
            Some("You are a pirate. Answer in rhymes.")
        );
        assert!(
            after(&rules, PROMPT, None, Change::Restore)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn plain_rules_keep_working_underneath() {
        let mask = RewriteRule {
            name: "mask".into(),
            find: "win32".into(),
            replace: "linux".into(),
            ..RewriteRule::default()
        };
        let v = seen(std::slice::from_ref(&mask));
        let p = find(&v, PROMPT);
        assert_eq!(p.sections[4].state, State::Changed);
        assert!(p.sections[4].rules.is_empty() && p.rules.is_empty());
        assert_eq!(p.changed_by, [0]);
        let rules = after(
            &[mask],
            PROMPT,
            Some(4),
            write("# Environment\n - Platform: linux, really"),
        )
        .unwrap();
        assert_eq!(rules.len(), 2);
        assert!(
            sent(&rules)["system"][2]["text"]
                .as_str()
                .unwrap()
                .contains(" - Platform: linux, really\n\n# Style")
        );
        let raw = RewriteRule {
            name: "raw".into(),
            scope: crate::config::Scope::Raw,
            find: "Be brief.\"".into(),
            replace: "Be nice.\"".into(),
            ..RewriteRule::default()
        };
        let v = seen(&[raw]);
        let p = find(&v, PROMPT);
        assert_eq!(p.sections[5].state, State::Changed);
        assert_eq!(p.sections[4].state, State::Same);
        assert_eq!(section_text(p, 5), "# Style\nBe nice.");
    }

    #[test]
    fn a_text_left_out_elsewhere_cannot_be_edited() {
        let rules = after(&[], PROMPT, None, Change::Remove).unwrap();
        assert!(after(&rules, PROMPT, Some(1), write("# Harness\nx")).is_err());
        assert!(after(&[], Place::System { index: 9 }, None, Change::Remove).is_err());
        assert!(after(&[], PROMPT, Some(99), Change::Remove).is_err());
    }

    #[test]
    fn parts_that_start_the_same_are_edited_apart() {
        let list = |items: &str| {
            format!("The following skills are available for use with the Skill tool:\n\n{items}")
        };
        let (first, more) = (
            list("- one: does this\n- two: does that"),
            list("- three: does more"),
        );
        let body = json!({"messages": [
            {"role": "user", "content": "hi"},
            {"role": "system", "content": first},
            {"role": "assistant", "content": "ok"},
            {"role": "user", "content": "go on"},
            {"role": "system", "content": more}
        ]})
        .to_string()
        .into_bytes();
        let at = |index| Place::Message { index, block: 0 };
        let run = |rules: &[RewriteRule]| {
            let c = compiled(rules);
            let mut doc = Doc::new(&body);
            let warnings = apply_preset(&mut doc, c.preset(1).unwrap()).warnings;
            assert_eq!(warnings, Vec::<String>::new());
            let v: Value = serde_json::from_slice(&doc.finish().unwrap()).unwrap();
            let text = |i: usize| v["messages"][i]["content"].as_str().unwrap().to_string();
            (text(1), text(4))
        };
        let add = |rules: &[RewriteRule], index, text: &str, whole| {
            let c = compiled(rules);
            let change = Change::Write {
                text: text.into(),
                whole,
            };
            let p = plan(&body, c.preset(1), at(index), Some(0), &change).unwrap();
            assert!(p.drop.is_empty(), "the other list keeps its rule");
            let mut out = rules.to_vec();
            out.extend(p.add);
            out
        };
        let (first2, more2) = (
            format!("{first}\n- mine: too"),
            format!("{more}\n- last: one"),
        );
        for whole in [false, true] {
            let rules = add(&[], 1, &first2, whole);
            assert_eq!(run(&rules), (first2.clone(), more.clone()));
            let rules = add(&rules, 4, &more2, whole);
            assert_eq!(run(&rules), (first2.clone(), more2.clone()));
        }
        let rules = add(&[], 4, &more2, false);
        assert_eq!(run(&rules), (first.clone(), more2.clone()));

        let c = compiled(&[]);
        let p = plan(&body, c.preset(1), at(4), Some(0), &Change::Remove).unwrap();
        let c = compiled(&[p.add.unwrap()]);
        let mut doc = Doc::new(&body);
        apply_preset(&mut doc, c.preset(1).unwrap());
        let v: Value = serde_json::from_slice(&doc.finish().unwrap()).unwrap();
        assert_eq!(
            v["messages"].as_array().unwrap().len(),
            3,
            "removing takes all of them"
        );
    }

    fn chat(name: &str, date: &str) -> Vec<u8> {
        json!({
            "system": [{"type": "text", "text": format!("You are an agent.\n\n# Memory\n\nYou have a memory at `C:\\Users\\me\\.claude\\projects\\C--work-{name}\\memory\\`. This directory already exists, write to it directly.\n\nOne fact per file.\n\nLink them.\n\n# Style\nBe brief.")}],
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": "system", "content": format!("# Environment\nYou are here:\n - Primary working directory: C:\\work\\{name}\n - Platform: win32\n\nToday's date is {date}.")}
            ]
        })
        .to_string()
        .into_bytes()
    }

    fn in_two_chats(
        place: Place,
        section: Option<usize>,
        whole: bool,
        edit: impl Fn(&str) -> String,
    ) -> Result<([String; 2], Plan), String> {
        let chats = [chat("one", "2026-12-23"), chat("two", "2026-12-24")];
        let none = compiled(&[]);
        let text = {
            let t = trace(&chats[0], std::iter::empty(), false).unwrap();
            unit_text(t.get(place).unwrap(), section)
                .unwrap()
                .to_string()
        };
        let change = Change::Write {
            text: edit(&text),
            whole,
        };
        let plan = plan(&chats[0], none.preset(1), place, section, &change)?;
        let c = compiled(plan.add.as_slice());
        let texts = chats.map(|body| {
            let t = trace(&body, c.preset(1).unwrap().rules.iter(), false).unwrap();
            unit_text(t.get(place).unwrap(), section)
                .unwrap_or_default()
                .to_string()
        });
        Ok((texts, plan))
    }

    #[test]
    fn a_rule_leaves_the_details_of_its_chat_open() {
        const SYSTEM: Place = Place::System { index: 0 };
        for whole in [false, true] {
            let ([one, two], plan) = in_two_chats(SYSTEM, Some(1), whole, |_| {
                "# Memory\n\nNotes live in `C:\\Users\\me\\.claude\\projects\\C--work-one\\memory\\`: short ones.".into()
            })
            .unwrap();
            assert!(one.contains("`C:\\Users\\me\\.claude\\projects\\C--work-one\\memory\\`"));
            assert_eq!(
                two,
                one.replace("one", "two")
                    .replace("short twos", "short ones")
            );
            assert_eq!(plan.fixed, []);

            let ([one, two], _) = in_two_chats(SYSTEM, Some(1), whole, |t| {
                t.replace("This directory already exists, write", "Write")
            })
            .unwrap();
            assert!(one.contains("C--work-one\\memory\\`. Write to it"));
            assert_eq!(two, one.replace("work-one", "work-two"));

            let ([one, two], plan) = in_two_chats(NOTE, None, whole, |t| {
                t.replace("You are here", "This is where you are")
                    .replace(" - Platform: win32\n", "")
            })
            .unwrap();
            assert!(one.contains("This is where you are") && !one.contains("win32"));
            assert_eq!(
                two,
                one.replace("work\\one", "work\\two")
                    .replace("-23.", "-24.")
            );
            assert_eq!(plan.fixed, []);
        }
    }

    #[test]
    fn a_detail_typed_in_addition_is_kept() {
        for whole in [false, true] {
            let ([_, two], plan) = in_two_chats(NOTE, Some(0), whole, |t| {
                format!("{t}\n - My main project: C:\\work\\one")
            })
            .unwrap();
            assert!(two.contains("directory: C:\\work\\two\n"));
            assert!(two.ends_with("main project: C:\\work\\one"));
            assert_eq!(
                plan.fixed,
                [("{{laminar.cwd}}".to_string(), "C:\\work\\one".to_string())]
            );

            let ([one, two], plan) = in_two_chats(NOTE, Some(0), whole, |t| {
                format!("{t}\n - Stay in {{{{laminar.cwd}}}}.")
            })
            .unwrap();
            assert!(one.ends_with("Stay in C:\\work\\one."));
            assert!(two.ends_with("Stay in C:\\work\\two."));
            assert_eq!(plan.fixed, []);
        }
        let ([one, two], plan) = in_two_chats(NOTE, None, false, |t| {
            let rest = t.replace(" - Primary working directory: C:\\work\\one\n", "");
            let rest = rest.replace("Today's date is 2026-12-23.", "Date: 2026-12-23.");
            format!("Folder: C:\\work\\one\n{rest}")
        })
        .unwrap();
        assert!(one.starts_with("Folder: C:\\work\\one\n") && one.ends_with("Date: 2026-12-23."));
        assert!(two.starts_with("Folder: C:\\work\\two\n") && two.ends_with("Date: 2026-12-24."));
        assert_eq!(plan.fixed, []);
        let (_, plan) = in_two_chats(NOTE, Some(0), false, |t| {
            t.replace("C:\\work\\one", "{{laminar.cwd}}")
        })
        .unwrap();
        assert_eq!(plan.add, None);
        let e = in_two_chats(NOTE, Some(0), false, |t| {
            format!("{t} {{{{laminar.scratchpad}}}}")
        })
        .unwrap_err();
        assert!(e.contains("{{laminar.scratchpad}}"), "{e}");
    }

    #[test]
    fn no_edit_carries_the_details_of_one_chat_to_another() {
        let words = ["the", "rule", "- item", "short,", "\n", "\n\n", "notes."];
        for seed in 0..200 {
            let whole = seed % 2 == 0;
            let (place, section) = [
                (Place::System { index: 0 }, Some(1)),
                (Place::System { index: 0 }, None),
                (NOTE, Some(0)),
                (NOTE, None),
            ][seed as usize % 4];
            let edit = |text: &str| {
                let mut d = Dice(seed);
                let mut parts: Vec<String> = text.split(' ').map(str::to_string).collect();
                for _ in 0..d.roll(8) + 1 {
                    let at = d.roll(parts.len());
                    match d.roll(3) {
                        0 if parts.len() > 3 => drop(parts.remove(at)),
                        1 => parts[at] = words[d.roll(words.len())].to_string(),
                        _ => parts.insert(at, words[d.roll(words.len())].to_string()),
                    }
                }
                parts.join(" ")
            };
            let ([_, two], plan) = in_two_chats(place, section, whole, edit)
                .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
            assert!(!two.contains("work\\one"), "seed {seed}: {two}");
            assert!(!two.contains("work-one"), "seed {seed}: {two}");
            assert!(!two.contains("2026-12-23"), "seed {seed}: {two}");
            assert_eq!(plan.fixed, [], "seed {seed}");
        }
    }
}
