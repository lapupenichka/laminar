use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::post;
use laminar_cli::{Output, World, run};
use laminar_core::agents::Homes;
use laminar_core::control::{self, Control};
use laminar_core::types::{ProxyState, RecordState};
use laminar_core::{Engine, EngineOptions, NullSink};
use serde_json::{Value, json};

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("laminar-cli-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

type Seen = Arc<Mutex<Vec<Value>>>;

async fn messages(State(seen): State<Seen>, body: Bytes) -> impl IntoResponse {
    seen.lock()
        .unwrap()
        .push(serde_json::from_slice(&body).unwrap());
    let answer = json!({
        "id": "msg_1", "type": "message", "role": "assistant", "model": "claude-opus-5-6",
        "content": [{"type": "text", "text": "Fine, thanks."}],
        "stop_reason": "end_turn",
        "usage": {"input_tokens": 10, "cache_read_input_tokens": 900, "cache_creation_input_tokens": 90, "output_tokens": 7}
    });
    (
        [(header::CONTENT_TYPE, "application/json")],
        answer.to_string(),
    )
}

struct Rig {
    engine: Arc<Engine>,
    control: Option<Control>,
    proxy: String,
    seen: Seen,
    world: World,
    dir: TempDir,
}

fn world(dir: &TempDir) -> World {
    let cli = dir.0.join("laminar-cli");
    std::fs::write(&cli, "").unwrap();
    World {
        config: dir.0.join("laminar_config.json"),
        import_legacy: false,
        session: Some("chat-one".into()),
        homes: Ok(Homes::at(dir.0.join("home"))),
        cli: Ok(cli),
    }
}

async fn rig() -> Rig {
    rig_with(|_| {}).await
}

async fn rig_with(set: impl FnOnce(&mut EngineOptions)) -> Rig {
    let seen = Seen::default();
    let app = Router::new()
        .route("/v1/messages", post(messages))
        .with_state(seen.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let dir = TempDir::new();
    let world = world(&dir);
    let mut options = EngineOptions::with_config("test", world.config.clone());
    options.listen = Some("127.0.0.1:0".into());
    options.upstream = Some(upstream);
    set(&mut options);
    let engine = Engine::new(options, Arc::new(NullSink)).unwrap();
    let status = engine.start().await;
    assert_eq!(status.state, ProxyState::Running, "{:?}", status.error);
    Rig {
        proxy: format!("http://{}", status.listen),
        control: Some(control::open(engine.clone()).await.unwrap()),
        engine,
        seen,
        world,
        dir,
    }
}

const IDENTITY: &str = "You are Claude Code, Anthropic's official CLI for Claude.";
const INSTRUCTIONS: &str = "You help with code.\n\n# Tone\n - Be brief.\n - Be kind.\n\n# Memory\nYou have a memory folder.\nKey: sk-ant-api03-ABCDEFGHIJKLMNOP\n\n# Environment\n - Platform: linux\n - Folder: /home/dev/app\n";

fn chat(question: &str) -> Value {
    json!({
        "model": "claude-opus-5-6",
        "max_tokens": 32000,
        "tools": [{"name": "Bash", "input_schema": {"type": "object"}}],
        "system": [
            {"type": "text", "text": "x-anthropic-billing-header: cc_version=2.1.357.8a5; cc_entrypoint=cli;"},
            {"type": "text", "text": IDENTITY},
            {"type": "text", "text": INSTRUCTIONS}
        ],
        "messages": [{"role": "user", "content": [
            {"type": "text", "text": "<system-reminder>\nToday's date is 2026-12-23.\n</system-reminder>"},
            {"type": "text", "text": question}
        ]}]
    })
}

impl Rig {
    async fn send(&self, session: &str, body: &Value) -> u64 {
        let before = self.engine.summaries().last().map_or(0, |s| s.id);
        let answer = reqwest::Client::new()
            .post(format!("{}/v1/messages?beta=true", self.proxy))
            .header("x-claude-code-session-id", session)
            .json(body)
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), 200);
        answer.bytes().await.unwrap();
        for _ in 0..400 {
            if let Some(s) = self.engine.summaries().last()
                && s.id > before
                && s.state == RecordState::Done
            {
                return s.id;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("the request was not captured");
    }

    async fn cli(&self, args: &[&str]) -> Output {
        cli(&self.world, args).await
    }

    async fn ok(&self, args: &[&str]) -> String {
        ok(&self.world, args).await
    }

    async fn json(&self, args: &[&str]) -> Value {
        let args = [args, &["--json"]].concat();
        serde_json::from_str(&self.ok(&args).await).unwrap()
    }

    async fn fails(&self, args: &[&str]) -> String {
        let out = self.cli(args).await;
        assert_eq!((out.code, out.out.as_str()), (1, ""), "{args:?}: {out:?}");
        out.err
    }

    fn instructions(&self) -> String {
        let seen = self.seen.lock().unwrap();
        let system = &seen.last().unwrap()["system"];
        system[2]["text"].as_str().unwrap_or_default().to_string()
    }

    fn file(&self, name: &str) -> String {
        self.dir.0.join(name).display().to_string()
    }
}

async fn cli(world: &World, args: &[&str]) -> Output {
    run([&["laminar-cli"], args].concat(), world.clone()).await
}

async fn ok(world: &World, args: &[&str]) -> String {
    let out = cli(world, args).await;
    assert_eq!((out.code, out.err.as_str()), (0, ""), "{args:?}: {out:?}");
    out.out
}

#[tokio::test]
async fn looking_at_requests() {
    let rig = rig().await;
    let status = rig.ok(&["status"]).await;
    assert!(status.starts_with("laminar test is running."), "{status}");
    assert!(status.contains("This chat doesn't go through laminar"));
    assert!(rig.ok(&["requests"]).await.contains("hasn't seen a chat"));
    assert!(rig.fails(&["prompts"]).await.contains("hasn't seen a chat"));

    rig.send("chat-one", &chat("How are you?")).await;
    let mut second = chat("How are you?");
    let more = json!([
        {"role": "assistant", "content": "Fine, thanks."},
        {"role": "user", "content": "Great"}
    ]);
    second["messages"]
        .as_array_mut()
        .unwrap()
        .extend(more.as_array().unwrap().clone());
    rig.send("chat-one", &second).await;
    rig.send("chat-two", &chat("Another chat")).await;

    let status = rig.json(&["status"]).await;
    assert_eq!(status["this_chat_connected"], json!(true));
    assert_eq!(status["url"], json!(rig.proxy));

    let list = rig.ok(&["requests"]).await;
    let lines: Vec<&str> = list.lines().collect();
    assert!(lines[0].starts_with("ID"), "{list}");
    assert!(lines[1].starts_with("3 ") && lines[1].contains("Another chat"));
    assert!(lines[2].contains("Opus 5.6") && lines[2].contains("90%"));
    assert!(list.contains("This chat is session chat-one."), "{list}");
    let ids = |v: Value| -> Vec<u64> {
        let list = v.as_array().unwrap();
        list.iter().map(|s| s["id"].as_u64().unwrap()).collect()
    };
    assert_eq!(ids(rig.json(&["requests", "-n", "1"]).await), [3]);
    assert_eq!(
        ids(rig.json(&["requests", "--session", "chat-o"]).await),
        [2, 1]
    );
    assert_eq!(ids(rig.json(&["requests", "--search", "GREAT"]).await), [2]);
    assert_eq!(ids(rig.json(&["requests", "--after", "2"]).await), [3]);
    assert!(ids(rig.json(&["requests", "--errors"]).await).is_empty());

    let show = rig.ok(&["show"]).await;
    assert!(show.starts_with("Request 2: chat, Opus 5.6"), "{show}");
    assert!(show.contains("1000 in (900 read from the cache"), "{show}");
    assert!(show.contains("Fine, thanks."));
    let path = |p: &'static str| ["show", "2", "--body", "request", "--path", p];
    assert_eq!(rig.ok(&path("messages.-1.content")).await, "Great\n");
    assert!(rig.fails(&path("messages.7")).await.contains("a list of 3"));
    assert!(rig.fails(&["show", "9"]).await.contains("request 9 is not"));
    let file = rig.file("request.json");
    let saved = rig
        .ok(&["show", "2", "--body", "request", "--out", &file])
        .await;
    assert!(saved.contains(&file), "{saved}");
    let body: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(body["messages"].as_array().unwrap().len(), 3);
    assert!(!body.to_string().contains("ABCDEFGHIJKLMNOP"));

    let compared = rig.ok(&["compare"]).await;
    assert!(compared.starts_with("- request 1, chat"), "{compared}");
    assert!(compared.contains("The prompt cache holds"), "{compared}");
    assert!(compared.contains("2 added at the end"), "{compared}");
    assert!(rig.fails(&["compare", "1"]).await.contains("is the first"));
    let other = rig.json(&["compare", "1", "3"]).await;
    assert_eq!(other["a"]["id"], json!(1));
    assert_eq!(
        other["result"]["structure"]["cache_break"]["section"],
        json!("messages")
    );
    assert!(rig.ok(&["log", "-n", "5"]).await.contains("Opus 5.6"));
}

#[tokio::test]
async fn system_prompts_are_listed_and_found_by_name() {
    let rig = rig().await;
    rig.send("chat-one", &chat("Hi")).await;
    let list = rig.ok(&["prompts"]).await;
    for line in [
        "Request 1: chat, Opus 5.6, just now",
        "Service line (don't change)",
        "Who Claude is (don't change)",
        "    Introduction",
        "    Memory",
        "Today's date",
    ] {
        assert!(list.contains(line), "no \"{line}\" in:\n{list}");
    }
    let all = rig.json(&["prompts", "1"]).await;
    let memory = all
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "Memory")
        .unwrap();
    assert_eq!(memory["part"], json!("1:3.3"));
    assert_eq!(memory["place"], json!("system[2]"));

    let text = "# Memory\nYou have a memory folder.\nKey: <secret redacted>";
    for address in [
        "1:3.3",
        "3.3",
        ":3.3",
        "last:3.3",
        "Memory",
        "1:# Memory",
        "memo",
    ] {
        let got = rig.ok(&["prompts", address]).await;
        assert!(got.starts_with(text), "{address}: {got}");
    }
    assert_eq!(rig.ok(&["prompts", "identity"]).await.trim(), IDENTITY);
    assert!(rig.fails(&["prompts", "1:3.9"]).await.contains("no 1:3.9"));
    assert!(rig.fails(&["prompts", "Nope"]).await.contains("\"nope\""));
    let vague = rig.fails(&["prompts", "in"]).await;
    assert!(
        vague.contains("2 parts of request 1 fit that name"),
        "{vague}"
    );
    assert!(vague.contains("  1:3  Instructions\n  1:3.1  Introduction"));
}

#[tokio::test]
async fn changing_system_prompts() {
    let rig = rig().await;
    rig.send("chat-one", &chat("Hi")).await;

    let config = rig.engine.config();
    let dry = rig.ok(&["remove", "Memory", "--dry-run"]).await;
    assert!(dry.starts_with("Would leave out 1:3.3 (Memory)."), "{dry}");
    assert!(dry.contains("Nothing was changed"));
    assert_eq!(rig.engine.config(), config);

    let done = rig.ok(&["remove", "Memory"]).await;
    assert!(done.starts_with("Left out 1:3.3 (Memory)."), "{done}");
    assert!(done.contains("Rewriting is off"), "{done}");
    assert_eq!(rig.ok(&["set", "rewrite", "on"]).await, "Rewrite is on.\n");
    let again = rig.ok(&["remove", "1:3.3"]).await;
    assert!(!again.contains("Rewriting is off"), "{again}");

    let done = rig.ok(&["edit", "Tone", "--append", "- Be funny."]).await;
    assert!(done.contains("+ - Be funny."), "{done}");
    let done = rig
        .ok(&["edit", "3.4", "--replace", "linux", "--with", "a toaster"])
        .await;
    assert!(done.contains("-  - Platform: linux\n+  - Platform: a toaster"));
    assert!(
        rig.ok(&["prompts", "3.3"])
            .await
            .starts_with("[Left out by rule 1.1.")
    );
    let original = rig.ok(&["prompts", "3.3", "--original"]).await;
    assert!(original.starts_with("# Memory"));
    let list = rig.ok(&["prompts"]).await;
    assert!(
        list.contains("left out") && list.contains("changed"),
        "{list}"
    );
    assert!(
        rig.ok(&["prompts", "--diff"])
            .await
            .contains("+ - Be funny.")
    );

    rig.send("chat-two", &chat("Hi")).await;
    assert_eq!(
        rig.instructions(),
        "You help with code.\n\n# Tone\n - Be brief.\n - Be kind.\n- Be funny.\n\n# Environment\n - Platform: a toaster\n - Folder: /home/dev/app\n"
    );

    let file = rig.file("part.md");
    rig.ok(&["prompts", "Environment", "--out", &file]).await;
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("a toaster"), "what it says now: {text}");
    let edited = text.replace("a toaster", "Windows");
    std::fs::write(&file, format!("\u{feff}{}", edited.replace('\n', "\r\n"))).unwrap();
    rig.ok(&["edit", "Environment", "--file", &file]).await;
    rig.send("chat-one", &chat("Hi")).await;
    assert!(
        rig.instructions()
            .contains("\n - Platform: Windows\n - Folder")
    );

    let back = rig.ok(&["restore", "Memory"]).await;
    assert!(back.starts_with("Restored"), "{back}");
    let nothing = rig.ok(&["restore", "Memory"]).await;
    assert!(nothing.starts_with("Nothing to do"), "{nothing}");
    let all = rig.ok(&["restore", "--all", "--dry-run"]).await;
    assert!(all.starts_with("Would take back 2 changes"), "{all}");
    let all = rig.ok(&["restore", "--all"]).await;
    assert!(all.starts_with("Took back 2 changes"), "{all}");
    let all = rig.ok(&["restore", "--all"]).await;
    assert!(all.starts_with("Nothing to take back"), "{all}");
    rig.send("chat-one", &chat("Hi")).await;
    assert_eq!(rig.instructions(), INSTRUCTIONS);
}

