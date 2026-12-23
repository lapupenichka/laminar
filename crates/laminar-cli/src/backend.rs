use std::path::Path;

use laminar_core::config::{self, Config, ReadError};
use laminar_core::control::{
    self, CompareCall, ConfigChange, ConfigView, Door, EditAnswer, EditCall, StatusView, TestCall,
};
use laminar_core::edit::PromptsView;
use laminar_core::engine::{Comparison, DryRun, SaveOutcome};
use laminar_core::types::{Detail, Flags, FlagsChange, LogEntry, Summary};
use reqwest::{Client, Method, RequestBuilder};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{Fail, World};

pub(crate) struct Live {
    http: Client,
    door: Door,
}

impl Live {
    pub async fn find(config: &Path) -> Result<Self, Fail> {
        let door = control::find(config).await.ok_or(Fail::NotRunning)?;
        Ok(Self {
            http: control::http(),
            door,
        })
    }

    fn ask(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}/v1/{path}", self.door.url))
            .bearer_auth(&self.door.key)
    }

    async fn answer<T: DeserializeOwned>(&self, ask: RequestBuilder) -> Result<T, Fail> {
        let gone = |e: reqwest::Error| Fail::Error(format!("lost the connection to laminar: {e}"));
        let answer = ask.send().await.map_err(gone)?;
        let status = answer.status();
        let body = answer.bytes().await.map_err(gone)?;
        if status.is_success() {
            return serde_json::from_slice(&body).map_err(|e| {
                Fail::Error(format!(
                    "laminar {} gave an answer that this laminar-cli {} doesn't understand ({e}); use the one that came with it",
                    self.door.version,
                    env!("CARGO_PKG_VERSION")
                ))
            });
        }
        let said: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        Err(Fail::Error(match said["error"].as_str() {
            Some(e) => e.to_string(),
            None => format!(
                "laminar answered {status}: {}",
                String::from_utf8_lossy(&body)
            ),
        }))
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Fail> {
        self.answer(self.ask(Method::GET, path)).await
    }

    async fn post<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &impl Serialize,
    ) -> Result<T, Fail> {
        self.answer(self.ask(Method::POST, path).json(body)).await
    }

    pub async fn status(&self) -> Result<StatusView, Fail> {
        self.get("status").await
    }

    pub async fn requests(&self) -> Result<Vec<Summary>, Fail> {
        self.get("requests").await
    }

    pub async fn request(&self, id: u64) -> Result<Detail, Fail> {
        self.get(&format!("requests/{id}")).await
    }

    pub async fn prompts(&self, id: u64) -> Result<PromptsView, Fail> {
        self.get(&format!("requests/{id}/prompts")).await
    }

    pub async fn edit(&self, call: &EditCall) -> Result<EditAnswer, Fail> {
        self.post("edits", call).await
    }

    pub async fn compare(&self, call: &CompareCall) -> Result<Comparison, Fail> {
        self.post("compare", call).await
    }

    pub async fn test(&self, call: &TestCall) -> Result<DryRun, Fail> {
        self.post("test", call).await
    }

    pub async fn set_flags(&self, change: &FlagsChange) -> Result<Flags, Fail> {
        self.post("flags", change).await
    }

    pub async fn log(&self) -> Result<Vec<LogEntry>, Fail> {
        self.get("log").await
    }

    pub async fn config(&self) -> Result<ConfigView, Fail> {
        self.get("config").await
    }

    async fn put_config(&self, change: &ConfigChange) -> Result<SaveOutcome, Fail> {
        self.answer(self.ask(Method::PUT, "config").json(change))
            .await
    }
}

fn from_file(world: &World) -> Result<Config, Fail> {
    let path = world.config.display();
    match config::read(&world.config, world.import_legacy) {
        Ok(loaded) => Ok(loaded.config),
        Err(ReadError::Invalid(e)) => {
            Err(Fail::Error(format!("the config at {path} is invalid: {e}")))
        }
        Err(ReadError::Io(e)) => Err(Fail::Error(format!("cannot read {path}: {e}"))),
    }
}

pub(crate) async fn config(world: &World) -> Result<Config, Fail> {
    match Live::find(&world.config).await {
        Ok(live) => Ok(live.config().await?.config),
        Err(_) => from_file(world),
    }
}

pub(crate) async fn change(
    world: &World,
    f: impl Fn(&mut Config) -> Result<String, Fail>,
) -> Result<(String, Config), Fail> {
    let Ok(live) = Live::find(&world.config).await else {
        let mut config = from_file(world)?;
        let what = f(&mut config)?;
        config.normalize();
        config::save(&world.config, &config).map_err(Fail::Error)?;
        return Ok((what, config));
    };
    let ConfigView {
        mut rev, config, ..
    } = live.config().await?;
    let mut now = config;
    for _ in 0..5 {
        let mut config = now;
        let what = f(&mut config)?;
        let change = ConfigChange {
            base: rev,
            config,
            what: what.clone(),
        };
        let out = live.put_config(&change).await?;
        if out.saved {
            return match out.error {
                Some(e) => Err(Fail::Error(format!("changed, but not saved to disk: {e}"))),
                None => Ok((what, out.config)),
            };
        }
        (rev, now) = (out.rev, out.config);
    }
    Err(Fail::Error(
        "the rules keep changing; try again in a moment".to_string(),
    ))
}
