use serde::Serialize;

use crate::config::{Config, RuleError};
use crate::types::{Flags, LogEntry, ProxyStatus, StoreStats, Summary};

#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    RecordUpsert {
        seq: u64,
        record: Summary,
        stats: StoreStats,
    },
    RecordsRemoved {
        seq: u64,
        ids: Vec<u64>,
        stats: StoreStats,
    },
    RecordsCleared {
        seq: u64,
        stats: StoreStats,
    },
    Log {
        entry: LogEntry,
    },
    Status {
        status: ProxyStatus,
    },
    Flags {
        flags: Flags,
    },
    Config {
        rev: u64,
        config: Config,
        rule_errors: Vec<RuleError>,
        by: String,
    },
}

pub trait EventSink: Send + Sync + 'static {
    fn emit(&self, event: Event);
}

pub struct NullSink;

impl EventSink for NullSink {
    fn emit(&self, _event: Event) {}
}