#[tokio::test]
async fn a_change_made_in_one_project_fits_the_others() {
    let rig = rig().await;
    let send = async |project: &str| {
        let mut body = chat("hi");
        body["system"][2]["text"] = json!(format!(
            "You help with code.\n\n# Memory\nYou have a memory at `/home/dev/.claude/projects/-work-{project}/memory/`. Write to it.\n\nOne fact per file.\n\n# Environment\n - Primary working directory: /work/{project}\n"
        ));
        rig.send("chat-one", &body).await;
        rig.instructions()
    };
    send("app").await;
    rig.ok(&["set", "rewrite", "on"]).await;

    let part = rig.file("part.md");
    let short = "# Memory\nNotes: `/home/dev/.claude/projects/-work-app/memory/`, one fact each.";
    std::fs::write(&part, short).unwrap();
    let out = rig.ok(&["edit", "Memory", "--file", &part]).await;
    assert!(
        out.contains("-work-app/memory/") && !out.contains("Note:"),
        "{out}"
    );
    assert!(send("app").await.contains(short));
    let other = send("site").await;
    assert!(
        other.contains("Notes: `/home/dev/.claude/projects/-work-site/memory/`"),
        "{other}"
    );
    assert!(!other.contains("-work-app"), "{other}");
    let all = rig.ok(&["rules", "export"]).await;
    assert!(all.contains("{{laminar.memory}}"), "{all}");

    let args = [
        "edit",
        "Environment",
        "--append",
        " - Main project: /work/site",
    ];
    let out = rig.ok(&args).await;
    assert!(out.contains("Note: the new text says /work/site"), "{out}");
    assert!(out.contains("{{laminar.cwd}}"), "{out}");
    let app = send("app").await;
    assert!(
        app.contains("directory: /work/app\n - Main project: /work/site"),
        "{app}"
    );
    let args = [
        "edit",
        "Environment",
        "--replace",
        "project: /work/site",
        "--with",
        "project: {{laminar.cwd}}",
    ];
    assert!(!rig.ok(&args).await.contains("Note:"));
    assert!(send("site").await.contains("Main project: /work/site"));
    assert!(send("app").await.contains("Main project: /work/app"));
}

