use std::ops::Range;
use std::time::Duration;

use similar::{Algorithm, DiffTag, TextDiff, TextDiffConfig};

use crate::config::{At, Edit};
use crate::redact;
use crate::text::{Splice, spliced};

const ANCHOR_CHARS: usize = 16;
const NEAR: usize = 16;

pub(super) struct Shown {
    pub text: String,
    masks: Vec<(Range<usize>, Range<usize>)>,
}

impl Shown {
    pub fn new(raw: &str) -> Self {
        let mut masked = redact::secrets_in(raw);
        masked.extend(raw.match_indices('\r').map(|(i, _)| {
            let pair = raw[i + 1..].starts_with('\n');
            (i..i + 1 + usize::from(pair), "\n")
        }));
        masked.sort_by_key(|(r, _)| r.start);
        let mut text = String::with_capacity(raw.len());
        let mut masks = Vec::new();
        let mut done = 0;
        for (r, with) in masked {
            if r.start < done {
                continue;
            }
            text.push_str(&raw[done..r.start]);
            let at = text.len();
            text.push_str(with);
            done = r.end;
            masks.push((at..text.len(), r));
        }
        text.push_str(&raw[done..]);
        Self { text, masks }
    }

    pub fn shown_at(&self, raw: usize) -> usize {
        convert(raw, self.masks.iter().map(|(s, r)| (r, s)))
    }

    fn raw_at(&self, shown: usize) -> usize {
        convert(shown, self.masks.iter().map(|(s, r)| (s, r)))
    }

    pub fn to_raw(&self, changes: Vec<Splice>) -> Vec<Splice> {
        let mut groups: Vec<Group> = changes.into_iter().map(Group::of).collect();
        for (m, _) in &self.masks {
            for g in &mut groups {
                let r = &mut g.range;
                if m.start < r.start && r.start < m.end {
                    r.start = m.start;
                }
                if m.start < r.end && r.end < m.end {
                    r.end = m.end;
                }
            }
        }
        let mut joined: Vec<Group> = Vec::with_capacity(groups.len());
        for g in groups {
            match joined.last_mut() {
                Some(prev) if g.range.start < prev.range.end => prev.absorb(g),
                _ => joined.push(g),
            }
        }
        joined
            .iter()
            .map(|g| Splice {
                at: self.raw_at(g.range.start)..self.raw_at(g.range.end),
                with: g.rewritten(&self.text),
            })
            .collect()
    }
}

fn convert<'m>(
    offset: usize,
    masks: impl Iterator<Item = (&'m Range<usize>, &'m Range<usize>)>,
) -> usize {
    let (mut from_end, mut to_end) = (0, 0);
    for (from, to) in masks {
        if from.start >= offset {
            break;
        }
        (from_end, to_end) = (from.end, to.end);
        if from.end > offset {
            return to_end;
        }
    }
    to_end + (offset - from_end)
}

struct Group {
    range: Range<usize>,
    changes: Vec<Splice>,
}

impl Group {
    fn of(change: Splice) -> Self {
        Self {
            range: change.at.clone(),
            changes: vec![change],
        }
    }

    fn absorb(&mut self, next: Group) {
        self.range.end = self.range.end.max(next.range.end);
        self.changes.extend(next.changes);
    }

    fn rewritten(&self, text: &str) -> String {
        let by = self.range.start;
        let local: Vec<Splice> = self
            .changes
            .iter()
            .map(|c| Splice {
                at: c.at.start - by..c.at.end - by,
                with: c.with.clone(),
            })
            .collect();
        spliced(&text[self.range.clone()], &local)
    }
}

