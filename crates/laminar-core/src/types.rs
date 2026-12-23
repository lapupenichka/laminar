use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::prompts::PromptHead;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestKind {
    Messages,
    CountTokens,
    Other,
}

impl RequestKind {
    pub fn classify(path: &str) -> Self {
        let p = path.trim_end_matches('/');
        if p.ends_with("/v1/messages") {
            Self::Messages
        } else if p.ends_with("/v1/messages/count_tokens") {
            Self::CountTokens
        } else {
            Self::Other
        }
    }

    pub fn carries_prompt(self) -> bool {
        matches!(self, Self::Messages | Self::CountTokens)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    #[default]
    Chat,
    Subagent,
    Quota,
    Title,
    Suggestion,
    Compact,
    Helper,
}

impl Purpose {
    pub fn label(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Subagent => "subagent",
            Self::Quota => "quota check",
            Self::Title => "chat title",
            Self::Suggestion => "input suggestion",
            Self::Compact => "compaction",
            Self::Helper => "service request",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordState {
    Pending,
    Streaming,
    Done,
    Error,
    Cancelled,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cache_creation_input_tokens: Option<u64>,
    pub cache_read_input_tokens: Option<u64>,
}

impl Usage {
    pub fn read(v: &Value) -> Option<Self> {
        let count = |k: &str| v.get(k).and_then(Value::as_u64);
        let usage = Self {
            input_tokens: count("input_tokens"),
            output_tokens: count("output_tokens"),
            cache_creation_input_tokens: count("cache_creation_input_tokens"),
            cache_read_input_tokens: count("cache_read_input_tokens"),
        };
        (usage != Self::default()).then_some(usage)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Summary {
    pub id: u64,
    pub rev: u64,
    pub started_at: u64,
    pub session_id: Option<String>,
    pub agent_id: Option<String>,
    pub kind: RequestKind,
    pub purpose: Option<Purpose>,
    pub title: Option<String>,
    pub method: String,
    pub path: String,
    pub client: Option<String>,
    pub model: Option<String>,
    pub model_name: Option<String>,
    pub stream: bool,
    pub n_messages: usize,
    pub n_tools: usize,
    pub cwd: Option<String>,
    pub preview: String,
    pub response_preview: String,
    pub req_bytes: usize,
    pub fwd_bytes: usize,
    pub resp_bytes: usize,
    pub resp_truncated: bool,
    pub state: RecordState,
    pub status: Option<u16>,
    pub error: Option<String>,
    pub ttfb_ms: Option<u64>,
    pub ttft_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    pub usage: Option<Usage>,
    pub stop_reason: Option<String>,
    pub rewritten: bool,
    pub preset: Option<String>,
    pub applied_rules: Vec<String>,
    pub rewrite_warning: Option<String>,
    pub ultracode: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flags {
    pub capture: bool,
    pub rewrite: bool,
    pub ultracode: bool,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct FlagsChange {
    pub capture: Option<bool>,
    pub rewrite: Option<bool>,
    pub ultracode: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyState {
    Starting,
    Running,
    Failed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProxyStatus {
    pub state: ProxyState,
    pub listen: String,
    pub upstream: String,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LogEntry {
    pub seq: u64,
    pub ts: u64,
    pub level: LogLevel,
    pub message: String,
    pub request_id: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct StoreStats {
    pub count: usize,
    pub mem_bytes: usize,
    pub raw_bytes: usize,
    pub budget_bytes: usize,
    pub max_records: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Detail {
    pub summary: Summary,
    pub request_headers: Vec<(String, String)>,
    pub response_headers: Vec<(String, String)>,
    pub request: String,
    pub request_is_json: bool,
    pub prompts: Vec<PromptHead>,
    pub forwarded: Option<String>,
    pub forwarded_prompts: Vec<PromptHead>,
    pub response: Option<String>,
    pub response_is_json: bool,
    pub response_raw: Option<String>,
    pub response_events: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Request,
    Forwarded,
    Response,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