#[tokio::test]
async fn mistakes_are_explained() {
    let rig = rig().await;
    rig.send("chat-one", &chat("Hi")).await;
    let config = rig.engine.config();
    for (args, reason) in [
        (&["remove", "1:2"][..], "--force"),
        (&["edit", "1:1", "--append", "x"], "--force"),
        (&["remove", "1"], "whole request"),
        (
            &["edit", "Tone", "--replace", "Be", "--with", "x"],
            "2 times",
        ),
        (
            &["edit", "Tone", "--replace", "zzz", "--with", "x"],
            "not in 1:3.2",
        ),
        (&["edit", "Tone", "--file", "no-such-file"], "cannot read"),
        (&["rules", "off", "1.1"], "no rule 1.1"),
        (&["rules", "use", "nope"], "no preset"),
        (
            &["rules", "add", "--find", "(", "--regex"],
            "cannot be used",
        ),
    ] {
        let said = rig.fails(args).await;
        assert!(said.contains(reason), "{args:?}: {said}");
    }
    let a_few_words = "--replace <OLD> --with <NEW>";
    for (args, reason) in [
        (&["edit", "Tone"][..], a_few_words),
        (&["edit", "Tone", "--with", "x"], a_few_words),
        (&["edit", "Tone", "--replace", "x"], a_few_words),
        (&["edit", "Tone", "New text."], "--file <FILE>"),
        (
            &["edit", "Tone", "--append", "x", "--file", "y"],
            "cannot be used with",
        ),
        (&["restore"], "<PART>"),
        (&["set", "rewrite", "maybe"], "on, off"),
        (&["nonsense"], "unrecognized"),
    ] {
        let out = rig.cli(args).await;
        assert_eq!(out.code, 2, "{args:?}");
        assert!(out.err.contains(reason), "{args:?}: {}", out.err);
    }
    assert_eq!(rig.engine.config(), config);
    let forced = rig.ok(&["remove", "1:2", "--force"]).await;
    assert!(forced.starts_with("Left out 1:2"), "{forced}");
}

