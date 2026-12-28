//! Lightweight YAML 1.2 subset parser and emitter over `serde_json::Value`.

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Number, Value};

pub fn from_str<T: DeserializeOwned>(input: &str) -> Result<T, String> {
    let value = parse_value(input)?;
    serde_json::from_value(value).map_err(|e| e.to_string())
}

pub fn to_string<T: Serialize>(value: &T) -> Result<String, String> {
    let json = serde_json::to_value(value).map_err(|e| e.to_string())?;
    let mut out = String::new();
    emit_value(&json, 0, &mut out);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

pub fn parse_value(input: &str) -> Result<Value, String> {
    let lines: Vec<Line<'_>> = input
        .lines()
        .enumerate()
        .filter_map(|(idx, raw)| {
            let trimmed_end = raw.trim_end_matches([' ', '\t', '\r']);
            let indent = trimmed_end.bytes().take_while(|&b| b == b' ').count();
            let content = &trimmed_end[indent..];
            if content.is_empty() || content.starts_with('#') {
                return None;
            }
            if content == "---" || content == "..." {
                return None;
            }
            Some(Line {
                num: idx + 1,
                indent,
                content,
            })
        })
        .collect();

    if lines.is_empty() {
        return Ok(Value::Null);
    }

    let mut pos = 0;
    let val = parse_node(&lines, &mut pos, lines[0].indent)?;
    Ok(val)
}

#[derive(Clone, Copy)]
struct Line<'a> {
    num: usize,
    indent: usize,
    content: &'a str,
}