fn stretches(diff: &TextDiff<'_, '_, '_, str>) -> Vec<(Range<usize>, Range<usize>)> {
    let (old, new) = (diff.old_slices(), diff.new_slices());
    let size = |tokens: &[&str]| tokens.iter().map(|t| t.len()).sum::<usize>();
    let mut out = Vec::new();
    let (mut tokens, mut bytes) = ((0, 0), (0, 0));
    let mut upto = |o: Range<usize>, n: Range<usize>| {
        let end = (
            bytes.0 + size(&old[tokens.0..o.start]),
            bytes.1 + size(&new[tokens.1..n.start]),
        );
        if end != bytes {
            out.push((bytes.0..end.0, bytes.1..end.1));
        }
        tokens = (o.end, n.end);
        bytes = (end.0 + size(&old[o]), end.1 + size(&new[n]));
    };
    for op in diff.ops().iter().filter(|op| op.tag() == DiffTag::Equal) {
        upto(op.old_range(), op.new_range());
    }
    upto(old.len()..old.len(), new.len()..new.len());
    out
}

pub(super) fn changed_lines(old: &str, new: &str) -> Vec<(Range<usize>, Range<usize>)> {
    stretches(&differ().diff_lines(old, new))
}

fn differ() -> TextDiffConfig {
    let mut config = TextDiff::configure();
    config
        .algorithm(Algorithm::Myers)
        .timeout(Duration::from_secs(1));
    config
}

pub(super) fn changes_between(old: &str, new: &str) -> Vec<Splice> {
    let mut out = Vec::new();
    for (at, n) in changed_lines(old, new) {
        if at.is_empty() || n.is_empty() {
            out.push(Splice {
                at,
                with: new[n].to_string(),
            });
            continue;
        }
        let by = at.start;
        out.extend(reworded(&old[at], &new[n]).into_iter().map(|s| Splice {
            at: s.at.start + by..s.at.end + by,
            with: s.with,
        }));
    }
    out
}

fn reworded(old: &str, new: &str) -> Vec<Splice> {
    let mut out: Vec<Splice> = Vec::new();
    let mut gone = 0;
    for (at, n) in stretches(&differ().diff_words(old, new)) {
        gone += at.len();
        match out.last_mut() {
            Some(prev) if at.start - prev.at.end < NEAR => {
                prev.with.push_str(&old[prev.at.end..at.start]);
                prev.with.push_str(&new[n]);
                prev.at.end = at.end;
            }
            _ => out.push(Splice {
                at,
                with: new[n].to_string(),
            }),
        }
    }
    if out.len() > 1 && gone * 2 > old.len() {
        return vec![Splice {
            at: 0..old.len(),
            with: new.to_string(),
        }];
    }
    out
}

fn word_before(text: &str, at: usize) -> (usize, bool) {
    let head = &text[..at];
    let word = head.trim_end();
    let start = word
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(i, c)| i + c.len_utf8());
    (start, head[word.len()..].contains('\n'))
}

fn word_after(text: &str, at: usize) -> (usize, bool) {
    let tail = &text[at..];
    let word = tail.trim_start();
    let skipped = tail.len() - word.len();
    let end = word.find(char::is_whitespace).unwrap_or(word.len());
    (at + skipped + end, tail[..skipped].contains('\n'))
}

pub(super) struct Context<'a> {
    pub text: &'a str,
    pub secrets: &'a [Range<usize>],
    pub rivals: &'a [String],
    pub edges: bool,
}