#[tokio::test]
async fn rules() {
    let rig = rig().await;
    rig.send("chat-one", &chat("Hi")).await;
    let added = rig
        .ok(&["rules", "add", "--find", "kind", "--replace", "nice"])
        .await;
    assert!(
        added.starts_with("Added rule 1.1 to \"My edits\""),
        "{added}"
    );
    rig.ok(&["set", "rewrite", "on"]).await;
    rig.ok(&[
        "rules",
        "add",
        "--find",
        r"B(\w)",
        "--replace",
        "b$1",
        "--regex",
        "--in",
        "system",
    ])
    .await;
    let test = rig.ok(&["rules", "test"]).await;
    assert!(test.contains("be nice."), "{test}");
    rig.ok(&["rules", "off", "1.1"]).await;
    rig.send("chat-one", &chat("Hi")).await;
    assert!(rig.instructions().contains(" - be brief.\n - be kind."));

    let list = rig.ok(&["rules"]).await;
    assert!(list.contains("1.1") && list.contains("off"), "{list}");
    let file = rig.file("rules.json");
    rig.ok(&["rules", "export", "--out", &file]).await;
    rig.ok(&["rules", "delete", "1.2"]).await;
    rig.ok(&["rules", "use", "none"]).await;
    let config = rig.engine.config();
    assert_eq!(config.presets[0].rules.len(), 1);
    assert_eq!(config.default_preset, None);
    rig.ok(&["rules", "import", &file, "--replace"]).await;
    let config = rig.engine.config();
    assert_eq!(config.presets.len(), 1);
    assert_eq!(config.presets[0].rules.len(), 2);
    assert_eq!(config.default_preset, Some(1));
}

