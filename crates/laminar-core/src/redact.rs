use std::ops::Range;
use std::sync::OnceLock;

use axum::http::HeaderMap;
use regex::Regex;
use serde_json::Value;

fn email_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}").unwrap())
}

fn secret_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(
            r"(?i)sk-ant-[A-Za-z0-9_\-]{8,}|sk-[A-Za-z0-9]{16,}|Bearer\s+[A-Za-z0-9._~+/\-]{16,}=*",
        )
        .unwrap()
    })
}

pub(crate) const SECRET: &str = "<secret redacted>";
pub(crate) const EMAIL: &str = "<email redacted>";
const USER_ID: &str = "<account/device/session ids redacted>";

pub fn secrets_in(s: &str) -> Vec<(Range<usize>, &'static str)> {
    let mut out: Vec<(Range<usize>, &'static str)> = email_re()
        .find_iter(s)
        .map(|m| (m.range(), EMAIL))
        .collect();
    let emails = out.len();
    for m in secret_re().find_iter(s) {
        let taken = out[..emails]
            .iter()
            .any(|(r, _)| r.start < m.end() && m.start() < r.end);
        if !taken {
            out.push((m.range(), SECRET));
        }
    }
    out.sort_by_key(|(r, _)| r.start);
    out
}

pub fn redact_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut done = 0;
    for (r, mask) in secrets_in(s) {
        out.push_str(&s[done..r.start]);
        out.push_str(mask);
        done = r.end;
    }
    out.push_str(&s[done..]);
    out
}

const SENSITIVE_HEADERS: [&str; 10] = [
    "authorization",
    "proxy-authorization",
    "x-api-key",
    "api-key",
    "x-auth-token",
    "anthropic-admin-api-key",
    "anthropic-organization-id",
    "anthropic-workspace-id",
    "cookie",
    "set-cookie",
];

pub fn redact_headers(headers: &HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(name, value)| {
            let v = match value.to_str() {
                Ok(v) if SENSITIVE_HEADERS.contains(&name.as_str()) => {
                    format!("<redacted, {} chars>", v.len())
                }
                Ok(v) => redact_text(v),
                Err(_) => "<binary>".to_string(),
            };
            (name.as_str().to_string(), v)
        })
        .collect()
}

pub(crate) enum Masked {
    Json(Value),
    Text(String),
}

impl Masked {
    pub fn of(body: &[u8]) -> Self {
        match serde_json::from_slice(body) {
            Ok(v) => Self::json(v),
            Err(_) => Self::Text(redact_text(&String::from_utf8_lossy(body))),
        }
    }

    pub fn json(mut v: Value) -> Self {
        redact_json(&mut v);
        Self::Json(v)
    }

    pub fn is_json(&self) -> bool {
        matches!(self, Self::Json(_))
    }

    pub fn pretty(self) -> String {
        match self {
            Self::Json(v) => serde_json::to_string_pretty(&v).unwrap_or_default(),
            Self::Text(s) => s,
        }
    }
}

fn redact_json(v: &mut Value) {
    match v {
        Value::Object(map) => {
            if let Some(uid) = map.get_mut("user_id")
                && uid.is_string()
            {
                *uid = Value::String(USER_ID.to_string());
            }
            for (_k, val) in map.iter_mut() {
                redact_json(val);
            }
        }
        Value::Array(arr) => arr.iter_mut().for_each(redact_json),
        Value::String(s) if email_re().is_match(s) || secret_re().is_match(s) => {
            *s = redact_text(s);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_api_keys_and_emails_in_text() {
        let s = "contact me@host.io key sk-ant-api03-ABCDEFGHIJKLMNOPQRSTUVWX done";
        let out = redact_text(s);
        assert!(out.contains(EMAIL));
        assert!(out.contains(SECRET));
        assert!(!out.contains("sk-ant-"));
        assert!(!out.contains("me@host.io"));
    }

    #[test]
    fn overlapping_matches_are_masked_once() {
        for (s, want) in [
            ("sk-abcdefghijklmnopq@host.io!", format!("{EMAIL}!")),
            (
                "Bearer abcdefghijklmnopq@host.io",
                format!("Bearer {EMAIL}"),
            ),
            (
                "a@b.io, sk-ant-api03-ABCDEFGH, c@d.io",
                format!("{EMAIL}, {SECRET}, {EMAIL}"),
            ),
            ("nothing here", "nothing here".to_string()),
        ] {
            assert_eq!(redact_text(s), want);
        }
    }

    #[test]
    fn redacts_secrets_nested_in_json() {
        let mut v: Value = serde_json::from_str(
            r#"{"messages":[{"content":"token sk-ant-api03-ABCDEFGHIJKLMNOP"}]}"#,
        )
        .unwrap();
        redact_json(&mut v);
        assert_eq!(v["messages"][0]["content"], format!("token {SECRET}"));
    }

    #[test]
    fn redacts_user_id_and_bearer_tokens() {
        let mut v: Value = serde_json::from_str(
            r#"{"metadata":{"user_id":"user_abc_account_123"},"x":"Bearer abcdefghijklmnopqrstuvwxyz0123"}"#,
        )
        .unwrap();
        redact_json(&mut v);
        assert_eq!(v["metadata"]["user_id"], USER_ID);
        assert_eq!(v["x"], SECRET);
    }

    #[test]
    fn sensitive_headers_are_masked_others_kept() {
        let mut h = HeaderMap::new();
        h.insert(
            "x-api-key",
            "sk-ant-api03-secretsecretsecret".parse().unwrap(),
        );
        h.insert("Authorization", "Bearer abc".parse().unwrap());
        h.insert("anthropic-organization-id", "7f3c-11".parse().unwrap());
        h.insert("anthropic-version", "2023-06-01".parse().unwrap());
        let out = redact_headers(&h);
        let get = |k: &str| {
            out.iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.clone())
                .unwrap()
        };
        assert!(get("x-api-key").starts_with("<redacted"));
        assert!(get("authorization").starts_with("<redacted"));
        assert_eq!(get("anthropic-organization-id"), "<redacted, 7 chars>");
        assert_eq!(get("anthropic-version"), "2023-06-01");
    }
}
