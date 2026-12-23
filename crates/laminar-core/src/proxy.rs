use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use futures_util::Stream;

use crate::engine::{Engine, Outcome, Prepared, RequestMeta, StreamEnd};
use crate::redact;
use crate::types::{LogLevel, RequestKind, now_ms};

const MAX_REQUEST_BODY: usize = 128 * 1024 * 1024;
const MAX_CAPTURED_RESPONSE: usize = 64 * 1024 * 1024;

pub(crate) fn router(engine: Arc<Engine>) -> Router {
    Router::new().fallback(handle).with_state(engine)
}

const HOP_BY_HOP: [&str; 9] = [
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "proxy-connection",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

fn connection_tokens(h: &HeaderMap) -> Vec<String> {
    h.get_all(header::CONNECTION)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .collect()
}

fn skip_request_header(name: &HeaderName, conn: &[String]) -> bool {
    let n = name.as_str();
    HOP_BY_HOP.contains(&n)
        || matches!(n, "host" | "content-length" | "accept-encoding" | "expect")
        || conn.iter().any(|t| t == n)
}

fn skip_response_header(name: &HeaderName, conn: &[String]) -> bool {
    let n = name.as_str();
    HOP_BY_HOP.contains(&n) || n == "content-length" || conn.iter().any(|t| t == n)
}

fn header_str(h: &HeaderMap, name: &str) -> Option<String> {
    h.get(name)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn api_error(status: StatusCode, kind: &str, message: String) -> Response {
    let body = serde_json::json!({
        "type": "error",
        "error": { "type": kind, "message": message }
    })
    .to_string();
    let mut resp = (status, body).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    resp
}

fn error_chain(e: &dyn std::error::Error) -> String {
    let mut parts = vec![e.to_string()];
    let mut src = e.source();
    while let Some(s) = src {
        let t = s.to_string();
        if !parts.iter().any(|p| p.contains(&t)) {
            parts.push(t);
        }
        src = s.source();
    }
    parts.join(": ")
}

struct PendingGuard {
    engine: Arc<Engine>,
    id: u64,
    started: Instant,
    armed: bool,
}

impl Drop for PendingGuard {
    fn drop(&mut self) {
        if self.armed {
            self.engine.on_abandoned(self.id, self.started.elapsed());
        }
    }
}

async fn handle(State(engine): State<Arc<Engine>>, req: Request) -> Response {
    let started = Instant::now();
    let started_at = now_ms();
    let (parts, body) = req.into_parts();
    let path = parts
        .uri
        .path_and_query()
        .map(|p| p.as_str().to_string())
        .unwrap_or_else(|| "/".to_string());
    let kind = RequestKind::classify(parts.uri.path());

    let body = match axum::body::to_bytes(body, MAX_REQUEST_BODY).await {
        Ok(b) => b,
        Err(e) => {
            return api_error(
                StatusCode::BAD_REQUEST,
                "invalid_request_error",
                format!("laminar: cannot read the request body: {e}"),
            );
        }
    };

    let flags = engine.flags();
    let session_id = header_str(&parts.headers, "x-claude-code-session-id");
    let needs_work = flags.capture || (kind.carries_prompt() && (flags.rewrite || flags.ultracode));
    let prep = if needs_work {
        let (e, b, s) = (engine.clone(), body.clone(), session_id.clone());
        tokio::task::spawn_blocking(move || e.prepare(&b, kind, s.as_deref(), flags))
            .await
            .unwrap_or_else(|_| {
                engine.log(
                    LogLevel::Error,
                    "request preparation panicked; forwarding it unmodified",
                );
                Prepared::passthrough(body.clone())
            })
    } else {
        Prepared::passthrough(body.clone())
    };

    let mut guard = None;
    let rec_id = if flags.capture {
        let meta = RequestMeta {
            started_at,
            method: parts.method.to_string(),
            path: path.clone(),
            kind,
            session_id,
            agent_id: header_str(&parts.headers, "x-claude-code-agent-id"),
            client: header_str(&parts.headers, "user-agent"),
            headers: redact::redact_headers(&parts.headers),
        };
        let id = engine.begin(meta, body.clone(), &prep);
        guard = Some(PendingGuard {
            engine: engine.clone(),
            id,
            started,
            armed: true,
        });
        Some(id)
    } else {
        None
    };

    let url = format!("{}{}", engine.upstream(), path);
    let conn = connection_tokens(&parts.headers);
    let mut rb = engine.client().request(parts.method.clone(), &url);
    for (name, value) in parts.headers.iter() {
        if !skip_request_header(name, &conn) {
            rb = rb.header(name, value);
        }
    }
    let sent = rb.body(prep.forwarded.clone()).send().await;
    if let Some(g) = guard.as_mut() {
        g.armed = false;
    }

    match sent {
        Ok(resp) => {
            let status = resp.status();
            let headers = resp.headers().clone();
            let is_sse = headers
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|ct| {
                    ct.trim_start()
                        .to_ascii_lowercase()
                        .starts_with("text/event-stream")
                });
            let expected = if parts.method == Method::HEAD
                || matches!(
                    status,
                    StatusCode::NO_CONTENT | StatusCode::RESET_CONTENT | StatusCode::NOT_MODIFIED
                ) {
                Some(0)
            } else {
                resp.content_length().map(|n| n as usize)
            };
            let mut builder = Response::builder().status(status);
            let conn = connection_tokens(&headers);
            for (name, value) in headers.iter() {
                if !skip_response_header(name, &conn) {
                    builder = builder.header(name, value);
                }
            }
            let stream: BoxStream = Box::pin(resp.bytes_stream());
            let body = match rec_id {
                Some(id) => {
                    engine.on_head(
                        id,
                        status.as_u16(),
                        redact::redact_headers(&headers),
                        is_sse,
                        started.elapsed(),
                    );
                    Body::from_stream(Tee {
                        inner: stream,
                        cap: Some(Capture {
                            engine: engine.clone(),
                            id,
                            started,
                            is_sse,
                            expected,
                            buf: Vec::new(),
                            total: 0,
                            truncated: false,
                            ttft: None,
                        }),
                    })
                }
                None => Body::from_stream(stream),
            };
            builder.body(body).unwrap_or_else(|e| {
                api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "api_error",
                    format!("laminar: cannot build the response: {e}"),
                )
            })
        }
        Err(e) => {
            let msg = error_chain(&e);
            match rec_id {
                Some(id) => engine.on_failed(id, &msg, started.elapsed()),
                None => engine.log(
                    LogLevel::Error,
                    format!("{} {path}: upstream request failed: {msg}", parts.method),
                ),
            }
            let status = if e.is_timeout() {
                StatusCode::GATEWAY_TIMEOUT
            } else {
                StatusCode::BAD_GATEWAY
            };
            api_error(
                status,
                "api_error",
                format!("laminar: upstream request failed: {msg}"),
            )
        }
    }
}

