use std::borrow::Cow;
use std::ops::Range;

use regex::Regex;

use crate::config::{Action, At, Edit, RewriteRule, Scope, Target, Unit};
use crate::details::{self, Details};
use crate::prompts::{self, Place};
use crate::text::{Splice, spliced};

#[derive(Clone)]
pub(super) enum Matcher {
    Literal(String),
    Regex(Regex),
}

#[derive(Clone)]
pub(super) enum Op {
    Replace { find: Matcher, with: String },
    Edit(Vec<Edit>),
    Set(String),
    Remove,
}

#[derive(Default)]
pub(crate) struct Changes {
    pub splices: Vec<Splice>,
    pub missing: usize,
}

impl Op {
    pub(super) fn changes(&self, text: &str) -> Changes {
        let mut out = Changes::default();
        match self {
            Op::Replace { find, with } => {
                match find {
                    Matcher::Literal(f) => {
                        out.splices
                            .extend(text.match_indices(f.as_str()).map(|(i, m)| Splice {
                                at: i..i + m.len(),
                                with: with.clone(),
                            }));
                    }
                    Matcher::Regex(re) => out.splices.extend(re.captures_iter(text).map(|c| {
                        let mut new = String::new();
                        c.expand(with, &mut new);
                        Splice {
                            at: c.get(0).expect("the whole match").range(),
                            with: new,
                        }
                    })),
                }
                out.splices.retain(|s| text[s.at.clone()] != s.with);
            }
            Op::Edit(edits) => out = edit_changes(text, edits),
            Op::Set(new) => {
                if text != new {
                    out.splices.push(Splice {
                        at: 0..text.len(),
                        with: new.clone(),
                    });
                }
            }
            Op::Remove => out.splices.push(Splice {
                at: 0..text.len(),
                with: String::new(),
            }),
        }
        out
    }
}

pub(crate) fn edit_changes(text: &str, edits: &[Edit]) -> Changes {
    let mut out = Changes::default();
    let mut first = Vec::new();
    let mut last = Vec::new();
    let mut from = 0;
    for e in edits {
        let edge = match e.at {
            At::Match => {
                if e.find.is_empty() {
                    continue;
                }
                let free = |at: &Range<usize>| {
                    out.splices
                        .iter()
                        .all(|s| at.end <= s.at.start || s.at.end <= at.start)
                };
                let ahead = text[from..].find(&e.find).map(|i| from + i);
                let found = ahead
                    .into_iter()
                    .chain(text.match_indices(&e.find).map(|(i, _)| i))
                    .map(|i| i..i + e.find.len())
                    .find(free);
                match found {
                    Some(at) => {
                        from = at.end;
                        out.splices.push(Splice {
                            at,
                            with: e.replace.clone(),
                        });
                    }
                    None => out.missing += 1,
                }
                continue;
            }
            At::Start => (&mut first, 0),
            At::End => (&mut last, text.len()),
        };
        if !e.replace.is_empty() {
            edge.0.push(Splice {
                at: edge.1..edge.1,
                with: e.replace.clone(),
            });
        }
    }
    out.splices.sort_by_key(|s| s.at.start);
    first.append(&mut out.splices);
    first.append(&mut last);
    first.retain(|s| text[s.at.clone()] != s.with);
    out.splices = first;
    out
}

#[derive(Clone)]
pub struct CompiledRule {
    pub index: usize,
    pub name: String,
    pub scope: Scope,
    pub(super) target: Option<Target>,
    pub(super) op: Op,
    pub(super) open: bool,
    pub(super) lost: usize,
}

impl CompiledRule {
    pub(crate) fn compile(r: &RewriteRule, index: usize) -> Result<Option<Self>, String> {
        let target = r.target.clone().filter(|t| !t.starts.trim().is_empty());
        let op = match r.action {
            Action::Replace => {
                if r.find.is_empty() || r.target.is_some() != target.is_some() {
                    return Ok(None);
                }
                Op::Replace {
                    find: if r.is_regex {
                        Matcher::Regex(Regex::new(&r.find).map_err(|e| regex_error_text(&e))?)
                    } else {
                        Matcher::Literal(r.find.clone())
                    },
                    with: r.replace.clone(),
                }
            }
            _ if target.is_none() => return Ok(None),
            Action::Edit => Op::Edit(r.edits.clone()),
            Action::Set => Op::Set(r.replace.clone()),
            Action::Remove => Op::Remove,
        };
        let open = match &op {
            Op::Replace { find, with } => {
                (target.is_some() || r.scope != Scope::Raw)
                    && (details::has_marks(with)
                        || matches!(find, Matcher::Literal(f) if details::has_marks(f)))
            }
            Op::Edit(edits) => edits
                .iter()
                .any(|e| details::has_marks(&e.find) || details::has_marks(&e.replace)),
            Op::Set(text) => details::has_marks(text),
            Op::Remove => false,
        };
        Ok(Some(Self {
            index,
            name: display_name(&r.name, index),
            scope: r.scope,
            target,
            op,
            open,
            lost: 0,
        }))
    }