#[tokio::test]
async fn presets_go_from_one_laminar_to_another() {
    let (mine, theirs) = (rig().await, rig().await);
    mine.ok(&["rules", "add", "--find", "a", "--replace", "/home/jo/x"])
        .await;
    theirs.ok(&["rules", "add", "--find", "b"]).await;
    let own = theirs.engine.config();

    let file = theirs.file("preset.json");
    let said = mine
        .ok(&["rules", "export", "--preset", "my edits", "--out", &file])
        .await;
    assert!(
        said.ends_with("Personal data in the file: /home/jo\n"),
        "{said}"
    );
    let printed = mine.ok(&["rules", "export", "--preset", "1"]).await;
    assert_eq!(printed, std::fs::read_to_string(&file).unwrap());
    assert!(!printed.contains("overrides"), "{printed}");

    let said = theirs.ok(&["rules", "import", &file]).await;
    assert!(
        said.starts_with("Added preset 2 \"My edits (2)\" with 1 rule."),
        "{said}"
    );
    let config = theirs.engine.config();
    assert_eq!(config.presets[0], own.presets[0]);
    assert_eq!(
        config.presets[1].rules,
        mine.engine.config().presets[0].rules
    );
    assert_eq!(config.default_preset, own.default_preset);

    let said = mine.ok(&["rules", "import", &file]).await;
    assert!(said.starts_with("Already there: preset 1"), "{said}");
    assert_eq!(mine.engine.config().presets.len(), 1);

    for (text, reason) in [
        ("{\"presets\": []}", "no presets"),
        ("{\"model\": \"x\"}", "missing field `presets`"),
        (
            "{\"presets\": [{\"name\": \"p\", \"rules\": [{\"is_regex\": true, \"find\": \"(\"}]}]}",
            "cannot be used",
        ),
    ] {
        std::fs::write(&file, text).unwrap();
        let said = mine.fails(&["rules", "import", &file]).await;
        assert!(said.contains(reason), "{said}");
    }
    assert_eq!(mine.engine.config().presets.len(), 1);
}

