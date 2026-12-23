use std::io::ErrorKind;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpListener;
use tokio::sync::oneshot;

use super::Engine;
use crate::event::Event;
use crate::types::{LogLevel, ProxyState, ProxyStatus};

const TRIES: u32 = 30;

pub(super) fn normalize_upstream(raw: &str) -> Result<String, String> {
    let s = raw.trim().trim_end_matches('/');
    let url = reqwest::Url::parse(s).map_err(|e| format!("invalid upstream URL \"{s}\": {e}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(format!(
            "upstream must be an http:// or https:// URL, got \"{s}\""
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err("upstream URL must not have a query or fragment".to_string());
    }
    Ok(s.to_string())
}

fn validate_listen(raw: &str) -> Result<SocketAddr, String> {
    let s = raw.trim();
    s.parse()
        .map_err(|_| format!("listen address must be IP:port, e.g. 127.0.0.1:8788 (got \"{s}\")"))
}

async fn bind(listen: &str, tries: u32) -> std::io::Result<TcpListener> {
    for _ in 1..tries {
        match TcpListener::bind(listen).await {
            Err(e) if e.kind() == ErrorKind::AddrInUse => {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            done => return done,
        }
    }
    TcpListener::bind(listen).await
}

fn bind_error_text(listen: &str, e: &std::io::Error) -> String {
    match e.kind() {
        ErrorKind::AddrInUse => format!(
            "{listen} is already in use. Another laminar, or another program, holds this port: change the port in Settings or set LAMINAR_LISTEN."
        ),
        ErrorKind::PermissionDenied => format!("permission denied to listen on {listen}"),
        ErrorKind::AddrNotAvailable => format!("{listen} is not an address of this machine"),
        _ => format!("cannot listen on {listen}: {e}"),
    }
}

impl Engine {
    pub(crate) fn upstream(&self) -> String {
        self.status.read().upstream.clone()
    }

    pub(crate) fn client(&self) -> &reqwest::Client {
        &self.client
    }

    pub async fn start(self: &Arc<Self>) -> ProxyStatus {
        let first = self.status();
        self.launch(first.listen, first.upstream, 1).await
    }

    pub async fn reconfigure(
        self: &Arc<Self>,
        listen: &str,
        upstream: &str,
    ) -> Result<ProxyStatus, String> {
        let addr = validate_listen(listen)?;
        let listen = addr.to_string();
        let upstream = normalize_upstream(upstream)?;
        let was = self.status();
        let same_port = validate_listen(&was.listen).is_ok_and(|a| a.port() == addr.port());
        if let Some(stop) = self.stop.lock().take() {
            let _ = stop.send(());
        }
        let tries = if same_port { TRIES } else { 1 };
        let now = self.launch(listen.clone(), upstream.clone(), tries).await;
        if let Some(error) = now.error {
            if was.state == ProxyState::Running {
                self.launch(was.listen, was.upstream, TRIES).await;
            }
            return Err(error);
        }
        if was.listen != listen || was.upstream != upstream {
            let mut cfg = self.config.write();
            if was.listen != listen {
                cfg.proxy.listen = listen;
            }
            if was.upstream != upstream {
                cfg.proxy.upstream = upstream;
            }
            self.persist(&cfg);
        }
        Ok(now)
    }

    async fn launch(self: &Arc<Self>, listen: String, upstream: String, tries: u32) -> ProxyStatus {
        let mut status = ProxyStatus {
            state: ProxyState::Starting,
            listen,
            upstream,
            error: None,
        };
        self.set_status(&status);
        match bind(&status.listen, tries).await {
            Ok(listener) => {
                if let Ok(bound) = listener.local_addr() {
                    status.listen = bound.to_string();
                }
                *self.stop.lock() = Some(self.serve(listener));
                status.state = ProxyState::Running;
                let (at, to) = (&status.listen, &status.upstream);
                if !at.starts_with("127.") && !at.starts_with("[::1]") {
                    self.log(
                        LogLevel::Warn,
                        format!(
                            "listening on {at}: other machines on the network can reach this proxy"
                        ),
                    );
                }
                self.log(LogLevel::Info, format!("listening on http://{at} → {to}"));
            }
            Err(e) => {
                let error = bind_error_text(&status.listen, &e);
                self.log(LogLevel::Error, error.clone());
                status.state = ProxyState::Failed;
                status.error = Some(error);
            }
        }
        self.set_status(&status);
        status
    }

    fn serve(self: &Arc<Self>, listener: TcpListener) -> oneshot::Sender<()> {
        let (stop, stopped) = oneshot::channel::<()>();
        let engine = self.clone();
        tokio::spawn(async move {
            let served = axum::serve(listener, crate::proxy::router(engine.clone()))
                .with_graceful_shutdown(async move {
                    let _ = stopped.await;
                })
                .await;
            if let Err(e) = served {
                engine.log(LogLevel::Error, format!("proxy server stopped: {e}"));
            }
        });
        stop
    }

    fn set_status(&self, s: &ProxyStatus) {
        *self.status.write() = s.clone();
        self.sink.emit(Event::Status { status: s.clone() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upstream_and_listen_validation() {
        assert_eq!(
            normalize_upstream(" https://api.anthropic.com/ ").unwrap(),
            "https://api.anthropic.com"
        );
        assert_eq!(
            normalize_upstream("http://gw.local:8080/anthropic").unwrap(),
            "http://gw.local:8080/anthropic"
        );
        assert!(normalize_upstream("ftp://x").is_err());
        assert!(normalize_upstream("api.anthropic.com").is_err());
        assert!(validate_listen("127.0.0.1:8788").is_ok());
        assert!(validate_listen("[::1]:8788").is_ok());
        assert!(validate_listen("localhost:8788").is_err());
    }
}
