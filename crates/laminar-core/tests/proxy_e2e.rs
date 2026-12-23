use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use laminar_core::config::{Config, Preset, ProxySettings, RewriteRule, Scope};
use laminar_core::diff::DiffOptions;
use laminar_core::edit::{Change, EditRequest, State as PromptState};
use laminar_core::engine::SaveOutcome;
use laminar_core::prompts::{Place, PromptKind};
use laminar_core::types::{FlagsChange, Part, ProxyState, Purpose, RecordState, Summary};
use laminar_core::{Engine, EngineOptions, Event, EventSink};
use serde_json::{Value, json};

const SSE: &str = concat!(
    "event: message_start\n",
    "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_e2e\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"claude-test\",\"content\":[],\"usage\":{\"input_tokens\":10,\"cache_read_input_tokens\":900,\"output_tokens\":1}}}\n\n",
    "event: content_block_start\n",
    "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
    "event: content_block_delta\n",
    "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hi from \"}}\n\n",
    "event: content_block_delta\n",
    "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"upstream\"}}\n\n",
    "event: content_block_stop\n",
    "data: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
    "event: message_delta\n",
    "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":7}}\n\n",
    "event: message_stop\n",
    "data: {\"type\":\"message_stop\"}\n\n",
);

#[derive(Default)]
struct Seen {
    bodies: Vec<Value>,
    headers: Vec<HeaderMap>,
}

#[derive(Clone)]
struct Mock {
    seen: Arc<Mutex<Seen>>,
}

async fn messages(State(m): State<Mock>, headers: HeaderMap, body: Bytes) -> Response {
    let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    {
        let mut s = m.seen.lock().unwrap();
        s.bodies.push(v.clone());
        s.headers.push(headers);
    }
    if v["model"] == "slow" {
        let stream = async_stream(vec![SSE[..200].to_string()], Duration::from_secs(30));
        return (
            [(header::CONTENT_TYPE, "text/event-stream")],
            Body::from_stream(stream),
        )
            .into_response();
    }
    if v["model"] == "bad" {
        return (
            StatusCode::BAD_REQUEST,
            [(header::CONTENT_TYPE, "application/json")],
            r#"{"type":"error","error":{"type":"invalid_request_error","message":"bad model"}}"#,
        )
            .into_response();
    }
    if v["model"] == "namer" {
        return (
            [(header::CONTENT_TYPE, "application/json")],
            json!({"type": "message", "role": "assistant",
                   "content": [{"type": "text", "text": "{\"title\":\"Fix the login\"}"}]})
            .to_string(),
        )
            .into_response();
    }
    if v["stream"] == true {
        let cut = SSE.find("content_block_delta").unwrap() + 7;
        let chunks = vec![
            SSE[..cut].to_string(),
            SSE[cut..cut + 100].to_string(),
            SSE[cut + 100..].to_string(),
        ];
        return (
            [(header::CONTENT_TYPE, "text/event-stream")],
            Body::from_stream(async_stream(chunks, Duration::ZERO)),
        )
            .into_response();
    }
    (
        [(header::CONTENT_TYPE, "application/json")],
        json!({"id": "msg_json", "type": "message", "role": "assistant", "model": "claude-test",
               "content": [{"type": "text", "text": "plain"}], "stop_reason": "end_turn",
               "usage": {"input_tokens": 5, "output_tokens": 2}})
        .to_string(),
    )
        .into_response()
}

fn async_stream(
    chunks: Vec<String>,
    tail: Duration,
) -> impl futures_util::Stream<Item = Result<Bytes, std::io::Error>> {
    futures_util::stream::unfold(
        (chunks.into_iter(), false),
        move |(mut it, done)| async move {
            if done {
                return None;
            }
            match it.next() {
                Some(c) => {
                    tokio::time::sleep(Duration::from_millis(15)).await;
                    Some((Ok(Bytes::from(c)), (it, false)))
                }
                None => {
                    tokio::time::sleep(tail).await;
                    None
                }
            }
        },
    )
}

#[derive(Default)]
struct Collect(Mutex<Vec<Event>>);

impl EventSink for Collect {
    fn emit(&self, e: Event) {
        self.0.lock().unwrap().push(e);
    }
}

