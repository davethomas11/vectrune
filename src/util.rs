use crate::rune_ast;
use crate::rune_ast::RuneDocument;
use once_cell::sync::Lazy;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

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

static LOG_LEVEL: Lazy<AtomicUsize> =
    Lazy::new(|| AtomicUsize::new(log_level_to_usize(&LogLevel::Debug)));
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