type BoxStream = Pin<Box<dyn Stream<Item = reqwest::Result<Bytes>> + Send>>;

struct Tee {
    inner: BoxStream,
    cap: Option<Capture>,
}

struct Capture {
    engine: Arc<Engine>,
    id: u64,
    started: Instant,
    is_sse: bool,
    expected: Option<usize>,
    buf: Vec<u8>,
    total: usize,
    truncated: bool,
    ttft: Option<Duration>,
}

const FIRST_TOKEN_MARK: &[u8] = b"content_block_delta";

impl Capture {
    fn push(&mut self, chunk: &[u8]) {
        let prev = self.buf.len();
        self.total += chunk.len();
        let stored = !self.truncated && prev + chunk.len() <= MAX_CAPTURED_RESPONSE;
        if stored {
            self.buf.extend_from_slice(chunk);
        } else {
            self.truncated = true;
        }
        if self.ttft.is_none() && self.is_sse {
            let hay: &[u8] = if stored {
                &self.buf[prev.saturating_sub(FIRST_TOKEN_MARK.len())..]
            } else {
                chunk
            };
            if hay
                .windows(FIRST_TOKEN_MARK.len())
                .any(|w| w == FIRST_TOKEN_MARK)
            {
                self.ttft = Some(self.started.elapsed());
            }
        }
    }

    fn finish(self, outcome: Outcome) {
        let end = StreamEnd {
            elapsed: self.started.elapsed(),
            body: self.buf,
            total: self.total,
            truncated: self.truncated,
            ttft: self.ttft,
            outcome,
        };
        self.engine.on_end(self.id, end);
    }
}

impl Stream for Tee {
    type Item = reqwest::Result<Bytes>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = &mut *self;
        match this.inner.as_mut().poll_next(cx) {
            Poll::Ready(Some(Ok(chunk))) => {
                if let Some(c) = this.cap.as_mut() {
                    c.push(&chunk);
                }
                Poll::Ready(Some(Ok(chunk)))
            }
            Poll::Ready(Some(Err(e))) => {
                if let Some(c) = this.cap.take() {
                    c.finish(Outcome::Failed(error_chain(&e)));
                }
                Poll::Ready(Some(Err(e)))
            }
            Poll::Ready(None) => {
                if let Some(c) = this.cap.take() {
                    c.finish(Outcome::Complete);
                }
                Poll::Ready(None)
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

impl Drop for Tee {
    fn drop(&mut self) {
        if let Some(c) = self.cap.take() {
            let outcome = match c.expected {
                Some(n) if c.total >= n => Outcome::Complete,
                _ => Outcome::Cancelled,
            };
            c.finish(outcome);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hop_by_hop_and_connection_listed_headers_are_dropped() {
        let mut h = HeaderMap::new();
        h.insert(
            header::CONNECTION,
            HeaderValue::from_static("keep-alive, X-Secret-Hop"),
        );
        let conn = connection_tokens(&h);
        for n in [
            "connection",
            "keep-alive",
            "transfer-encoding",
            "host",
            "content-length",
            "x-secret-hop",
            "accept-encoding",
        ] {
            assert!(
                skip_request_header(&HeaderName::from_static(n), &conn),
                "{n}"
            );
        }
        for n in [
            "x-api-key",
            "anthropic-version",
            "anthropic-beta",
            "user-agent",
            "x-claude-code-session-id",
        ] {
            assert!(
                !skip_request_header(&HeaderName::from_static(n), &conn),
                "{n}"
            );
        }
        assert!(!skip_response_header(
            &HeaderName::from_static("content-type"),
            &[]
        ));
        assert!(skip_response_header(
            &HeaderName::from_static("content-length"),
            &[]
        ));
    }
}