struct Rig {
    engine: Arc<Engine>,
    proxy: String,
    seen: Arc<Mutex<Seen>>,
    sink: Arc<Collect>,
    client: reqwest::Client,
    _dir: TempDir,
}

struct TempDir(std::path::PathBuf);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    std::env::temp_dir().join(format!("laminar-e2e-{tag}-{}-{n}", std::process::id()))
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn rig() -> Rig {
    let seen = Arc::new(Mutex::new(Seen::default()));
    let app = Router::new()
        .route("/v1/messages", post(messages))
        .route("/api/hello", get(|| async { "hello" }))
        .with_state(Mock { seen: seen.clone() });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let dir = temp_dir("rig");
    let mut opts = EngineOptions::with_config("test", dir.join("laminar_config.json"));
    opts.listen = Some("127.0.0.1:0".into());
    opts.upstream = Some(upstream);
    let sink = Arc::new(Collect::default());
    let engine = Engine::new(opts, sink.clone()).unwrap();
    let status = engine.start().await;
    assert_eq!(status.state, ProxyState::Running, "{:?}", status.error);
    Rig {
        proxy: format!("http://{}", status.listen),
        engine,
        seen,
        sink,
        client: reqwest::Client::new(),
        _dir: TempDir(dir),
    }
}

impl Rig {
    async fn post(&self, body: Value) -> reqwest::Response {
        self.client
            .post(format!("{}/v1/messages?beta=true", self.proxy))
            .header("x-api-key", "sk-ant-api03-TESTKEYTESTKEYTESTKEY")
            .header("anthropic-version", "2023-06-01")
            .header("x-claude-code-session-id", "sess-1234567890")
            .json(&body)
            .send()
            .await
            .unwrap()
    }

    async fn settled(&self, id: u64) -> Summary {
        for _ in 0..400 {
            if let Some(s) = self
                .engine
                .snapshot()
                .records
                .into_iter()
                .find(|r| r.id == id)
                && !matches!(s.state, RecordState::Pending | RecordState::Streaming)
            {
                return s;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("record #{id} never settled");
    }
}

const REWRITE: FlagsChange = FlagsChange {
    capture: None,
    rewrite: Some(true),
    ultracode: None,
};

fn save(engine: &Engine, config: Config) -> SaveOutcome {
    let out = engine.save_config(engine.config_and_rev().1, config, None);
    assert!(out.saved);
    out
}

fn chat(stream: bool) -> Value {
    json!({
        "model": "claude-test",
        "stream": stream,
        "max_tokens": 100,
        "system": [{"type": "text", "text": "You are a test.\n - Primary working directory: /home/dev/app\n\nToday's date is 2026-12-22."}],
        "messages": [{"role": "user", "content": "hello there"}]
    })
}

#[tokio::test]
async fn streams_pass_through_byte_for_byte_and_are_captured() {
    let rig = rig().await;
    let resp = rig.post(chat(true)).await;
    assert_eq!(resp.status(), 200);
    assert!(
        resp.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/event-stream")
    );
    assert_eq!(
        resp.text().await.unwrap(),
        SSE,
        "the client must get the stream unchanged"
    );

    let s = rig.settled(1).await;
    assert_eq!(s.state, RecordState::Done);
    assert_eq!(s.status, Some(200));
    assert_eq!(s.model.as_deref(), Some("claude-test"));
    assert!(s.stream);
    assert_eq!(s.session_id.as_deref(), Some("sess-1234567890"));
    assert_eq!(s.cwd.as_deref(), Some("/home/dev/app"));
    assert_eq!(s.preview, "hello there");
    assert_eq!(s.response_preview, "Hi from upstream");
    assert_eq!(s.stop_reason.as_deref(), Some("end_turn"));
    let u = s.usage.clone().unwrap();
    assert_eq!(
        (u.input_tokens, u.cache_read_input_tokens, u.output_tokens),
        (Some(10), Some(900), Some(7))
    );
    assert!(
        s.ttft_ms.is_some(),
        "first delta should be timed even when split across chunks"
    );
    assert!(!s.rewritten);
    assert_eq!(s.resp_bytes, SSE.len());

    {
        let seen = rig.seen.lock().unwrap();
        let h = &seen.headers[0];
        assert_eq!(h["x-api-key"], "sk-ant-api03-TESTKEYTESTKEYTESTKEY");
        assert_eq!(h["anthropic-version"], "2023-06-01");
    }

    let d = rig.engine.detail(1).unwrap();
    assert!(d.request_is_json);
    assert!(d.forwarded.is_none());
    let key = d
        .request_headers
        .iter()
        .find(|(k, _)| k == "x-api-key")
        .unwrap();
    assert!(key.1.starts_with("<redacted"), "keys never reach the UI");
    let msg: Value = serde_json::from_str(d.response.as_deref().unwrap()).unwrap();
    assert_eq!(msg["content"][0]["text"], "Hi from upstream");
    assert_eq!(d.response_events, 7);
    assert!(d.response_raw.unwrap().contains("message_stop"));

    let states: Vec<RecordState> = rig
        .sink
        .0
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            Event::RecordUpsert { record, .. } if record.id == 1 => Some(record.state),
            _ => None,
        })
        .collect();
    assert_eq!(
        states,
        vec![
            RecordState::Pending,
            RecordState::Streaming,
            RecordState::Done
        ]
    );
}

