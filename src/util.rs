use crate::rune_ast;
use crate::rune_ast::RuneDocument;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::LazyLock;

#[path = "yaml_util.rs"]
pub mod yaml;
#[path = "runtime_assets.rs"]
pub mod runtime_assets;

pub fn json_to_xml(value: &Value, root: &str) -> String {
    fn escape_xml(s: &str) -> String {
        s.replace("&", "&amp;")
            .replace("<", "&lt;")
            .replace(">", "&gt;")
            .replace("\"", "&quot;")
            .replace("'", "&apos;")
    }

    fn helper(value: &Value, root: &str, indent: usize) -> String {
        let indent_str = "  ".repeat(indent);
        let root = escape_xml(root);
        match value {
            Value::Object(map) => {
                let mut xml = format!("{}<{}>\n", indent_str, root);
                for (k, v) in map {
                    xml.push_str(&helper(v, k, indent + 1));
                }
                xml.push_str(&format!("{}</{}>\n", indent_str, root));
                xml
            }
            Value::Array(arr) => {
                let mut xml = String::new();
                for v in arr {
                    xml.push_str(&helper(v, &root, indent));
                }
                xml
            }
            Value::String(s) => format!("{}<{}>{}</{}>\n", indent_str, root, escape_xml(s), root),
            Value::Number(n) => format!("{}<{}>{}</{}>\n", indent_str, root, n, root),
            Value::Bool(b) => format!("{}<{}>{}</{}>\n", indent_str, root, b, root),
            Value::Null => format!("{}<{}/>\n", indent_str, root),
        }
    }
    helper(value, root, 0)
}

pub fn api_doc(doc: &RuneDocument) -> String {
    let routes = doc.get_sections("Route");
    let mut api_description = String::new();
    for route in routes {
        if let Some(path) = route.path.join("/").strip_prefix("Route/").and_then(|p| {
            p.strip_prefix(&format!(
                "{}/",
                route.path.get(1).map(|s| s.as_str()).unwrap_or("GET")
            ))
        }) {
            let method = route.path.get(1).map(|s| s.as_str()).unwrap_or("GET");
            let description = match route.kv.get("description") {
                Some(rune_ast::Value::String(d)) => d.clone(),
                _ => "".to_string(),
            };
            api_description.push_str(&format!("{} {}\n", method, path));
            if !description.is_empty() {
                api_description.push_str(&format!("  Description: {}\n", description));
            }
            api_description.push_str("\n");
        }
    }
    return api_description;
}

pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

use std::fmt;

impl fmt::Display for LogLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            LogLevel::Debug => "Debug",
            LogLevel::Info => "Info",
            LogLevel::Warn => "Warn",
            LogLevel::Error => "Error",
        };
        write!(f, "{}", s)
    }
}

static LOG_LEVEL: LazyLock<AtomicUsize> =
    LazyLock::new(|| AtomicUsize::new(log_level_to_usize(&LogLevel::Debug)));
static LOG_STDERR: AtomicBool = AtomicBool::new(false);

pub fn set_log_stderr() {
    LOG_STDERR.store(true, Ordering::Relaxed);
}

fn log_level_to_usize(level: &LogLevel) -> usize {
    match level {
        LogLevel::Debug => 0,
        LogLevel::Info => 1,
        LogLevel::Warn => 2,
        LogLevel::Error => 3,
    }
}

fn get_log_level() -> LogLevel {
    match LOG_LEVEL.load(Ordering::Relaxed) {
        0 => LogLevel::Debug,
        1 => LogLevel::Info,
        2 => LogLevel::Warn,
        3 => LogLevel::Error,
        _ => LogLevel::Info,
    }
}

pub fn set_log_level(level: LogLevel, silent: bool) {
    if !silent {
        println!("Setting log level to {}", level);
    }
    LOG_LEVEL.store(log_level_to_usize(&level), Ordering::Relaxed);
}

pub fn log(level: LogLevel, msg: &str) {
    if log_level_to_usize(&level) < log_level_to_usize(&get_log_level()) {
        return;
    }
    let prefix = match level {
        LogLevel::Debug => "[DEBUG]",
        LogLevel::Info => "[INFO]",
        LogLevel::Warn => "[WARN]",
        LogLevel::Error => "[ERROR]",
    };
    if LOG_STDERR.load(Ordering::Relaxed) {
        eprintln!("{} {}", prefix, msg);
    } else {
        println!("{} {}", prefix, msg);
    }
}

pub fn unescape_string(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => result.push('\n'),
                Some('r') => result.push('\r'),
                Some('t') => result.push('\t'),
                Some('\\') => result.push('\\'),
                Some('"') => result.push('"'),
                Some('\'') => result.push('\''),
                Some(next) => {
                    result.push('\\');
                    result.push(next);
                }
                None => result.push('\\'),
            }
        } else {
            result.push(c);
        }
    }
    result
}