fn parse_node(lines: &[Line<'_>], pos: &mut usize, min_indent: usize) -> Result<Value, String> {
    if *pos >= lines.len() {
        return Ok(Value::Null);
    }
    let line = lines[*pos];
    if is_seq_item(line.content) {
        parse_sequence(lines, pos, line.indent)
    } else if split_mapping_entry(line.content).is_some() {
        parse_mapping(lines, pos, line.indent)
    } else {
        *pos += 1;
        let _ = min_indent;
        parse_scalar_or_flow(line.content)
    }
}

fn is_seq_item(s: &str) -> bool {
    s == "-" || s.starts_with("- ")
}

fn parse_sequence(lines: &[Line<'_>], pos: &mut usize, indent: usize) -> Result<Value, String> {
    let mut items = Vec::new();
    while *pos < lines.len() {
        let line = lines[*pos];
        if line.indent < indent {
            break;
        }
        if line.indent > indent || !is_seq_item(line.content) {
            break;
        }
        let rest = line.content.strip_prefix('-').unwrap().trim_start();
        *pos += 1;
        if rest.is_empty() {
            if *pos < lines.len() && lines[*pos].indent > indent {
                let child_indent = lines[*pos].indent;
                items.push(parse_node(lines, pos, child_indent)?);
            } else {
                items.push(Value::Null);
            }
        } else if let Some((k, v)) = split_mapping_entry(rest) {
            // Inline mapping started on the `- ` line (e.g. `- id: foo\n  path: bar`).
            let item_indent = indent + 2;
            let mut map = Map::new();
            let val = parse_mapping_value(v, lines, pos, item_indent)?;
            map.insert(k, val);
            // Continue reading sibling keys at >= item_indent.
            if *pos < lines.len() && lines[*pos].indent >= item_indent {
                let map_indent = lines[*pos].indent;
                if split_mapping_entry(lines[*pos].content).is_some() {
                    if let Value::Object(more) = parse_mapping(lines, pos, map_indent)? {
                        for (mk, mv) in more {
                            map.insert(mk, mv);
                        }
                    }
                }
            }
            items.push(Value::Object(map));
        } else if is_block_scalar_header(rest) {
            items.push(Value::String(parse_block_scalar(rest, lines, pos, indent)));
        } else {
            items.push(parse_scalar_or_flow(rest)?);
        }
    }
    Ok(Value::Array(items))
}

fn parse_mapping(lines: &[Line<'_>], pos: &mut usize, indent: usize) -> Result<Value, String> {
    let mut map = Map::new();
    while *pos < lines.len() {
        let line = lines[*pos];
        if line.indent < indent {
            break;
        }
        if line.indent > indent {
            return Err(format!(
                "unexpected indentation on line {}",
                line.num
            ));
        }
        if is_seq_item(line.content) {
            break;
        }
        let Some((key, raw_val)) = split_mapping_entry(line.content) else {
            return Err(format!("expected mapping entry on line {}", line.num));
        };
        *pos += 1;
        let val = parse_mapping_value(raw_val, lines, pos, indent)?;
        map.insert(key, val);
    }
    Ok(Value::Object(map))
}

fn parse_mapping_value(
    raw_val: &str,
    lines: &[Line<'_>],
    pos: &mut usize,
    parent_indent: usize,
) -> Result<Value, String> {
    let val = strip_inline_comment(raw_val).trim();
    if val.is_empty() {
        if *pos < lines.len() {
            let next = lines[*pos];
            if next.indent > parent_indent
                || (next.indent == parent_indent && is_seq_item(next.content))
            {
                return parse_node(lines, pos, next.indent);
            }
        }
        Ok(Value::Null)
    } else if is_block_scalar_header(val) {
        Ok(Value::String(parse_block_scalar(val, lines, pos, parent_indent)))
    } else {
        parse_scalar_or_flow(val)
    }
}

fn is_block_scalar_header(s: &str) -> bool {
    matches!(s, "|" | "|-" | "|+" | ">" | ">-" | ">+")
}

fn parse_block_scalar(
    header: &str,
    lines: &[Line<'_>],
    pos: &mut usize,
    parent_indent: usize,
) -> String {
    let folded = header.starts_with('>');
    let chomp_strip = header.ends_with('-');
    let mut collected = Vec::new();
    let mut block_indent: Option<usize> = None;

    while *pos < lines.len() {
        let line = lines[*pos];
        if line.indent <= parent_indent {
            break;
        }
        let base = *block_indent.get_or_insert(line.indent);
        let extra = line.indent.saturating_sub(base);
        let mut text = " ".repeat(extra);
        text.push_str(line.content);
        collected.push(text);
        *pos += 1;
    }

    let mut out = if folded {
        collected.join(" ")
    } else {
        collected.join("\n")
    };
    if !chomp_strip && !out.is_empty() {
        out.push('\n');
    }
    out
}

fn split_mapping_entry(line: &str) -> Option<(String, &str)> {
    let bytes = line.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    if bytes[0] == b'"' || bytes[0] == b'\'' {
        let quote = bytes[0];
        let mut i = 1;
        while i < bytes.len() {
            if quote == b'"' && bytes[i] == b'\\' {
                i += 2;
                continue;
            }
            if bytes[i] == quote {
                let after = line[i + 1..].trim_start();
                if let Some(rest) = after.strip_prefix(':') {
                    if rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t') {
                        let key = unquote_scalar(&line[..=i]).ok()?;
                        return Some((key, rest.trim_start()));
                    }
                }
                return None;
            }
            i += 1;
        }
        return None;
    }

    // Unquoted key: scan for `:` followed by end-of-line or whitespace, outside flow brackets.
    let mut depth = 0i32;
    for (idx, b) in bytes.iter().enumerate() {
        match b {
            b'[' | b'{' => depth += 1,
            b']' | b'}' => depth -= 1,
            b':' if depth == 0 => {
                let next = bytes.get(idx + 1).copied();
                if next.is_none() || next == Some(b' ') || next == Some(b'\t') {
                    let key = line[..idx].trim();
                    if key.is_empty() {
                        return None;
                    }
                    let rest = line[idx + 1..].trim_start();
                    return Some((key.to_string(), rest));
                }
            }
            _ => {}
        }
    }
    None
}

fn strip_inline_comment(s: &str) -> &str {
    let bytes = s.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (i, &b) in bytes.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double {
            if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if b == b'\'' {
                in_single = false;
            }
            continue;
        }
        match b {
            b'"' => in_double = true,
            b'\'' => in_single = true,
            b'#' if i == 0 || bytes[i - 1].is_ascii_whitespace() => return &s[..i],
            _ => {}
        }
    }
    s
}

fn parse_scalar_or_flow(raw: &str) -> Result<Value, String> {
    let s = strip_inline_comment(raw).trim();
    if s.is_empty() {
        return Ok(Value::Null);
    }
    if s.starts_with('[') && s.ends_with(']') {
        let inner = s[1..s.len() - 1].trim();
        if inner.is_empty() {
            return Ok(Value::Array(Vec::new()));
        }
        let mut out = Vec::new();
        for item in split_flow_items(inner)? {
            out.push(parse_scalar_or_flow(item)?);
        }
        return Ok(Value::Array(out));
    }
    if s.starts_with('{') && s.ends_with('}') {
        let inner = s[1..s.len() - 1].trim();
        if inner.is_empty() {
            return Ok(Value::Object(Map::new()));
        }
        let mut map = Map::new();
        for item in split_flow_items(inner)? {
            let (k, v) = split_mapping_entry(item.trim())
                .ok_or_else(|| format!("invalid flow mapping entry `{item}`"))?;
            map.insert(k, parse_scalar_or_flow(v)?);
        }
        return Ok(Value::Object(map));
    }
    if (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
        || (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2)
    {
        return Ok(Value::String(unquote_scalar(s)?));
    }
    match s {
        "null" | "Null" | "NULL" | "~" => Ok(Value::Null),
        "true" | "True" | "TRUE" => Ok(Value::Bool(true)),
        "false" | "False" | "FALSE" => Ok(Value::Bool(false)),
        _ => {
            if let Ok(i) = s.parse::<i64>() {
                return Ok(Value::Number(Number::from(i)));
            }
            if let Ok(u) = s.parse::<u64>() {
                return Ok(Value::Number(Number::from(u)));
            }
            if let Ok(f) = s.parse::<f64>() {
                if f.is_finite() {
                    if let Some(n) = Number::from_f64(f) {
                        return Ok(Value::Number(n));
                    }
                }
            }
            Ok(Value::String(s.to_string()))
        }
    }
}

fn split_flow_items(s: &str) -> Result<Vec<&str>, String> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut depth = 0i32;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (i, b) in s.bytes().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double {
            if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if b == b'\'' {
                in_single = false;
            }
            continue;
        }
        match b {
            b'"' => in_double = true,
            b'\'' => in_single = true,
            b'[' | b'{' => depth += 1,
            b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                parts.push(s[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    if depth != 0 || in_single || in_double {
        return Err(format!("unterminated flow collection `{s}`"));
    }
    let tail = s[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    Ok(parts)
}

fn unquote_scalar(s: &str) -> Result<String, String> {
    if let Some(inner) = s.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')) {
        return Ok(inner.replace("''", "'"));
    }
    if let Some(inner) = s.strip_prefix('"').and_then(|x| x.strip_suffix('"')) {
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('/') => out.push('/'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => return Err("unterminated escape in YAML string".to_string()),
                }
            } else {
                out.push(c);
            }
        }
        return Ok(out);
    }
    Ok(s.to_string())
}

fn emit_value(value: &Value, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => emit_string(s, out),
        Value::Array(arr) => {
            if arr.is_empty() {
                out.push_str("[]");
                return;
            }
            for (idx, item) in arr.iter().enumerate() {
                if idx > 0 {
                    out.push('\n');
                    out.push_str(&pad);
                }
                match item {
                    Value::Object(map) if !map.is_empty() => {
                        out.push_str("- ");
                        emit_map_entries(map, indent + 2, true, out);
                    }
                    Value::Array(nested) if !nested.is_empty() => {
                        out.push_str("-\n");
                        out.push_str(&" ".repeat(indent + 2));
                        emit_value(item, indent + 2, out);
                    }
                    _ => {
                        out.push_str("- ");
                        emit_value(item, indent + 2, out);
                    }
                }
            }
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            emit_map_entries(map, indent, false, out);
        }
    }
}

fn emit_map_entries(map: &Map<String, Value>, indent: usize, first_inline: bool, out: &mut String) {
    let pad = " ".repeat(indent);
    for (idx, (k, v)) in map.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
            out.push_str(&pad);
        } else if !first_inline {
            // caller already positioned at indent
        }
        emit_key(k, out);
        match v {
            Value::Object(m) if !m.is_empty() => {
                out.push_str(":\n");
                out.push_str(&" ".repeat(indent + 2));
                emit_value(v, indent + 2, out);
            }
            Value::Array(a) if !a.is_empty() => {
                out.push_str(":\n");
                out.push_str(&" ".repeat(indent + 2));
                emit_value(v, indent + 2, out);
            }
            _ => {
                out.push_str(": ");
                emit_value(v, indent + 2, out);
            }
        }
    }
}

fn needs_quoting(s: &str) -> bool {
    if s.is_empty()
        || s.starts_with([' ', '\t', '-', '?', ':', ',', '[', ']', '{', '}', '#', '&', '*', '!', '|', '>', '\'', '"', '%', '@', '`'])
        || s.ends_with([' ', '\t', ':'])
        || s.contains(": ")
        || s.contains(" #")
        || s.contains(['\n', '\r', '\t'])
    {
        return true;
    }
    matches!(
        s,
        "null" | "Null" | "NULL" | "~" | "true" | "True" | "TRUE" | "false" | "False" | "FALSE"
    ) || s.parse::<i64>().is_ok()
        || s.parse::<f64>().is_ok()
}

fn emit_key(k: &str, out: &mut String) {
    if needs_quoting(k) || k.contains(':') {
        emit_quoted(k, out);
    } else {
        out.push_str(k);
    }
}

fn emit_string(s: &str, out: &mut String) {
    if needs_quoting(s) {
        emit_quoted(s, out);
    } else {
        out.push_str(s);
    }
}

fn emit_quoted(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn yaml_parses_nested_mappings_sequences_flow_and_block_scalars() {
        let doc = r#"
---
version: 1
enabled: true
ratio: 0.5
empty: null
tags: [ai, human]
meta: {owner: "team: core", count: 3}
note: |-
  line one
  line two
pages:
  - id: intro
    title: "Hello: World"
    sources:
      - a.rs
      - b.rs # inline comment
  - id: guide
    title: 'It''s fine'
"#;
        let val = parse_value(doc).unwrap();
        assert_eq!(val["version"], json!(1));
        assert_eq!(val["enabled"], json!(true));
        assert_eq!(val["ratio"], json!(0.5));
        assert_eq!(val["empty"], json!(null));
        assert_eq!(val["tags"], json!(["ai", "human"]));
        assert_eq!(val["meta"]["owner"], json!("team: core"));
        assert_eq!(val["meta"]["count"], json!(3));
        assert_eq!(val["note"], json!("line one\nline two"));
        assert_eq!(val["pages"][0]["id"], json!("intro"));
        assert_eq!(val["pages"][0]["title"], json!("Hello: World"));
        assert_eq!(val["pages"][0]["sources"], json!(["a.rs", "b.rs"]));
        assert_eq!(val["pages"][1]["title"], json!("It's fine"));
    }

    #[test]
    fn yaml_roundtrips_emitted_json_value() {
        let original = json!({
            "name": "vectrune",
            "port": 8080,
            "bool_str": "true",
            "colon": "a: b",
            "items": [
                {"id": 1, "label": "first"},
                {"id": 2, "label": "second"}
            ]
        });
        let emitted = to_string(&original).unwrap();
        let reparsed = parse_value(&emitted).unwrap();
        assert_eq!(reparsed, original);
    }
}
