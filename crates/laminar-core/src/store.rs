use std::collections::VecDeque;
use std::io::{Read, Write};
use std::sync::Arc;

use bytes::Bytes;
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;

use crate::types::{StoreStats, Summary};

const PACK_THRESHOLD: usize = 4096;

#[derive(Clone)]
pub struct Blob {
    data: Arc<[u8]>,
    raw_len: usize,
}

impl Blob {
    fn pack(raw: &[u8]) -> Self {
        let mut enc =
            DeflateEncoder::new(Vec::with_capacity(raw.len() / 4 + 64), Compression::fast());
        let _ = enc.write_all(raw);
        let data = enc.finish().unwrap_or_default();
        Self {
            data: Arc::from(data),
            raw_len: raw.len(),
        }
    }

    fn unpack(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.raw_len);
        let _ = DeflateDecoder::new(&self.data[..]).read_to_end(&mut out);
        out
    }
}

#[derive(Clone)]
pub enum Body {
    Raw(Bytes),
    Packed(Blob),
}

impl Body {
    pub fn packed(raw: Bytes) -> Self {
        if raw.len() < PACK_THRESHOLD {
            Self::Raw(raw)
        } else {
            Self::Packed(Blob::pack(&raw))
        }
    }

    pub fn bytes(&self) -> Bytes {
        match self {
            Body::Raw(b) => b.clone(),
            Body::Packed(p) => Bytes::from(p.unpack()),
        }
    }

    fn mem(&self) -> usize {
        match self {
            Body::Raw(b) => b.len(),
            Body::Packed(p) => p.data.len(),
        }
    }

    fn raw_len(&self) -> usize {
        match self {
            Body::Raw(b) => b.len(),
            Body::Packed(p) => p.raw_len,
        }
    }
}

#[derive(Clone)]
pub struct Record {
    pub summary: Summary,
    pub request_headers: Vec<(String, String)>,
    pub response_headers: Vec<(String, String)>,
    pub original: Body,
    pub forwarded: Option<Body>,
    pub response: Option<Body>,
    pub response_is_sse: bool,
}

impl Record {
    pub fn sent(&self) -> &Body {
        self.forwarded.as_ref().unwrap_or(&self.original)
    }

    fn bodies(&self) -> impl Iterator<Item = &Body> {
        std::iter::once(&self.original)
            .chain(self.forwarded.as_ref())
            .chain(self.response.as_ref())
    }

    fn mem(&self) -> usize {
        self.bodies().map(Body::mem).sum()
    }

    fn raw(&self) -> usize {
        self.bodies().map(Body::raw_len).sum()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Original,
    Forwarded,
    Response,
}

pub struct Store {
    recs: VecDeque<Record>,
    max_records: usize,
    budget: usize,
    mem: usize,
    raw: usize,
}

impl Store {
    pub fn new(max_records: usize, budget_bytes: usize) -> Self {
        Self {
            recs: VecDeque::new(),
            max_records: max_records.max(1),
            budget: budget_bytes,
            mem: 0,
            raw: 0,
        }
    }

    fn position(&self, id: u64) -> Option<usize> {
        self.recs.binary_search_by_key(&id, |r| r.summary.id).ok()
    }

    pub fn insert(&mut self, rec: Record) -> Vec<u64> {
        self.mem += rec.mem();
        self.raw += rec.raw();
        let at = self.recs.partition_point(|r| r.summary.id < rec.summary.id);
        self.recs.insert(at, rec);
        self.enforce()
    }

    pub fn get(&self, id: u64) -> Option<&Record> {
        self.position(id).map(|i| &self.recs[i])
    }

    pub fn summary_mut(&mut self, id: u64) -> Option<&mut Summary> {
        let i = self.position(id)?;
        Some(&mut self.recs[i].summary)
    }

    pub fn set_head(&mut self, id: u64, headers: Vec<(String, String)>, is_sse: bool) {
        if let Some(i) = self.position(id) {
            self.recs[i].response_headers = headers;
            self.recs[i].response_is_sse = is_sse;
        }
    }

    pub fn set_body(&mut self, id: u64, slot: Slot, body: Body) -> Vec<u64> {
        let Some(i) = self.position(id) else {
            return Vec::new();
        };
        let r = &mut self.recs[i];
        let target = match slot {
            Slot::Original => Some(&mut r.original),
            Slot::Forwarded => r.forwarded.as_mut(),
            Slot::Response => Some(r.response.get_or_insert(Body::Raw(Bytes::new()))),
        };
        let Some(target) = target else {
            return Vec::new();
        };
        self.mem = self.mem - target.mem() + body.mem();
        self.raw = self.raw - target.raw_len() + body.raw_len();
        *target = body;
        self.enforce()
    }