#[tokio::test]
async fn json_responses_and_api_errors_are_captured() {
    let rig = rig().await;
    let resp = rig.post(chat(false)).await;
    assert_eq!(
        resp.json::<Value>().await.unwrap()["content"][0]["text"],
        "plain"
    );
    let s = rig.settled(1).await;
    assert_eq!(s.usage.unwrap().output_tokens, Some(2));
    assert_eq!(s.response_preview, "plain");

    let mut bad = chat(false);
    bad["model"] = json!("bad");
    let resp = rig.post(bad).await;
    assert_eq!(resp.status(), 400);
    let s = rig.settled(2).await;
    assert_eq!(s.state, RecordState::Done);
    assert_eq!(s.status, Some(400));
    assert_eq!(s.error.as_deref(), Some("invalid_request_error: bad model"));
}

#[tokio::test]
async fn rewrite_rules_and_ultracode_change_what_upstream_receives() {
    let rig = rig().await;
    let mut cfg = Config::default();
    let id = cfg.alloc_id();
    cfg.presets.push(Preset {
        id,
        name: "mask".into(),
        rules: vec![RewriteRule {
            name: "cwd".into(),
            scope: Scope::System,
            find: "/home/dev/app".into(),
            replace: "<project>".into(),
            ..RewriteRule::default()
        }],
    });
    cfg.default_preset = Some(id);
    let saved = save(&rig.engine, cfg);
    assert!(saved.error.is_none() && saved.rule_errors.is_empty());
    rig.engine.set_flags(FlagsChange {
        rewrite: Some(true),
        ultracode: Some(true),
        capture: None,
    });

    let resp = rig.post(chat(true)).await;
    assert_eq!(resp.text().await.unwrap(), SSE);
    let s = rig.settled(1).await;
    assert!(s.rewritten);
    assert_eq!(s.preset.as_deref(), Some("mask"));
    assert_eq!(s.applied_rules, vec!["cwd", "ultracode"]);
    assert!(s.ultracode);
    assert!(s.fwd_bytes > s.req_bytes);

    let sent = rig.seen.lock().unwrap().bodies[0].clone();
    let sys = sent["system"][0]["text"].as_str().unwrap();
    assert!(sys.contains("<project>") && !sys.contains("/home/dev/app"));
    assert!(sys.contains("Ultracode is on:"));
    assert!(sys.ends_with("\n\nToday's date is 2026-12-22."));

    let d = rig.engine.detail(1).unwrap();
    assert!(d.forwarded.unwrap().contains("<project>"));
    let diff = rig
        .engine
        .compare(
            (1, Part::Request),
            (1, Part::Forwarded),
            DiffOptions::default(),
        )
        .unwrap()
        .diff;
    assert!(!diff.identical && diff.added >= 1);

    let dry = rig
        .engine
        .dry_run(1, Some(id), false, DiffOptions::default())
        .unwrap();
    assert!(dry.changed);
    assert_eq!(dry.applied, vec!["cwd"]);

    let on_disk = std::fs::read_to_string(rig._dir.0.join("laminar_config.json")).unwrap();
    let on_disk: Config = serde_json::from_str(&on_disk).unwrap();
    assert!(on_disk.rewrite && on_disk.ultracode);
}