    pub(super) fn filled(&self, details: &Details) -> Result<Cow<'_, Self>, &'static str> {
        if !self.open {
            return Ok(Cow::Borrowed(self));
        }
        let mut lost = 0;
        let op = match &self.op {
            Op::Replace {
                find: Matcher::Literal(f),
                with,
            } => Op::Replace {
                find: Matcher::Literal(details.fill(f)?),
                with: details.fill(with)?,
            },
            Op::Replace { find, with } => Op::Replace {
                find: find.clone(),
                with: details.in_replacement().fill(with)?,
            },
            Op::Edit(edits) => Op::Edit(
                edits
                    .iter()
                    .filter_map(|e| {
                        let filled = details.fill(&e.find).and_then(|find| {
                            Ok(Edit {
                                at: e.at,
                                find,
                                replace: details.fill(&e.replace)?,
                            })
                        });
                        lost += usize::from(filled.is_err());
                        filled.ok()
                    })
                    .collect(),
            ),
            Op::Set(text) => Op::Set(details.fill(text)?),
            Op::Remove => Op::Remove,
        };
        Ok(Cow::Owned(Self {
            op,
            lost,
            ..self.clone()
        }))
    }

    pub(super) fn scope_is_text(&self) -> bool {
        self.target.is_some() || self.scope != Scope::Raw
    }

    pub(super) fn owns_target(&self) -> bool {
        self.target.is_some() && !matches!(self.op, Op::Replace { .. })
    }

    pub(super) fn apply(&self, s: &str) -> Option<String> {
        let c = self.op.changes(s);
        (!c.splices.is_empty()).then(|| spliced(s, &c.splices))
    }

    pub(super) fn aim<'t>(&self, texts: impl Iterator<Item = (Place, &'t str)>) -> Option<Aim> {
        let target = self.target.as_ref()?;
        let mut best: Option<Aim> = None;
        for (place, text) in texts {
            for unit in units(target, place, text) {
                if matches!(self.op, Op::Replace { .. } | Op::Remove) {
                    return Some(Aim::default());
                }
                let own = &text[unit.own];
                let missing = self.op.changes(own).missing;
                if best.as_ref().is_none_or(|b| missing < b.missing) {
                    best = Some(Aim {
                        only: Some(own.to_string()),
                        missing,
                    });
                }
            }
        }
        best
    }

    pub(super) fn hits(
        &self,
        place: Place,
        text: &str,
        aim: &Aim,
    ) -> Vec<(UnitRange, Vec<Splice>)> {
        let mut out: Vec<(UnitRange, Vec<Splice>)> = Vec::new();
        let Some(target) = &self.target else {
            return out;
        };
        for unit in units(target, place, text) {
            let own = &text[unit.own.clone()];
            if aim.only.as_ref().is_some_and(|t| t != own) {
                continue;
            }
            let mut splices = self.op.changes(own).splices;
            if splices.is_empty() {
                continue;
            }
            if spliced(own, &splices).trim().is_empty() {
                let mut gone = unit.whole.clone();
                if gone.end == text.len() {
                    let done = out.last().map_or(0, |(u, _)| u.whole.end);
                    gone.start = text[..gone.start].trim_end().len().max(done);
                }
                splices = vec![Splice {
                    at: gone,
                    with: String::new(),
                }];
            } else {
                for s in &mut splices {
                    s.at.start += unit.own.start;
                    s.at.end += unit.own.start;
                }
            }
            out.push((unit, splices));
        }
        out
    }
}

#[derive(Default)]
pub(super) struct Aim {
    only: Option<String>,
    pub(super) missing: usize,
}

pub(crate) struct UnitRange {
    pub whole: Range<usize>,
    pub own: Range<usize>,
}

pub(crate) fn units(target: &Target, place: Place, text: &str) -> Vec<UnitRange> {
    let mut out: Vec<UnitRange> = Vec::new();
    if target.source.is_some_and(|s| s != place.source()) {
        return out;
    }
    match target.unit {
        Unit::Prompt => {
            if prompts::starts_like(text, &target.starts) {
                out.push(UnitRange {
                    whole: 0..text.len(),
                    own: 0..text.len(),
                });
            }
        }
        Unit::Section => {
            for s in prompts::sections(text) {
                let r = s.range;
                let nested = out.last().is_some_and(|u| r.start < u.whole.end);
                if !nested && prompts::starts_like(&text[r.clone()], &target.starts) {
                    let own = r.start..r.start + text[r.clone()].trim_end().len();
                    out.push(UnitRange { whole: r, own });
                }
            }
        }
    }
    out
}

pub(super) fn joined(hits: Vec<(UnitRange, Vec<Splice>)>) -> Vec<Splice> {
    hits.into_iter().flat_map(|(_, splices)| splices).collect()
}

pub(super) fn display_name(name: &str, index: usize) -> String {
    let n = name.trim();
    if n.is_empty() {
        format!("rule {}", index + 1)
    } else {
        n.to_string()
    }
}

fn regex_error_text(e: &regex::Error) -> String {
    let s = e.to_string();
    s.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.trim().trim_start_matches("error: ").to_string())
        .unwrap_or(s)
}
