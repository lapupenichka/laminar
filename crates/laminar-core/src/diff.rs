use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use similar::{Algorithm, ChangeTag, DiffOp, DiffTag, TextDiff};

use crate::redact::Masked;

const MAX_ROWS: usize = 400_000;
const MAX_LINE_CHARS: usize = 20_000;
const TIMEOUT: Duration = Duration::from_secs(3);

fn yes() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct DiffOptions {
    #[serde(default)]
    pub context: Option<usize>,
    #[serde(default = "yes")]
    pub expand_strings: bool,
}

impl Default for DiffOptions {
    fn default() -> Self {
        Self {
            context: Some(3),
            expand_strings: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[serde(rename = "=")]
    Same,
    #[serde(rename = "-")]
    Del,
    #[serde(rename = "+")]
    Ins,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Row {
    Skip {
        count: usize,
    },
    Line {
        k: Kind,
        o: Option<usize>,
        n: Option<usize>,
        s: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiffResult {
    pub identical: bool,
    pub added: usize,
    pub removed: usize,
    pub timed_out: bool,
    pub truncated: bool,
    pub rows: Vec<Row>,
}

fn clean_line(s: &str) -> String {
    let s = s.strip_suffix('\n').unwrap_or(s);
    let s = s.strip_suffix('\r').unwrap_or(s);
    match s.char_indices().nth(MAX_LINE_CHARS) {
        Some((i, _)) => format!("{}… (+{} chars)", &s[..i], s[i..].chars().count()),
        None => s.to_string(),
    }
}

pub fn diff_text(a: &str, b: &str, opts: &DiffOptions) -> DiffResult {
    let started = Instant::now();
    let diff = TextDiff::configure()
        .algorithm(Algorithm::Myers)
        .timeout(TIMEOUT)
        .diff_lines(a, b);
    let timed_out = started.elapsed() >= TIMEOUT;

    let (mut added, mut removed) = (0usize, 0usize);
    for op in diff.ops() {
        match op.tag() {
            DiffTag::Insert => added += op.new_range().len(),
            DiffTag::Delete => removed += op.old_range().len(),
            DiffTag::Replace => {
                added += op.new_range().len();
                removed += op.old_range().len();
            }
            DiffTag::Equal => {}
        }
    }
    let identical = added == 0 && removed == 0;
    let mut out = DiffResult {
        identical,
        added,
        removed,
        timed_out,
        truncated: false,
        rows: Vec::new(),
    };
    if identical {
        return out;
    }

    let groups: Vec<Vec<DiffOp>> = match opts.context {
        Some(n) => diff.grouped_ops(n),
        None => vec![diff.ops().to_vec()],
    };
    let total_old = diff.old_slices().len();
    let mut covered = 0usize;
    'groups: for group in &groups {
        if let Some(first) = group.first() {
            let start = first.old_range().start;
            if start > covered {
                out.rows.push(Row::Skip {
                    count: start - covered,
                });
            }
        }
        for op in group {
            for change in diff.iter_changes(op) {
                let k = match change.tag() {
                    ChangeTag::Equal => Kind::Same,
                    ChangeTag::Delete => Kind::Del,
                    ChangeTag::Insert => Kind::Ins,
                };
                out.rows.push(Row::Line {
                    k,
                    o: change.old_index().map(|i| i + 1),
                    n: change.new_index().map(|i| i + 1),
                    s: clean_line(change.value()),
                });
                if out.rows.len() >= MAX_ROWS {
                    out.truncated = true;
                    break 'groups;
                }
            }
        }
        if let Some(last) = group.last() {
            covered = last.old_range().end;
        }
    }
    if !out.truncated && covered < total_old {
        out.rows.push(Row::Skip {
            count: total_old - covered,
        });
    }
    out
}

pub(crate) fn diff_bodies(a: &Masked, b: &Masked, opts: &DiffOptions) -> DiffResult {
    let [a, b] = [a, b].map(|body| match body {
        Masked::Json(v) => render_for_diff(v, opts.expand_strings),
        Masked::Text(s) => s.clone(),
    });
    diff_text(&a, &b, opts)
}

fn render_for_diff(v: &Value, expand_strings: bool) -> String {
    let mut out = String::new();
    write_value(&mut out, v, 0, expand_strings);
    out.push('\n');
    out
}

fn indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("  ");
    }
}

fn write_value(out: &mut String, v: &Value, level: usize, expand: bool) {
    match v {
        Value::Array(a) if a.is_empty() => out.push_str("[]"),
        Value::Array(a) => {
            out.push_str("[\n");
            for (i, x) in a.iter().enumerate() {
                indent(out, level + 1);
                write_value(out, x, level + 1, expand);
                if i + 1 < a.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            indent(out, level);
            out.push(']');
        }
        Value::Object(m) if m.is_empty() => out.push_str("{}"),
        Value::Object(m) => {
            out.push_str("{\n");
            for (i, (k, x)) in m.iter().enumerate() {
                indent(out, level + 1);
                out.push_str(&Value::String(k.clone()).to_string());
                out.push_str(": ");
                write_value(out, x, level + 1, expand);
                if i + 1 < m.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            indent(out, level);
            out.push('}');
        }
        Value::String(s) if expand && s.contains('\n') => {
            out.push_str("\"\"\"");
            for line in s.split('\n') {
                out.push('\n');
                indent(out, level + 1);
                out.push_str(&line.replace('\r', "\\r"));
            }
            out.push('\n');
            indent(out, level);
            out.push_str("\"\"\"");
        }
        other => out.push_str(&other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lines(r: &DiffResult) -> Vec<(Kind, String)> {
        r.rows
            .iter()
            .filter_map(|row| match row {
                Row::Line { k, s, .. } => Some((*k, s.clone())),
                Row::Skip { .. } => None,
            })
            .collect()
    }

    #[test]
    fn identical_texts_have_no_rows() {
        let r = diff_text("a\nb\n", "a\nb\n", &DiffOptions::default());
        assert!(r.identical);
        assert!(r.rows.is_empty());
    }

    #[test]
    fn context_and_skips_around_a_change() {
        let a: String = (1..=20).map(|i| format!("line {i}\n")).collect();
        let b = a.replace("line 10\n", "line ten\n");
        let r = diff_text(
            &a,
            &b,
            &DiffOptions {
                context: Some(2),
                expand_strings: true,
            },
        );
        assert_eq!((r.added, r.removed), (1, 1));
        assert_eq!(r.rows.first(), Some(&Row::Skip { count: 7 }));
        assert_eq!(r.rows.last(), Some(&Row::Skip { count: 8 }));
        let l = lines(&r);
        assert_eq!(l.len(), 6);
        assert!(l.contains(&(Kind::Del, "line 10".into())));
        assert!(l.contains(&(Kind::Ins, "line ten".into())));
    }

    #[test]
    fn full_context_keeps_every_line_with_numbers() {
        let r = diff_text(
            "a\nb\nc\n",
            "a\nB\nc\n",
            &DiffOptions {
                context: None,
                expand_strings: true,
            },
        );
        assert_eq!(r.rows.len(), 4);
        assert_eq!(
            r.rows[0],
            Row::Line {
                k: Kind::Same,
                o: Some(1),
                n: Some(1),
                s: "a".into()
            }
        );
    }

    #[test]
    fn render_expands_multiline_strings() {
        let v = json!({"system": [{"type": "text", "text": "one\ntwo"}], "n": 1});
        let s = render_for_diff(&v, true);
        assert!(
            s.contains("\"text\": \"\"\"\n        one\n        two\n      \"\"\""),
            "{s}"
        );
        assert!(s.contains("\"n\": 1"));
        let flat = render_for_diff(&v, false);
        assert!(flat.contains(r#""text": "one\ntwo""#));
    }

    #[test]
    fn prompt_change_diffs_line_by_line() {
        let a = json!({"system": "intro\nrule one\nrule two\noutro"});
        let b = json!({"system": "intro\nrule one\nrule 2\noutro"});
        let r = diff_text(
            &render_for_diff(&a, true),
            &render_for_diff(&b, true),
            &DiffOptions::default(),
        );
        assert_eq!((r.added, r.removed), (1, 1));
        assert!(lines(&r).contains(&(Kind::Ins, "    rule 2".into())));
    }
}