#[tokio::test]
async fn switches_set_for_one_launch() {
    let rig = rig_with(|o| o.rewrite = Some(true)).await;
    let said = rig.ok(&["rules", "add", "--find", "a"]).await;
    assert!(!said.contains("Rewriting is off"), "{said}");
    let list = rig.ok(&["rules"]).await;
    assert!(list.starts_with("Rewriting is on."), "{list}");
    let on_disk = || {
        let read = laminar_core::config::read(&rig.world.config, false);
        read.unwrap().config
    };
    assert_eq!(on_disk().presets[0].rules.len(), 1);
    assert!(!on_disk().rewrite);
    rig.ok(&["set", "rewrite", "on"]).await;
    assert!(on_disk().rewrite);
}

#[tokio::test]
async fn many_agents_at_once() {
    let rig = rig().await;
    rig.send("chat-one", &chat("Hi")).await;
    let add = |i: usize| {
        let world = rig.world.clone();
        tokio::spawn(async move {
            let find = format!("word{i}");
            if i.is_multiple_of(2) {
                cli(&world, &["edit", "Tone", "--append", &find]).await
            } else {
                cli(&world, &["rules", "add", "--find", &find]).await
            }
        })
    };
    let tasks: Vec<_> = (0..4).map(add).collect();
    for t in tasks {
        let out = t.await.unwrap();
        assert_eq!(out.code, 0, "{out:?}");
    }
    let rules = &rig.engine.config().presets[0].rules;
    assert_eq!(rules.len(), 3, "{rules:?}");
}