fn claude_code(text: &str) -> Value {
    json!({
        "model": "claude-opus-5-6",
        "stream": true,
        "max_tokens": 100,
        "tools": [{"name": "Bash", "input_schema": {}}],
        "system": [
            {"type": "text", "text": "x-anthropic-billing-header: cc_version=2.1.356.8a5; cc_entrypoint=cli;"},
            {"type": "text", "text": "You are Claude Code, Anthropic's official CLI for Claude.", "cache_control": {"type": "ephemeral"}},
            {"type": "text", "text": "\nYou are an agent.\n\n# Harness\n - Text is shown to the user.\n\n# Memory\nYou have a memory.", "cache_control": {"type": "ephemeral"}}
        ],
        "messages": [
            {"role": "user", "content": [
                {"type": "text", "text": "<system-reminder>\n# gitStatus\nclean\n</system-reminder>"},
                {"type": "text", "text": text}
            ]},
            {"role": "system", "output_config": {"effort": "medium"}, "content": [
                {"type": "text", "text": "# Environment\n - Primary working directory: /home/dev/app\n\nToday's date is 2026-12-22."}
            ]}
        ]
    })
}

#[tokio::test]
async fn editing_a_prompt_changes_the_requests_that_follow() {
    let rig = rig().await;
    rig.engine.set_flags(REWRITE);
    rig.post(claude_code("one")).await.bytes().await.unwrap();
    let s = rig.settled(1).await;
    assert_eq!(s.purpose, Some(Purpose::Chat));
    assert_eq!(s.model_name.as_deref(), Some("Opus 5.6"));

    let kinds: Vec<PromptKind> = rig
        .engine
        .detail(1)
        .unwrap()
        .prompts
        .iter()
        .map(|p| p.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            PromptKind::Billing,
            PromptKind::Identity,
            PromptKind::Instructions,
            PromptKind::Reminder,
            PromptKind::Message
        ]
    );

    rig.engine.set_edits_name("My prompts");
    let edit = |place, section, change| {
        rig.engine
            .edit_prompt(&EditRequest {
                id: 1,
                place,
                section,
                change,
            })
            .unwrap()
    };
    let instructions = Place::System { index: 2 };
    let first = edit(
        instructions,
        Some(1),
        Change::Write {
            text: "# Harness\n - Text is shown to nobody.".into(),
            whole: false,
        },
    );
    assert!(first.save.error.is_none());
    assert_eq!(
        first.save.config.presets[0].name, "My prompts",
        "the first edit makes a preset for itself"
    );
    assert_eq!(first.save.config.default_preset, first.preset_id);
    let second = edit(instructions, Some(2), Change::Remove);
    assert_eq!(second.preset_id, first.preset_id);
    let last = edit(
        Place::Message { index: 1, block: 0 },
        Some(1),
        Change::Remove,
    );
    assert_eq!(last.save.config.presets[0].rules.len(), 3);
    assert_eq!(rig.engine.config(), last.save.config);

    let view = rig.engine.prompts(1).unwrap();
    assert!(view.stale, "request #1 went out before the edits");
    assert_eq!(view.prompts[2].state, PromptState::Changed);

    rig.post(claude_code("two")).await.bytes().await.unwrap();
    let s = rig.settled(2).await;
    assert_eq!(s.applied_rules.len(), 3, "{:?}", s.rewrite_warning);
    assert!(s.rewrite_warning.is_none());
    let sent = rig.seen.lock().unwrap().bodies[1].clone();
    assert_eq!(
        sent["system"][2]["text"],
        "\nYou are an agent.\n\n# Harness\n - Text is shown to nobody."
    );
    assert_eq!(
        sent["messages"][1]["content"][0]["text"],
        "# Environment\n - Primary working directory: /home/dev/app"
    );
    assert_eq!(sent["messages"][1]["output_config"]["effort"], "medium");
    assert!(!rig.engine.prompts(2).unwrap().stale);
    assert_eq!(rig.engine.detail(2).unwrap().forwarded_prompts.len(), 5);

    edit(instructions, Some(1), Change::Restore);
    edit(instructions, Some(2), Change::Restore);
    let place = Place::Message { index: 1, block: 0 };
    let none = edit(place, Some(1), Change::Restore);
    assert!(none.save.saved && none.save.config.presets[0].rules.is_empty());
    let again = edit(place, Some(1), Change::Restore);
    assert!(!again.save.saved, "there is nothing left to restore");
    assert_eq!(again.save.rev, none.save.rev);
    rig.post(claude_code("two")).await.bytes().await.unwrap();
    assert!(!rig.settled(3).await.rewritten);
}