    pub fn summaries(&self) -> Vec<Summary> {
        self.recs.iter().map(|r| r.summary.clone()).collect()
    }

    pub fn clear(&mut self) {
        self.recs.clear();
        self.mem = 0;
        self.raw = 0;
    }

    pub fn set_limits(&mut self, max_records: Option<usize>, budget: Option<usize>) -> Vec<u64> {
        self.max_records = max_records.unwrap_or(self.max_records).max(1);
        self.budget = budget.unwrap_or(self.budget);
        self.enforce()
    }

    fn enforce(&mut self) -> Vec<u64> {
        let mut evicted = Vec::new();
        while self.recs.len() > self.max_records || (self.mem > self.budget && self.recs.len() > 1)
        {
            let Some(r) = self.recs.pop_front() else {
                break;
            };
            self.mem -= r.mem();
            self.raw -= r.raw();
            evicted.push(r.summary.id);
        }
        evicted
    }

    pub fn stats(&self) -> StoreStats {
        StoreStats {
            count: self.recs.len(),
            mem_bytes: self.mem,
            raw_bytes: self.raw,
            budget_bytes: self.budget,
            max_records: self.max_records,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{RecordState, RequestKind};

    fn summary(id: u64) -> Summary {
        Summary {
            id,
            rev: 0,
            started_at: 0,
            session_id: None,
            agent_id: None,
            kind: RequestKind::Messages,
            purpose: None,
            title: None,
            method: "POST".into(),
            path: "/v1/messages".into(),
            client: None,
            model: None,
            model_name: None,
            stream: false,
            n_messages: 0,
            n_tools: 0,
            cwd: None,
            preview: String::new(),
            response_preview: String::new(),
            req_bytes: 0,
            fwd_bytes: 0,
            resp_bytes: 0,
            resp_truncated: false,
            state: RecordState::Pending,
            status: None,
            error: None,
            ttfb_ms: None,
            ttft_ms: None,
            duration_ms: None,
            usage: None,
            stop_reason: None,
            rewritten: false,
            preset: None,
            applied_rules: vec![],
            rewrite_warning: None,
            ultracode: false,
        }
    }

    fn record(id: u64, body: &[u8]) -> Record {
        Record {
            summary: summary(id),
            request_headers: vec![],
            response_headers: vec![],
            original: Body::Raw(Bytes::copy_from_slice(body)),
            forwarded: None,
            response: None,
            response_is_sse: false,
        }
    }

    #[test]
    fn blob_round_trips_and_compresses_json() {
        let json = br#"{"role":"user","content":"hello hello hello"}"#.repeat(500);
        let blob = Blob::pack(&json);
        assert!(
            blob.data.len() * 5 < json.len(),
            "JSON should compress well"
        );
        assert_eq!(blob.unpack(), json);
    }

    #[test]
    fn inserts_out_of_order_stay_sorted() {
        let mut s = Store::new(10, usize::MAX);
        for id in [2, 1, 3] {
            s.insert(record(id, b"x"));
        }
        let ids: Vec<u64> = s.summaries().iter().map(|x| x.id).collect();
        assert_eq!(ids, vec![1, 2, 3]);
        assert!(s.get(2).is_some());
    }

    #[test]
    fn evicts_oldest_by_count() {
        let mut s = Store::new(2, usize::MAX);
        assert!(s.insert(record(1, b"a")).is_empty());
        assert!(s.insert(record(2, b"b")).is_empty());
        assert_eq!(s.insert(record(3, b"c")), vec![1]);
        assert_eq!(s.stats().count, 2);
    }

    #[test]
    fn evicts_by_memory_but_keeps_newest() {
        let mut s = Store::new(100, 10);
        s.insert(record(1, &[0u8; 8]));
        assert_eq!(s.insert(record(2, &[0u8; 8])), vec![1]);
        assert_eq!(s.insert(record(3, &[0u8; 64])), vec![2]);
        assert_eq!(
            s.stats().count,
            1,
            "an oversized newest record is still kept"
        );
        assert_eq!(s.stats().mem_bytes, 64);
    }

    #[test]
    fn packing_bodies_updates_accounting() {
        let mut s = Store::new(10, usize::MAX);
        let big = b"abcabcabc".repeat(1000);
        s.insert(record(1, &big));
        assert_eq!(s.stats().mem_bytes, big.len());
        s.set_body(1, Slot::Original, Body::Packed(Blob::pack(&big)));
        let st = s.stats();
        assert!(st.mem_bytes < big.len() / 10);
        assert_eq!(st.raw_bytes, big.len());
        assert_eq!(s.get(1).unwrap().original.bytes().as_ref(), &big[..]);
        s.set_body(1, Slot::Response, Body::Raw(Bytes::from_static(b"resp")));
        assert_eq!(s.stats().raw_bytes, big.len() + 4);
    }
}