pub(crate) fn find_assignment_equals(s: &str) -> Option<usize> {
    let mut in_quotes = false;
    let mut escaped = false;
    let bytes = s.as_bytes();
    for i in 0..bytes.len() {
        let c = bytes[i] as char;
        if escaped {
            escaped = false;
            continue;
        }
        if in_quotes && c == '\\' {
            escaped = true;
            continue;
        }
        if c == '"' {
            in_quotes = !in_quotes;
        }
        if !in_quotes && c == '=' {
            let prev = if i > 0 { bytes[i - 1] as char } else { '\0' };
            let next = if i + 1 < bytes.len() {
                bytes[i + 1] as char
            } else {
                '\0'
            };
            if prev != '='
                && next != '='
                && prev != '!'
                && next != '>'
                && prev != '<'
                && prev != '>'
            {
                return Some(i);
            }
        }
    }
    None
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
pub struct WalkEntry {
    path: std::path::PathBuf,
    file_type: std::fs::FileType,
    depth: usize,
}

#[cfg(not(target_arch = "wasm32"))]
impl WalkEntry {
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn into_path(self) -> std::path::PathBuf {
        self.path
    }

    pub fn file_type(&self) -> std::fs::FileType {
        self.file_type
    }

    pub fn depth(&self) -> usize {
        self.depth
    }

    pub fn file_name(&self) -> &std::ffi::OsStr {
        self.path
            .file_name()
            .unwrap_or_else(|| self.path.as_os_str())
    }
}

/// Recursively walk a directory tree without following symlinks.
#[cfg(not(target_arch = "wasm32"))]
pub fn walk_dir_filtered<F>(
    root: &std::path::Path,
    min_depth: usize,
    mut allow: F,
) -> Vec<std::io::Result<WalkEntry>>
where
    F: FnMut(&WalkEntry) -> bool,
{
    let mut out = Vec::new();
    let root_meta = match std::fs::symlink_metadata(root) {
        Ok(m) => m,
        Err(e) => {
            out.push(Err(e));
            return out;
        }
    };
    let root_entry = WalkEntry {
        path: root.to_path_buf(),
        file_type: root_meta.file_type(),
        depth: 0,
    };
    if !allow(&root_entry) {
        return out;
    }
    let root_is_dir = root_entry.file_type.is_dir();
    if min_depth == 0 {
        out.push(Ok(root_entry));
    }
    if !root_is_dir {
        return out;
    }
    let mut stack: Vec<(std::path::PathBuf, usize)> = vec![(root.to_path_buf(), 1)];
    while let Some((dir, depth)) = stack.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(e) => {
                out.push(Err(e));
                continue;
            }
        };
        let mut children = Vec::new();
        for item in entries {
            match item {
                Ok(de) => match de.file_type() {
                    Ok(ft) => {
                        let entry = WalkEntry {
                            path: de.path(),
                            file_type: ft,
                            depth,
                        };
                        if allow(&entry) {
                            children.push(entry);
                        }
                    }
                    Err(e) => out.push(Err(e)),
                },
                Err(e) => out.push(Err(e)),
            }
        }
        for entry in children {
            let is_dir = entry.file_type.is_dir();
            let path = entry.path.clone();
            if depth >= min_depth {
                out.push(Ok(entry));
            }
            if is_dir {
                stack.push((path, depth + 1));
            }
        }
    }
    out
}

#[cfg(not(target_arch = "wasm32"))]
pub fn walk_dir(root: &std::path::Path) -> Vec<std::io::Result<WalkEntry>> {
    walk_dir_filtered(root, 0, |_| true)
}

pub mod base64 {
    const STANDARD: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    const URL_SAFE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

    fn encode_with(input: &[u8], alphabet: &[u8; 64], pad: bool) -> String {
        let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
        for chunk in input.chunks(3) {
            let b0 = chunk[0] as u32;
            let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
            let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
            let triple = (b0 << 16) | (b1 << 8) | b2;
            out.push(alphabet[((triple >> 18) & 0x3f) as usize] as char);
            out.push(alphabet[((triple >> 12) & 0x3f) as usize] as char);
            if chunk.len() > 1 {
                out.push(alphabet[((triple >> 6) & 0x3f) as usize] as char);
            } else if pad {
                out.push('=');
            }
            if chunk.len() > 2 {
                out.push(alphabet[(triple & 0x3f) as usize] as char);
            } else if pad {
                out.push('=');
            }
        }
        out
    }

