use serde_json::Value;

pub(crate) fn role(m: &Value) -> Option<&str> {
    m.get("role").and_then(Value::as_str)
}

pub(crate) fn block_type(b: &Value) -> Option<&str> {
    b.get("type").and_then(Value::as_str)
}

pub(crate) fn text_blocks(content: &Value) -> Vec<(usize, &str, Option<&Value>)> {
    match content {
        Value::String(s) => vec![(0, s.as_str(), None)],
        Value::Array(blocks) => blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| block_type(b) == Some("text"))
            .filter_map(|(i, b)| Some((i, b.get("text")?.as_str()?, Some(b))))
            .collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn texts_of(content: Option<&Value>) -> Vec<&str> {
    let blocks = content.map(text_blocks).unwrap_or_default();
    blocks.into_iter().map(|(_, text, _)| text).collect()
}
