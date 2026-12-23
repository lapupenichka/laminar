use laminar_core::analyze::Structure;
use laminar_core::config::RuleError;
use laminar_core::diff::{DiffOptions, DiffResult, Kind, Row, diff_text};
use laminar_core::types::{Purpose, RecordState, RequestKind, Summary, Usage, now_ms};

pub(crate) fn table(rows: &[Vec<String>]) -> String {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let width = |c: usize| {
        let cells = rows.iter().filter_map(|r| r.get(c));
        cells.map(|s| s.chars().count()).max().unwrap_or(0)
    };
    let widths: Vec<usize> = (0..columns).map(width).collect();
    let mut out = String::new();
    for row in rows {
        let mut line = String::new();
        for (c, cell) in row.iter().enumerate() {
            line.push_str(cell);
            let pad = widths[c] - cell.chars().count() + 2;
            line.push_str(&" ".repeat(pad));
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

pub(crate) fn row<const N: usize>(cells: [&str; N]) -> Vec<String> {
    cells.iter().map(|c| c.to_string()).collect()
}

pub(crate) fn clip(s: &str, max: usize) -> String {
    let line = s.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(max) {
        Some((i, _)) => format!("{}...", line[..i].trim_end()),
        None => line,
    }
}

pub(crate) fn ago(ms: u64) -> String {
    let s = now_ms().saturating_sub(ms) / 1000;
    match s {
        0..5 => "just now".to_string(),
        5..60 => format!("{s} s ago"),
        60..3600 => format!("{} min ago", s / 60),
        3600..86_400 => format!("{} h ago", s / 3600),
        _ => format!("{} d ago", s / 86_400),
    }
}

pub(crate) fn took(ms: u64) -> String {
    match ms {
        0..1000 => format!("{ms} ms"),
        _ => format!("{:.2} s", ms as f64 / 1000.0),
    }
}

pub(crate) fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

pub(crate) fn sentence(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

pub(crate) fn onoff(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}

pub(crate) fn rule_error(e: &RuleError) -> String {
    let (preset, rule) = (e.preset_id, e.rule_index + 1);
    format!("rule {preset}.{rule} cannot be used: {}", e.message)
}

pub(crate) struct Tokens {
    pub input: u64,
    pub new: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub output: u64,
}

pub(crate) fn tokens(u: &Usage) -> Tokens {
    let (new, cache_read, cache_write) = (
        u.input_tokens.unwrap_or(0),
        u.cache_read_input_tokens.unwrap_or(0),
        u.cache_creation_input_tokens.unwrap_or(0),
    );
    Tokens {
        input: new + cache_read + cache_write,
        new,
        cache_read,
        cache_write,
        output: u.output_tokens.unwrap_or(0),
    }
}

fn cache_hit(t: &Tokens) -> Option<String> {
    (t.input > 0).then(|| {
        let percent = t.cache_read as f64 * 100.0 / t.input as f64;
        format!("{percent:.0}%")
    })
}

pub(crate) fn purpose(s: &Summary) -> String {
    match (s.kind, s.purpose) {
        (RequestKind::Messages, p) => p.unwrap_or(Purpose::Chat).label().to_string(),
        (RequestKind::CountTokens, _) => "token count".to_string(),
        (RequestKind::Other, _) => format!("{} {}", s.method, s.path),
    }
}

pub(crate) fn result(s: &Summary) -> String {
    match (s.state, s.status) {
        (RecordState::Pending, _) => "waiting".to_string(),
        (RecordState::Streaming, _) => "running".to_string(),
        (RecordState::Cancelled, _) => "cancelled".to_string(),
        (RecordState::Error, None | Some(200)) => "failed".to_string(),
        (_, Some(code)) => code.to_string(),
        (RecordState::Done, None) => "done".to_string(),
    }
}

pub(crate) fn requests(list: &[&Summary]) -> String {
    let mut rows = vec![row([
        "ID", "WHEN", "MODEL", "WHAT", "SESSION", "MSGS", "IN", "CACHED", "OUT", "TIME", "RESULT",
        "TEXT",
    ])];
    for s in list {
        let t = s.usage.as_ref().map(tokens);
        let count = |f: fn(&Tokens) -> u64| t.as_ref().map(|t| f(t).to_string());
        let dash = |v: Option<String>| v.unwrap_or_else(|| "-".to_string());
        let mark = if s.rewritten { " *" } else { "" };
        rows.push(vec![
            s.id.to_string(),
            ago(s.started_at),
            dash(s.model_name.clone()),
            purpose(s),
            dash(s.session_id.as_deref().map(short)),
            if s.kind == RequestKind::Other {
                "-".to_string()
            } else {
                s.n_messages.to_string()
            },
            dash(count(|t| t.input)),
            dash(t.as_ref().and_then(cache_hit)),
            dash(count(|t| t.output)),
            dash(s.duration_ms.map(took)),
            format!("{}{mark}", result(s)),
            clip(s.title.as_deref().unwrap_or(&s.preview), 60),
        ]);
    }
    table(&rows)
}

pub(crate) fn short(session: &str) -> String {
    session.chars().take(8).collect()
}

const LINE: usize = 400;
const SAME_LINE: usize = 160;
const AROUND: usize = 80;

fn cut(line: &str, max: usize) -> String {
    match line.char_indices().nth(max) {
        Some((i, _)) => format!(
            "{}... (+{} characters)",
            &line[..i],
            line[i..].chars().count()
        ),
        None => line.to_string(),
    }
}

fn focus(line: &str, other: &str) -> String {
    let [a, b] = [line, other].map(|s| s.chars().collect::<Vec<_>>());
    let start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let rest = a[start..].iter().rev().zip(b[start..].iter().rev());
    let end = a.len() - rest.take_while(|(x, y)| x == y).count();
    let (from, to) = (start.saturating_sub(AROUND), (end + AROUND).min(a.len()));
    let piece: String = a[from..to].iter().collect();
    format!(
        "{}{}{}",
        if from > 0 { "..." } else { "" },
        cut(&piece, LINE),
        if to < a.len() { "..." } else { "" }
    )
}

pub(crate) fn diff(d: &DiffResult, rows: Option<usize>, more: &str) -> String {
    if d.identical {
        return "No differences.\n".to_string();
    }
    let line_at = |i: usize| match d.rows.get(i) {
        Some(Row::Line { k, s, .. }) => Some((*k, s.as_str())),
        _ => None,
    };
    let twin = |i: usize, kind: Kind| {
        let run = |i: usize, k: Kind| {
            (0..i)
                .rev()
                .take_while(|j| line_at(*j).is_some_and(|l| l.0 == k))
                .count()
        };
        let other = match kind {
            Kind::Same => return None,
            Kind::Del => {
                let ahead = (i..).take_while(|j| line_at(*j).is_some_and(|l| l.0 == Kind::Del));
                i + ahead.count() + run(i, Kind::Del)
            }
            Kind::Ins => {
                let nth = run(i, Kind::Ins);
                let dels = run(i - nth, Kind::Del);
                (i - nth - dels) + nth.min(dels)
            }
        };
        let (k, s) = line_at(other)?;
        (k != kind && k != Kind::Same).then_some(s)
    };
    let mut out = String::new();
    let shown = rows.unwrap_or(usize::MAX);
    for (i, r) in d.rows.iter().enumerate().take(shown) {
        match r {
            Row::Skip { count } => {
                out.push_str(&format!(
                    "  ... {}\n",
                    plural(*count, "unchanged line", "unchanged lines")
                ));
            }
            Row::Line { k, s, .. } => {
                let sign = match k {
                    Kind::Same => ' ',
                    Kind::Del => '-',
                    Kind::Ins => '+',
                };
                let text = match (rows, k) {
                    (None, _) => s.clone(),
                    (_, Kind::Same) => cut(s, SAME_LINE),
                    _ if s.chars().count() <= LINE => s.clone(),
                    _ => match twin(i, *k) {
                        Some(other) => focus(s, other),
                        None => cut(s, LINE),
                    },
                };
                out.push_str(format!("{sign} {text}").trim_end());
                out.push('\n');
            }
        }
    }
    let left = d.rows.len().saturating_sub(shown);
    if left > 0 || d.truncated {
        out.push_str(&format!("  ... {left} more rows; {more}\n"));
    }
    out
}

pub(crate) fn text_diff(a: &str, b: &str) -> DiffResult {
    let line = |s: &str| match s.trim_end_matches('\n') {
        "" => String::new(),
        s => format!("{s}\n"),
    };
    let options = DiffOptions {
        context: Some(2),
        ..DiffOptions::default()
    };
    diff_text(&line(a), &line(b), &options)
}

pub(crate) fn cache_break(s: &Structure) -> String {
    let Some(b) = &s.cache_break else {
        let why = if s.messages.b < s.messages.a {
            "the second request is the beginning of the first"
        } else {
            "everything of the first request is repeated"
        };
        return format!("The prompt cache holds: {why}.");
    };
    let place = match (b.section.as_str(), b.index) {
        ("model", _) => "the model is another one".to_string(),
        (list, Some(i)) => {
            let what = match list {
                "tools" => "tool definition",
                "system" => "system block",
                _ => "message",
            };
            format!("at {what} {} ({list}.{i})", i + 1)
        }
        (other, _) => format!("the parameter {other} differs"),
    };
    format!("The prompt cache breaks: {place}. Everything from there on is paid as new input.")
}

pub(crate) fn structure(s: &Structure) -> String {
    let first = |d: Option<usize>, appended: i64| match (d, appended) {
        (Some(i), _) => format!("first difference at {}", i + 1),
        (None, 0) => "same".to_string(),
        (None, n) if n > 0 => format!("{n} added at the end"),
        (None, n) => format!("{} fewer", -n),
    };
    let grown = |a: usize, b: usize| b as i64 - a as i64;
    let mut tools = Vec::new();
    for (word, names) in [
        ("new", &s.tools.added),
        ("gone", &s.tools.removed),
        ("changed", &s.tools.changed),
    ] {
        if !names.is_empty() {
            tools.push(format!("{word}: {}", names.join(", ")));
        }
    }
    let tools = if tools.is_empty() {
        first(s.tools.first_diff, 0)
    } else {
        tools.join("; ")
    };
    let sizes = |a: usize, b: usize| format!("{a} -> {b}");
    let mut rows = Vec::new();
    if s.model[0] != s.model[1] {
        let name = |m: &Option<String>| m.clone().unwrap_or_else(|| "-".to_string());
        rows.push(vec![
            "  model".to_string(),
            format!("{} -> {}", name(&s.model[0]), name(&s.model[1])),
        ]);
    }
    rows.push(vec![
        "  tools".to_string(),
        sizes(s.tools.a, s.tools.b),
        clip(&tools, 300),
    ]);
    rows.push(vec![
        "  system blocks".to_string(),
        sizes(s.system.a, s.system.b),
        first(s.system.first_diff, 0),
    ]);
    rows.push(vec![
        "  messages".to_string(),
        sizes(s.messages.a, s.messages.b),
        first(s.messages.first_diff, grown(s.messages.a, s.messages.b)),
    ]);
    let mut out = table(&rows);
    for p in &s.params {
        let value = |v: &Option<String>| clip(v.as_deref().unwrap_or("(none)"), 120);
        out.push_str(&format!(
            "  {}: {} -> {}\n",
            p.key,
            value(&p.a),
            value(&p.b)
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_line_up_and_have_no_trailing_spaces() {
        let t = table(&[row(["ID", "ТЕКСТ", "X"]), row(["10", "б", ""])]);
        assert_eq!(t, "ID  ТЕКСТ  X\n10  б\n");
        assert_eq!(table(&[]), "");
    }

    #[test]
    fn long_text_is_cut_to_one_line() {
        assert_eq!(clip("a\n  b\tc", 10), "a b c");
        assert_eq!(clip("привет мир", 6), "привет...");
    }

    #[test]
    fn differences_show_what_changed_in_a_long_line() {
        let long = |word: &str| format!("{}{word}{}", "a ".repeat(500), " z".repeat(500));
        let (a, b) = (
            format!("x\n{}\ny", long("old")),
            format!("x\n{}\ny\nnew", long("much newer")),
        );
        let d = text_diff(&a, &b);
        let brief = diff(&d, Some(50), "");
        let lines: Vec<&str> = brief.lines().collect();
        assert_eq!(lines.len(), 5, "{brief}");
        assert_eq!(lines[0], "  x");
        let around =
            |sign, word| format!("{sign} ...{}{word}{}...", "a ".repeat(40), " z".repeat(40));
        assert_eq!(lines[1], around("-", "old"));
        assert_eq!(lines[2], around("+", "much newer"));
        assert_eq!(&lines[3..], ["  y", "+ new"], "the last line didn't change");
        assert!(diff(&d, None, "").contains(&long("much newer")));
        let short = diff(&d, Some(2), "ask for more");
        assert!(
            short.ends_with("  ... 3 more rows; ask for more\n"),
            "{short}"
        );
    }

    #[test]
    fn several_long_lines_are_paired_in_order() {
        let line = |c: char, word: &str| format!("{c}{}{word}", "-".repeat(500));
        let a = format!(
            "{}\n{}\n{}",
            line('1', "one"),
            line('2', "two"),
            line('3', "gone")
        );
        let b = format!("{}\n{}", line('1', "ONE"), line('2', "TWO"));
        let brief = diff(&text_diff(&a, &b), Some(50), "");
        let ends: Vec<&str> = brief
            .lines()
            .map(|l| l.trim_start_matches(['-', '+', ' ', '.']))
            .collect();
        assert_eq!(ends[..2], ["one", "two"], "{brief}");
        assert!(ends[2].ends_with("(+105 characters)"), "{brief}");
        assert_eq!(ends[3..], ["ONE", "TWO"], "{brief}");
    }
}