    fn decode_char(b: u8, url_safe: bool) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' if !url_safe => Some(62),
            b'/' if !url_safe => Some(63),
            b'-' if url_safe => Some(62),
            b'_' if url_safe => Some(63),
            _ => None,
        }
    }

    fn decode_with(input: &str, url_safe: bool, allow_pad: bool) -> Result<Vec<u8>, String> {
        let bytes = input.as_bytes();
        let trimmed = if allow_pad {
            let mut end = bytes.len();
            while end > 0 && bytes[end - 1] == b'=' {
                end -= 1;
            }
            let pad_len = bytes.len() - end;
            if pad_len > 2 || (pad_len > 0 && bytes.len() % 4 != 0) {
                return Err("Invalid base64 padding".to_string());
            }
            &bytes[..end]
        } else {
            if bytes.contains(&b'=') {
                return Err("Unexpected base64 padding".to_string());
            }
            bytes
        };

        if trimmed.len() % 4 == 1 {
            return Err("Invalid base64 length".to_string());
        }

        let mut out = Vec::with_capacity((trimmed.len() * 3) / 4);
        let mut idx = 0;
        while idx < trimmed.len() {
            let rem = trimmed.len() - idx;
            let v0 = decode_char(trimmed[idx], url_safe)
                .ok_or_else(|| format!("Invalid base64 byte at offset {idx}"))?
                as u32;
            let v1 = decode_char(trimmed[idx + 1], url_safe)
                .ok_or_else(|| format!("Invalid base64 byte at offset {}", idx + 1))?
                as u32;
            if rem == 2 {
                out.push(((v0 << 2) | (v1 >> 4)) as u8);
                break;
            }
            let v2 = decode_char(trimmed[idx + 2], url_safe)
                .ok_or_else(|| format!("Invalid base64 byte at offset {}", idx + 2))?
                as u32;
            if rem == 3 {
                out.push(((v0 << 2) | (v1 >> 4)) as u8);
                out.push((((v1 & 0x0f) << 4) | (v2 >> 2)) as u8);
                break;
            }
            let v3 = decode_char(trimmed[idx + 3], url_safe)
                .ok_or_else(|| format!("Invalid base64 byte at offset {}", idx + 3))?
                as u32;
            out.push(((v0 << 2) | (v1 >> 4)) as u8);
            out.push((((v1 & 0x0f) << 4) | (v2 >> 2)) as u8);
            out.push((((v2 & 0x03) << 6) | v3) as u8);
            idx += 4;
        }
        Ok(out)
    }

    pub fn encode_standard(input: impl AsRef<[u8]>) -> String {
        encode_with(input.as_ref(), STANDARD, true)
    }

    pub fn decode_standard(input: impl AsRef<str>) -> Result<Vec<u8>, String> {
        decode_with(input.as_ref(), false, true)
    }

    pub fn encode_url_safe_no_pad(input: impl AsRef<[u8]>) -> String {
        encode_with(input.as_ref(), URL_SAFE, false)
    }

    pub fn decode_url_safe_no_pad(input: impl AsRef<str>) -> Result<Vec<u8>, String> {
        decode_with(input.as_ref(), true, false)
    }
}

#[cfg(test)]
mod tests {
    use super::base64;

    #[test]
    fn base64_standard_rfc4648_vectors_and_errors() {
        for (plain, expected) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64::encode_standard(plain), expected);
            assert_eq!(base64::decode_standard(expected).unwrap(), plain.as_bytes());
        }
        assert!(base64::decode_standard("Zm9=").is_err() || base64::decode_standard("A").is_err());
        assert!(base64::decode_standard("@@@=").is_err());
        assert!(base64::decode_standard("Zg===").is_err());
    }

    #[test]
    fn base64_url_safe_no_pad_roundtrip() {
        let bytes = [0xfb, 0xff, 0xfe, 0x00, 0x01, 0x3f];
        let encoded = base64::encode_url_safe_no_pad(bytes);
        assert!(!encoded.contains('+'));
        assert!(!encoded.contains('/'));
        assert!(!encoded.contains('='));
        assert_eq!(base64::decode_url_safe_no_pad(&encoded).unwrap(), bytes);
        assert!(base64::decode_url_safe_no_pad("Zg==").is_err());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn walk_dir_filtered_prunes_directories_and_respects_min_depth() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("keep/sub")).unwrap();
        std::fs::create_dir_all(dir.path().join("skip/sub")).unwrap();
        std::fs::write(dir.path().join("keep/a.rune"), "").unwrap();
        std::fs::write(dir.path().join("keep/sub/b.rune"), "").unwrap();
        std::fs::write(dir.path().join("skip/sub/c.rune"), "").unwrap();

        let entries: Vec<_> = super::walk_dir_filtered(dir.path(), 1, |e| {
            e.depth() == 0 || e.file_name().to_str() != Some("skip")
        })
        .into_iter()
        .map(Result::unwrap)
        .filter(|e| e.file_type().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();

        assert_eq!(entries.len(), 2);
        assert!(entries.contains(&"a.rune".to_string()));
        assert!(entries.contains(&"b.rune".to_string()));
    }
}
