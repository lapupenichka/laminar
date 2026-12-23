use serde_json::{Map, Value, json};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SseEvent {
    pub event: Option<String>,
    pub data: String,
}

pub fn parse(text: &str) -> Vec<SseEvent> {
    let mut out = Vec::new();
    let mut event: Option<String> = None;
    let mut data = String::new();
    let mut has_data = false;

    let mut dispatch = |event: &mut Option<String>, data: &mut String, has_data: &mut bool| {
        if *has_data || event.is_some() {
            if data.ends_with('\n') {
                data.pop();
            }
            out.push(SseEvent {
                event: event.take(),
                data: std::mem::take(data),
            });
        }
        *has_data = false;
        data.clear();
    };

    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() {
            dispatch(&mut event, &mut data, &mut has_data);
            continue;
        }
        if line.starts_with(':') {
            continue;
        }
        let (field, value) = match line.find(':') {
            Some(i) => {
                let v = &line[i + 1..];
                (&line[..i], v.strip_prefix(' ').unwrap_or(v))
            }
            None => (line, ""),
        };
        match field {
            "event" => event = Some(value.to_string()),
            "data" => {
                data.push_str(value);
                data.push('\n');
                has_data = true;
            }
            _ => {}
        }
    }
    dispatch(&mut event, &mut data, &mut has_data);
    out
}

#[derive(Clone, Debug, Default)]
pub struct Assembled {
    pub message: Value,
    pub error: Option<String>,
    pub events: usize,
}

pub fn assemble(events: &[SseEvent]) -> Assembled {
    let mut out = Assembled {
        events: events.len(),
        ..Default::default()
    };
    let mut message: Map<String, Value> = Map::new();
    let mut blocks: Vec<Value> = Vec::new();
    let mut partial_json: Vec<Option<String>> = Vec::new();

    for ev in events {
        let Ok(data) = serde_json::from_str::<Value>(&ev.data) else {
            continue;
        };
        let kind = data
            .get("type")
            .and_then(Value::as_str)
            .or(ev.event.as_deref())
            .unwrap_or("");
        match kind {
            "message_start" => {
                if let Some(Value::Object(m)) = data.get("message") {
                    message = m.clone();
                    if let Some(Value::Array(c)) = m.get("content") {
                        blocks = c.clone();
                    }
                }
            }
            "content_block_start" => {
                let idx = index_of(&data);
                ensure_len(&mut blocks, &mut partial_json, idx);
                blocks[idx] = data.get("content_block").cloned().unwrap_or(Value::Null);
            }
            "content_block_delta" => {
                let idx = index_of(&data);
                ensure_len(&mut blocks, &mut partial_json, idx);
                let Some(delta) = data.get("delta") else {
                    continue;
                };
                let block = &mut blocks[idx];
                match delta.get("type").and_then(Value::as_str) {
                    Some("input_json_delta") => {
                        if let Some(p) = delta.get("partial_json").and_then(Value::as_str) {
                            partial_json[idx]
                                .get_or_insert_with(String::new)
                                .push_str(p);
                        }
                    }
                    Some("citations_delta") => {
                        if let (Some(c), Value::Object(b)) = (delta.get("citation"), block) {
                            match b.entry("citations").or_insert_with(|| json!([])) {
                                Value::Array(list) => list.push(c.clone()),
                                other => *other = json!([c.clone()]),
                            }
                        }
                    }
                    _ => {
                        for (key, piece) in delta.as_object().into_iter().flatten() {
                            if key != "type" {
                                append(block, key, piece);
                            }
                        }
                    }
                }
            }
            "content_block_stop" => {
                let idx = index_of(&data);
                if let Some(Some(raw)) = partial_json.get_mut(idx).map(Option::take)
                    && let Some(Value::Object(b)) = blocks.get_mut(idx)
                {
                    let input = if raw.trim().is_empty() {
                        json!({})
                    } else {
                        serde_json::from_str(&raw).unwrap_or(Value::String(raw))
                    };
                    b.insert("input".to_string(), input);
                }
            }
            "message_delta" => {
                for (key, news) in data.as_object().into_iter().flatten() {
                    match key.as_str() {
                        "type" => {}
                        "delta" => overlay(&mut message, news),
                        "usage" => {
                            let usage = message.entry("usage").or_insert_with(|| json!({}));
                            if let Value::Object(usage) = usage {
                                overlay(usage, news);
                            }
                        }
                        _ => {
                            message.insert(key.clone(), news.clone());
                        }
                    }
                }
            }
            "error" => {
                let e = data.get("error").unwrap_or(&data);
                out.error = Some(error_text(e));
            }
            _ => {}
        }
    }

    for (idx, raw) in partial_json.into_iter().enumerate() {
        if let (Some(raw), Some(Value::Object(b))) = (raw, blocks.get_mut(idx)) {
            b.insert(
                "input".to_string(),
                serde_json::from_str(&raw).unwrap_or(Value::String(raw)),
            );
        }
    }

    if message.is_empty() {
        message.insert("type".into(), json!("message"));
    }
    message.insert("content".into(), Value::Array(blocks));
    out.message = Value::Object(message);
    out
}

