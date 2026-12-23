use std::ops::Range;

pub(crate) fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn clip(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", s[..i].trim_end()),
        None => s.to_string(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Splice {
    pub at: Range<usize>,
    pub with: String,
}

pub(crate) fn spliced(text: &str, splices: &[Splice]) -> String {
    let grown: usize = splices.iter().map(|s| s.with.len()).sum();
    let mut out = String::with_capacity(text.len() + grown);
    let mut done = 0;
    for s in splices {
        out.push_str(&text[done..s.at.start]);
        out.push_str(&s.with);
        done = s.at.end;
    }
    out.push_str(&text[done..]);
    out
}

pub(crate) fn moved(offset: usize, len: usize, splices: &[Splice]) -> usize {
    let mut at = offset;
    for s in splices {
        let before = s.at.end <= offset && (s.at.start < offset || offset == len);
        if before {
            at = at + s.with.len() - s.at.len();
        } else if s.at.start < offset {
            at = at + s.with.len() - (offset - s.at.start);
        }
    }
    at
}

pub(crate) fn difference(old: &str, new: &str) -> Splice {
    let start = old
        .char_indices()
        .zip(new.chars())
        .find(|((_, a), b)| a != b)
        .map_or(old.len().min(new.len()), |((i, _), _)| i);
    let tail: usize = old[start..]
        .chars()
        .rev()
        .zip(new[start..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    Splice {
        at: start..old.len() - tail,
        with: new[start..new.len() - tail].to_string(),
    }
}