pub(super) fn anchored(context: &Context, changes: Vec<Splice>) -> Vec<Edit> {
    let Context {
        text,
        secrets,
        rivals,
        edges,
    } = *context;
    let mut start = Vec::new();
    let mut end = Vec::new();
    let mut groups: Vec<Group> = Vec::new();
    for c in changes {
        let edge = match (edges && c.at.is_empty(), c.at.start) {
            (true, 0) => (&mut start, At::Start),
            (true, at) if at == text.len() => (&mut end, At::End),
            _ => {
                groups.push(Group::of(c));
                continue;
            }
        };
        edge.0.push(Edit {
            at: edge.1,
            find: String::new(),
            replace: c.with,
        });
    }

    let clear = |r: &Range<usize>| {
        let find = &text[r.clone()];
        find.trim().chars().count() >= ANCHOR_CHARS
            && text.find(find) == Some(r.start)
            && text.rfind(find) == Some(r.start)
            && !rivals.iter().any(|t| t.contains(find))
    };
    let mut i = 0;
    while i < groups.len() {
        let r = groups[i].range.clone();
        if clear(&r) {
            i += 1;
            continue;
        }
        let lo = if i == 0 { 0 } else { groups[i - 1].range.end };
        let hi = groups.get(i + 1).map_or(text.len(), |g| g.range.start);
        if r.start == lo && r.end == hi {
            if i + 1 < groups.len() {
                let next = groups.remove(i + 1);
                groups[i].absorb(next);
            } else if i > 0 {
                let this = groups.remove(i);
                i -= 1;
                groups[i].absorb(this);
            } else {
                i += 1;
            }
            continue;
        }
        let own = groups[i].changes.first().map_or(r.start, |c| c.at.start)
            ..groups[i].changes.last().map_or(r.end, |c| c.at.end);
        let price = |to: &Range<usize>, other_line: bool, context: usize| {
            if to.is_empty() {
                return usize::MAX;
            }
            let quotes = secrets.iter().any(|s| s.start < to.end && to.start < s.end);
            context + 1_000 * usize::from(other_line) + 1_000_000 * usize::from(quotes)
        };
        let (left, up) = word_before(text, r.start);
        let left = left.max(lo)..r.start;
        let (right, down) = word_after(text, r.end);
        let right = r.end..right.min(hi);
        if price(&left, up, own.start - r.start) <= price(&right, down, r.end - own.end) {
            groups[i].range.start = left.start;
        } else {
            groups[i].range.end = right.end;
        }
    }

    start.extend(groups.iter().map(|g| Edit {
        at: At::Match,
        find: text[g.range.clone()].to_string(),
        replace: g.rewritten(text),
    }));
    start.append(&mut end);
    start
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::rewrite::rule::edit_changes;

    pub struct Dice(pub u64);
    impl Dice {
        pub fn roll(&mut self, n: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 33) as usize) % n
        }
    }

    #[test]
    fn any_edit_is_reproduced_exactly() {
        let words = [
            "the",
            "a",
            "rule",
            "Tool",
            "- item",
            "me@host.io",
            "\n",
            "\r\n",
            "\n\n",
            "  ",
            "é",
            "日本",
            "x",
        ];
        for seed in 0..400 {
            let mut d = Dice(seed);
            let mut raw = String::new();
            for _ in 0..d.roll(120) + 1 {
                raw.push_str(words[d.roll(words.len())]);
                raw.push(' ');
            }
            let shown = Shown::new(&raw);
            let mut new: Vec<char> = shown.text.chars().collect();
            for _ in 0..d.roll(6) + 1 {
                let at = d.roll(new.len() + 1);
                if d.roll(2) == 0 {
                    let end = (at + d.roll(12)).min(new.len());
                    new.drain(at..end);
                } else {
                    let add: Vec<char> = words[d.roll(5)].chars().collect();
                    new.splice(at..at, add);
                }
            }
            let new: String = new.into_iter().collect();
            let changes = shown.to_raw(changes_between(&shown.text, &new));
            let want = spliced(&raw, &changes);
            if !new.contains("redacted") {
                assert_eq!(Shown::new(&want).text, new, "seed {seed}");
            }
            let context = Context {
                text: &raw,
                secrets: &[],
                rivals: &[],
                edges: seed % 2 == 0,
            };
            let edits = anchored(&context, changes);
            let found = edit_changes(&raw, &edits);
            assert_eq!(found.missing, 0, "seed {seed}");
            assert_eq!(spliced(&raw, &found.splices), want, "seed {seed}");
        }
    }
}