fn overlay(into: &mut Map<String, Value>, news: &Value) {
    for (key, value) in news.as_object().into_iter().flatten() {
        if !value.is_null() || !into.contains_key(key) {
            into.insert(key.clone(), value.clone());
        }
    }
}

pub fn error_text(e: &Value) -> String {
    let kind = e.get("type").and_then(Value::as_str).unwrap_or("error");
    match e.get("message").and_then(Value::as_str) {
        Some(m) => format!("{kind}: {m}"),
        None => kind.to_string(),
    }
}

fn index_of(data: &Value) -> usize {
    data.get("index")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(4096) as usize
}

fn ensure_len(blocks: &mut Vec<Value>, partial: &mut Vec<Option<String>>, idx: usize) {
    if blocks.len() <= idx {
        blocks.resize(idx + 1, Value::Null);
    }
    if partial.len() <= idx {
        partial.resize(idx + 1, None);
    }
}

fn append(block: &mut Value, key: &str, piece: &Value) {
    let Some(piece) = piece.as_str() else {
        return;
    };
    if !block.is_object() {
        *block = json!({});
    }
    if let Value::Object(b) = block {
        match b.get_mut(key) {
            Some(Value::String(s)) => s.push_str(piece),
            _ => {
                b.insert(key.to_string(), Value::String(piece.to_string()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STREAM: &str = concat!(
        "event: message_start\n",
        "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_1\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"claude-x\",\"content\":[],\"stop_reason\":null,\"usage\":{\"input_tokens\":12,\"cache_creation_input_tokens\":100,\"cache_read_input_tokens\":2000,\"output_tokens\":1,\"service_tier\":\"standard\"}}}\n\n",
        "event: ping\ndata: {\"type\": \"ping\"}\n\n",
        "event: content_block_start\r\n",
        "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"thinking\",\"thinking\":\"\",\"signature\":\"\"}}\r\n\r\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"Let me \"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"think.\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"signature_delta\",\"signature\":\"sig==\"}}\n\n",
        "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
        "event: content_block_start\n",
        "data: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hello\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\" world\"}}\n\n",
        "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":1}\n\n",
        "event: content_block_start\n",
        "data: {\"type\":\"content_block_start\",\"index\":2,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_1\",\"name\":\"Bash\",\"input\":{}}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"command\\\": \\\"l\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"s -la\\\"}\"}}\n\n",
        "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":2}\n\n",
        "event: message_delta\n",
        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\",\"stop_sequence\":null,\"container\":{\"id\":\"c1\"}},\"usage\":{\"input_tokens\":null,\"output_tokens\":42},\"context_management\":{\"applied_edits\":[]}}\n\n",
        "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
    );

    #[test]
    fn parses_events_with_mixed_line_endings() {
        let evs = parse(STREAM);
        assert_eq!(evs.len(), 17);
        assert_eq!(evs[0].event.as_deref(), Some("message_start"));
        assert_eq!(evs[2].event.as_deref(), Some("content_block_start"));
        assert!(evs[2].data.starts_with('{'));
    }

    #[test]
    fn multi_line_data_is_joined_and_comments_skipped() {
        let evs = parse(": keep-alive\ndata: a\ndata: b\n\ndata:c\n\n");
        assert_eq!(evs.len(), 2);
        assert_eq!(evs[0].data, "a\nb");
        assert_eq!(evs[1].data, "c");
    }

    #[test]
    fn assembles_thinking_text_and_tool_use() {
        let m = assemble(&parse(STREAM)).message;
        assert_eq!(m["id"], "msg_1");
        assert_eq!(m["content"][0]["thinking"], "Let me think.");
        assert_eq!(m["content"][0]["signature"], "sig==");
        assert_eq!(m["content"][1]["text"], "Hello world");
        assert_eq!(m["content"][2]["name"], "Bash");
        assert_eq!(m["content"][2]["input"]["command"], "ls -la");
    }

    #[test]
    fn what_comes_at_the_end_is_added_to_the_message() {
        let m = assemble(&parse(STREAM)).message;
        assert_eq!(m["stop_reason"], "tool_use");
        assert_eq!(m["stop_sequence"], Value::Null);
        assert_eq!(m["container"]["id"], "c1");
        assert_eq!(m["context_management"]["applied_edits"], json!([]));
        assert_eq!(
            m["usage"],
            json!({
                "input_tokens": 12,
                "cache_creation_input_tokens": 100,
                "cache_read_input_tokens": 2000,
                "output_tokens": 42,
                "service_tier": "standard"
            })
        );
        assert!(m.get("delta").is_none() && m["type"] == "message");
    }

    #[test]
    fn error_event_is_reported() {
        let s = "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n";
        let a = assemble(&parse(s));
        assert_eq!(a.error.as_deref(), Some("overloaded_error: Overloaded"));
    }

    #[test]
    fn truncated_stream_keeps_partial_content() {
        let cut = STREAM
            .find("event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":1}")
            .unwrap();
        let a = assemble(&parse(&STREAM[..cut]));
        assert_eq!(a.message["content"][1]["text"], "Hello world");
    }

    #[test]
    fn huge_index_does_not_explode() {
        let s = "data: {\"type\":\"content_block_start\",\"index\":999999999,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n";
        let a = assemble(&parse(s));
        assert!(a.message["content"].as_array().unwrap().len() <= 4097);
    }
}