#[tokio::test]
async fn claude_codes_own_requests_are_named() {
    let rig = rig().await;
    let quota = json!({"model": "claude-haiku-4-5-20251001", "max_tokens": 1,
        "messages": [{"role": "user", "content": "quota"}]});
    rig.post(quota).await.bytes().await.unwrap();
    let s = rig.settled(1).await;
    assert_eq!(s.purpose, Some(Purpose::Quota));
    assert_eq!(s.model_name.as_deref(), Some("Haiku 4.5"));

    let name = json!({"model": "namer", "tools": [],
        "system": "You are naming a coding session so the user can pick it out of a list.",
        "messages": [{"role": "user", "content": "<session>fix the login</session>"}]});
    rig.post(name).await.bytes().await.unwrap();
    let s = rig.settled(2).await;
    assert_eq!(s.purpose, Some(Purpose::Title));
    assert_eq!(s.title.as_deref(), Some("Fix the login"));

    let sent = rig
        .client
        .post(format!("{}/v1/messages", rig.proxy))
        .header("x-claude-code-agent-id", "agent-7")
        .json(&chat(false))
        .send();
    sent.await.unwrap().bytes().await.unwrap();
    let s = rig.settled(3).await;
    assert_eq!(s.purpose, Some(Purpose::Subagent));
    assert_eq!(s.agent_id.as_deref(), Some("agent-7"));
}

#[tokio::test]
async fn a_head_request_is_complete_without_a_body() {
    let rig = rig().await;
    let url = format!("{}/api/hello", rig.proxy);
    let resp = rig.client.head(&url).send().await.unwrap();
    assert_eq!(resp.status(), 200);
    let s = rig.settled(1).await;
    assert_eq!(s.state, RecordState::Done, "nobody hung up");
    assert_eq!((s.purpose, s.resp_bytes), (None, 0));
}

#[tokio::test]
async fn capture_off_still_forwards_but_records_nothing() {
    let rig = rig().await;
    rig.engine.set_flags(FlagsChange {
        capture: Some(false),
        ..FlagsChange::default()
    });
    let resp = rig.post(chat(true)).await;
    assert_eq!(resp.text().await.unwrap(), SSE);
    assert!(rig.engine.snapshot().records.is_empty());
}

#[tokio::test]
async fn client_hanging_up_mid_stream_is_recorded_as_cancelled() {
    let rig = rig().await;
    let mut slow = chat(true);
    slow["model"] = json!("slow");
    let mut resp = rig.post(slow).await;
    assert_eq!(resp.status(), 200);
    let first = resp.chunk().await.unwrap();
    assert!(first.is_some());
    drop(resp);
    let s = rig.settled(1).await;
    assert_eq!(s.state, RecordState::Cancelled);
}