#[tokio::test]
async fn only_with_the_key_and_only_while_it_runs() {
    let mut rig = rig().await;
    let door = control::find(&rig.world.config).await.unwrap();
    let http = control::http();
    let url = format!("{}/v1/requests", door.url);
    for ask in [
        http.get(&url),
        http.get(&url).bearer_auth("x"),
        http.get(&url).bearer_auth(door.key.to_uppercase()),
    ] {
        assert_eq!(ask.send().await.unwrap().status(), 401);
    }
    assert!(control::open(rig.engine.clone()).await.is_err());

    drop(rig.control.take());
    let file = control::door_path(&rig.world.config);
    assert!(!file.exists());
    let out = rig.cli(&["prompts"]).await;
    assert_eq!(out.code, 3, "{out:?}");
    assert!(out.err.contains("laminar isn't running"));

    std::fs::write(&file, serde_json::to_string(&door).unwrap()).unwrap();
    assert_eq!(rig.cli(&["status"]).await.code, 3);
    assert!(control::open(rig.engine.clone()).await.is_ok());
}

#[tokio::test]
async fn rules_can_be_changed_while_laminar_is_closed() {
    let dir = TempDir::new();
    let world = world(&dir);
    assert_eq!(cli(&world, &["status"]).await.code, 3);
    assert_eq!(cli(&world, &["set", "capture", "off"]).await.code, 3);
    ok(&world, &["rules", "add", "--find", "a", "--replace", "b"]).await;
    ok(&world, &["set", "rewrite", "on"]).await;
    let list = ok(&world, &["rules"]).await;
    assert!(list.starts_with("Rewriting is on."), "{list}");
    assert!(list.contains("replace \"a\" with \"b\""), "{list}");
    let config = laminar_core::config::read(&world.config, false)
        .unwrap()
        .config;
    assert!(config.rewrite);
    assert_eq!(config.presets[0].rules.len(), 1);

    std::fs::write(&world.config, "{ broken").unwrap();
    assert_eq!(cli(&world, &["rules", "add", "--find", "x"]).await.code, 1);
    assert_eq!(std::fs::read_to_string(&world.config).unwrap(), "{ broken");
}

#[tokio::test]
async fn the_skill_and_the_guide() {
    let dir = TempDir::new();
    let world = world(&dir);
    assert!(ok(&world, &["guide"]).await.starts_with("# laminar"));
    assert!(
        ok(&world, &["skill", "status"])
            .await
            .contains("not installed")
    );
    ok(&world, &["skill", "install", "claude"]).await;
    let file = dir.0.join("home/.claude/skills/laminar/SKILL.md");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        ok(&world, &["skill", "print"]).await
    );
    ok(&world, &["skill", "remove", "all"]).await;
    assert!(!file.exists());

    ok(&world, &["skill", "install", "claude"]).await;
    let mine = std::fs::read_to_string(&file).unwrap() + "\nMy own notes.\n";
    std::fs::write(&file, &mine).unwrap();
    for command in ["install", "remove"] {
        let out = cli(&world, &["skill", command, "claude"]).await;
        assert_eq!(out.code, 1);
        assert!(out.err.contains("was changed by hand"), "{out:?}");
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), mine);
}

#[tokio::test]
async fn every_command_in_the_skill_exists() {
    let rig = rig().await;
    rig.send("chat-one", &chat("Hi")).await;
    let text = ok(&rig.world, &["skill", "print"]).await;
    let mut seen = 0;
    for piece in text.split('`') {
        let Some(line) = piece.strip_prefix("laminar-cli ") else {
            continue;
        };
        let mut args = Vec::new();
        for (i, part) in line.split('"').enumerate() {
            match i % 2 {
                0 => args.extend(part.split_whitespace()),
                _ => args.push(part),
            }
        }
        let name = args.iter().any(|a| matches!(*a, "COMMAND" | "FILE"));
        let known = |a: &str| Output {
            code: 0,
            err: a.to_string(),
            ..Output::default()
        };
        let out = if name {
            known(line)
        } else {
            rig.cli(&args).await
        };
        assert_ne!(out.code, 2, "{line}: {}", out.err);
        seen += 1;
    }
    assert!(seen > 15, "only {seen} commands found");
}
