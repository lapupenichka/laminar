use std::sync::Arc;

use laminar_core::types::ProxyState;
use laminar_core::{Engine, EngineOptions, NullSink, control};
use serde_json::Value;

use crate::{Fail, Reply, World};

pub(crate) async fn serve(world: &World) -> Result<Reply, Fail> {
    let mut options = EngineOptions::from_env(env!("CARGO_PKG_VERSION"));
    options.config_path = world.config.clone();
    if control::find(&options.config_path).await.is_some() {
        return Err(Fail::Error("laminar is running already".to_string()));
    }
    let engine = Engine::new(options, Arc::new(NullSink)).map_err(Fail::Error)?;
    let status = engine.start().await;
    if status.state == ProxyState::Failed {
        return Err(Fail::Error(status.error.unwrap_or_default()));
    }
    let door = control::open(engine.clone()).await.map_err(Fail::Error)?;
    println!(
        "To connect Claude Code, start it with ANTHROPIC_BASE_URL=http://{}",
        status.listen
    );
    until_stopped().await;
    door.close();
    Ok(Reply {
        text: String::new(),
        json: Value::Null,
    })
}

#[cfg(unix)]
async fn until_stopped() {
    use tokio::signal::unix::{SignalKind, signal};
    let Ok(mut term) = signal(SignalKind::terminate()) else {
        let _ = tokio::signal::ctrl_c().await;
        return;
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
}

#[cfg(not(unix))]
async fn until_stopped() {
    let _ = tokio::signal::ctrl_c().await;
}
