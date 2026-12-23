use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, Path as UrlPath, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::config::{Action, Config, RuleError};
use crate::diff::DiffOptions;
use crate::edit::{EditOutcome, EditRequest, PromptsView};
use crate::engine::Engine;
use crate::types::{Flags, FlagsChange, LogLevel, Part, ProxyStatus, StoreStats};

pub const CLI: &str = "laminar-cli";

const MAX_BODY: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Door {
    pub url: String,
    pub key: String,
    pub pid: u32,
    pub version: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StatusView {
    pub version: String,
    pub pid: u32,
    pub config_path: String,
    pub proxy: ProxyStatus,
    pub flags: Flags,
    pub stats: StoreStats,
    pub rule_errors: Vec<RuleError>,
    pub notices: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ConfigView {
    pub rev: u64,
    pub config: Config,
    pub rule_errors: Vec<RuleError>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ConfigChange {
    pub base: u64,
    pub config: Config,
    pub what: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EditCall {
    pub edit: EditRequest,
    pub dry_run: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EditAnswer {
    pub outcome: EditOutcome,
    pub prompts: PromptsView,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct CompareCall {
    pub a: (u64, Part),
    pub b: (u64, Part),
    pub options: DiffOptions,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct TestCall {
    pub id: u64,
    pub preset: Option<u64>,
    pub ultracode: bool,
    pub options: DiffOptions,
}

pub fn door_path(config: &Path) -> PathBuf {
    config.with_extension("control.json")
}

fn read_door(config: &Path) -> Option<Door> {
    serde_json::from_slice(&std::fs::read(door_path(config)).ok()?).ok()
}

fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(&tmp)?.write_all(text.as_bytes())?;
    std::fs::rename(&tmp, path)
}

pub async fn find(config: &Path) -> Option<Door> {
    let door = read_door(config)?;
    let answer = http().get(format!("{}/v1/status", door.url));
    let status: StatusView = answer
        .bearer_auth(&door.key)
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    (status.pid == door.pid).then_some(door)
}

pub fn http() -> reqwest::Client {
    reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(1))
        .build()
        .unwrap_or_default()
}

pub struct Control {
    config: PathBuf,
    key: String,
    _stop: tokio::sync::oneshot::Sender<()>,
}

impl Control {
    pub fn close(&self) {
        if read_door(&self.config).is_some_and(|d| d.key == self.key) {
            let _ = std::fs::remove_file(door_path(&self.config));
        }
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        self.close();
    }
}

fn new_key() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("no random numbers: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub async fn open(engine: Arc<Engine>) -> Result<Control, String> {
    let config = engine.config_path().to_path_buf();
    if let Some(other) = find(&config).await {
        return Err(format!(
            "another laminar (process {}) already runs with this config",
            other.pid
        ));
    }
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|e| format!("cannot open a port: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let door = Door {
        url: format!("http://{addr}"),
        key: new_key()?,
        pid: std::process::id(),
        version: engine.version().to_string(),
    };
    let text = serde_json::to_string_pretty(&door).map_err(|e| e.to_string())?;
    let path = door_path(&config);
    write_private(&path, &text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;

    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let app = router(engine, &door.key);
    tokio::spawn(async move {
        let _ = axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                let _ = stopped.await;
            })
            .await;
    });
    Ok(Control {
        config,
        key: door.key,
        _stop: stop,
    })
}

struct Fail(StatusCode, String);

impl Fail {
    fn bad(message: impl Into<String>) -> Self {
        Self(StatusCode::BAD_REQUEST, message.into())
    }
}

impl IntoResponse for Fail {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

type Eng = State<Arc<Engine>>;

async fn answer<T: Serialize + Send + 'static>(
    engine: Arc<Engine>,
    f: impl FnOnce(&Engine) -> Result<T, Fail> + Send + 'static,
) -> Response {
    match tokio::task::spawn_blocking(move || f(&engine)).await {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => e.into_response(),
        Err(e) => Fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("internal error: {e}"),
        )
        .into_response(),
    }
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

async fn only_with_key(State(key): State<Arc<str>>, req: Request, next: Next) -> Response {
    let given = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    if given.is_some_and(|g| same(g, &key)) {
        next.run(req).await
    } else {
        Fail(StatusCode::UNAUTHORIZED, "wrong key".to_string()).into_response()
    }
}

fn router(engine: Arc<Engine>, key: &str) -> Router {
    let key: Arc<str> = key.into();
    Router::new()
        .route("/v1/status", get(status))
        .route("/v1/flags", post(flags))
        .route("/v1/requests", get(requests))
        .route("/v1/requests/{id}", get(request))
        .route("/v1/requests/{id}/prompts", get(prompts))
        .route("/v1/edits", post(edit))
        .route("/v1/compare", post(compare))
        .route("/v1/test", post(test))
        .route("/v1/config", get(config).put(put_config))
        .route("/v1/log", get(log))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn_with_state(key, only_with_key))
        .with_state(engine)
}

async fn status(State(e): Eng) -> Response {
    answer(e, |e| {
        Ok(StatusView {
            version: e.version().to_string(),
            pid: std::process::id(),
            config_path: e.config_path().display().to_string(),
            proxy: e.status(),
            flags: e.flags(),
            stats: e.stats(),
            rule_errors: e.rule_errors(),
            notices: e.notices(),
        })
    })
    .await
}

async fn flags(State(e): Eng, Json(change): Json<FlagsChange>) -> Response {
    answer(e, move |e| Ok(e.set_flags(change))).await
}

async fn requests(State(e): Eng) -> Response {
    answer(e, |e| Ok(e.summaries())).await
}

async fn request(State(e): Eng, UrlPath(id): UrlPath<u64>) -> Response {
    answer(e, move |e| {
        e.detail(id).ok_or_else(|| {
            Fail(
                StatusCode::NOT_FOUND,
                format!("request {id} is not in the history"),
            )
        })
    })
    .await
}

async fn prompts(State(e): Eng, UrlPath(id): UrlPath<u64>) -> Response {
    answer(e, move |e| e.prompts(id).map_err(Fail::bad)).await
}

async fn edit(State(e): Eng, Json(call): Json<EditCall>) -> Response {
    answer(e, move |e| {
        let (outcome, prompts) = e
            .edit_prompt_for(&call.edit, CLI, call.dry_run)
            .map_err(Fail::bad)?;
        if !call.dry_run {
            e.log(LogLevel::Info, format!("{CLI}: {}", told(&outcome)));
        }
        Ok(EditAnswer { outcome, prompts })
    })
    .await
}

fn told(out: &EditOutcome) -> String {
    match &out.added {
        Some(r) if r.action == Action::Remove => format!("left out \"{}\"", r.name),
        Some(r) => format!("changed \"{}\"", r.name),
        None if out.dropped.is_empty() => "changed nothing".to_string(),
        None => {
            let names: Vec<String> = out
                .dropped
                .iter()
                .map(|r| format!("\"{}\"", r.name))
                .collect();
            format!("restored {}", names.join(", "))
        }
    }
}

async fn compare(State(e): Eng, Json(c): Json<CompareCall>) -> Response {
    answer(e, move |e| {
        e.compare(c.a, c.b, c.options).map_err(Fail::bad)
    })
    .await
}

async fn test(State(e): Eng, Json(c): Json<TestCall>) -> Response {
    answer(e, move |e| {
        e.dry_run(c.id, c.preset, c.ultracode, c.options)
            .map_err(Fail::bad)
    })
    .await
}

fn with_flags(e: &Engine, mut config: Config) -> Config {
    let flags = e.flags();
    config.rewrite = flags.rewrite;
    config.ultracode = flags.ultracode;
    config
}

async fn config(State(e): Eng) -> Response {
    answer(e, |e| {
        let (config, rev) = e.config_and_rev();
        Ok(ConfigView {
            rev,
            config: with_flags(e, config),
            rule_errors: e.rule_errors(),
        })
    })
    .await
}

async fn put_config(State(e): Eng, Json(c): Json<ConfigChange>) -> Response {
    answer(e, move |e| {
        let mut out = e.save_config(c.base, c.config, Some(CLI));
        if out.saved {
            e.log(LogLevel::Info, format!("{CLI}: {}", c.what));
        }
        out.config = with_flags(e, out.config);
        Ok(out)
    })
    .await
}

async fn log(State(e): Eng) -> Response {
    answer(e, |e| Ok(e.logs())).await
}