#[tokio::test]
async fn unreachable_upstream_gives_a_clear_502() {
    let dir = temp_dir("down");
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut opts = EngineOptions::with_config("test", dir.join("c.json"));
    opts.listen = Some("127.0.0.1:0".into());
    opts.upstream = Some(format!("http://127.0.0.1:{port}"));
    let engine = Engine::new(opts, Arc::new(Collect::default())).unwrap();
    let status = engine.start().await;
    let resp = reqwest::Client::new()
        .post(format!("http://{}/v1/messages", status.listen))
        .json(&chat(false))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 502);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["type"], "error");
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("upstream request failed")
    );
    let s = engine.snapshot().records.remove(0);
    assert_eq!(s.state, RecordState::Error);
    assert!(s.error.is_some());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn busy_port_is_reported_not_silent() {
    let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let taken = holder.local_addr().unwrap().to_string();
    let dir = temp_dir("busy");
    let mut opts = EngineOptions::with_config("test", dir.join("c.json"));
    opts.listen = Some(taken.clone());
    let engine = Engine::new(opts, Arc::new(Collect::default())).unwrap();
    let status = engine.start().await;
    assert_eq!(status.state, ProxyState::Failed);
    assert!(status.error.unwrap().contains("already in use"));

    let api = "https://api.anthropic.com";
    let status = engine.reconfigure("127.0.0.1:0", api).await.unwrap();
    assert_eq!(status.state, ProxyState::Running);

    let error = engine.reconfigure(&taken, api).await.unwrap_err();
    assert!(error.contains("already in use"), "{error}");
    let back = engine.status();
    assert_eq!(
        (back.state, back.listen),
        (ProxyState::Running, status.listen)
    );
    assert_eq!(engine.config().proxy.listen, "127.0.0.1:0");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn what_the_environment_says_is_not_written_down() {
    let dir = TempDir(temp_dir("env"));
    let path = dir.0.join("c.json");
    let mut opts = EngineOptions::with_config("test", path.clone());
    opts.listen = Some("127.0.0.1:0".into());
    opts.upstream = Some("http://127.0.0.1:9".into());
    opts.rewrite = Some(true);
    opts.max_records = Some(7);
    let engine = Engine::new(opts, Arc::new(Collect::default())).unwrap();
    let on_disk = || laminar_core::config::read(&path, false).unwrap().config;

    engine.set_flags(FlagsChange {
        ultracode: Some(true),
        ..FlagsChange::default()
    });
    let mut cfg = engine.config();
    cfg.proxy.memory_budget_mb = 64;
    save(&engine, cfg);
    let status = engine.start().await;
    let upstream = "http://127.0.0.1:10";
    engine.reconfigure(&status.listen, upstream).await.unwrap();

    let want = Config {
        ultracode: true,
        proxy: ProxySettings {
            upstream: upstream.into(),
            memory_budget_mb: 64,
            ..ProxySettings::default()
        },
        ..Config::default()
    };
    assert_eq!(on_disk(), want);
    assert!(engine.flags().rewrite);
    let stats = engine.stats();
    assert_eq!((stats.max_records, stats.budget_bytes), (7, 64 << 20));

    engine.set_flags(REWRITE);
    assert!(on_disk().rewrite);
    let mut cfg = engine.config();
    cfg.proxy.max_records = 50;
    save(&engine, cfg);
    assert_eq!(engine.stats().max_records, 50);
}

#[test]
fn a_config_that_cannot_be_read_is_not_lost() {
    let dir = TempDir(temp_dir("unread"));
    let path = dir.0.join("c.json");
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(path.join("rules"), "mine").unwrap();
    let opts = EngineOptions::with_config("test", path.clone());
    let engine = Engine::new(opts, Arc::new(Collect::default())).unwrap();
    assert!(engine.notices()[0].starts_with("Could not read"));
    assert!(path.join("rules").exists(), "it may be fine the next time");

    engine.set_flags(REWRITE);
    let on_disk = laminar_core::config::read(&path, false).unwrap().config;
    assert!(on_disk.rewrite);
    let kept = std::fs::read_dir(&dir.0)
        .unwrap()
        .map(|e| e.unwrap().path().join("rules"))
        .find(|rules| rules.exists());
    assert_eq!(std::fs::read_to_string(kept.unwrap()).unwrap(), "mine");
}

#[tokio::test]
async fn a_config_made_from_an_older_one_is_refused() {
    let rig = rig().await;
    let (old, base) = rig.engine.config_and_rev();
    let mut mine = old.clone();
    mine.proxy.capture_on_start = false;
    save(&rig.engine, mine.clone());
    let mut late = old;
    late.proxy.memory_budget_mb = 99;
    let out = rig.engine.save_config(base, late, Some("someone"));
    assert!(!out.saved);
    assert_eq!((out.rev, &out.config), (base + 1, &mine));
    assert_eq!(rig.engine.config(), mine);
}

#[tokio::test]
async fn secrets_stay_out_of_the_list_and_the_log() {
    const KEY: &str = "sk-ant-api03-ABCDEFGHIJKLMNOP";
    let rig = rig().await;
    let sent = rig
        .client
        .get(format!("{}/api/hello?key={KEY}", rig.proxy))
        .header("user-agent", format!("tool {KEY}"))
        .send();
    sent.await.unwrap().bytes().await.unwrap();
    let s = rig.settled(1).await;
    assert_eq!(s.path, "/api/hello?key=<secret redacted>");
    let everything = serde_json::to_string(&rig.engine.snapshot()).unwrap();
    assert!(everything.contains("/api/hello") && !everything.contains(KEY));
}
