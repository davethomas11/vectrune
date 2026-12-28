use crate::builtins::path_utils::{candidate_paths, resolve_write_path};
use crate::builtins::{BuiltinResult, Context, LAST_EXEC_RESULT};
use crate::core::AppState;
use crate::util::{log, LogLevel};
use serde_json::Value as JsonValue;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};

fn parse_csv(input: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut chars = input.chars().peekable();
    let mut in_quotes = false;

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else {
            match c {
                '"' if field.is_empty() => in_quotes = true,
                ',' => {
                    row.push(std::mem::take(&mut field));
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                other => field.push(other),
            }
        }
    }

    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }

    rows
}

fn write_csv_record<W: Write, S: AsRef<str>>(writer: &mut W, fields: &[S]) -> io::Result<()> {
    for (idx, raw) in fields.iter().enumerate() {
        if idx > 0 {
            writer.write_all(b",")?;
        }
        let s = raw.as_ref();
        if s.contains([',', '"', '\n', '\r']) {
            writer.write_all(b"\"")?;
            for ch in s.chars() {
                if ch == '"' {
                    writer.write_all(b"\"\"")?;
                } else {
                    write!(writer, "{ch}")?;
                }
            }
            writer.write_all(b"\"")?;
        } else {
            writer.write_all(s.as_bytes())?;
        }
    }
    writer.write_all(b"\n")
}

pub fn builtin_csv_read(
    args: &[String],
    context: &mut Context,
    assign_to: Option<&str>,
    app_state: &AppState,
) -> BuiltinResult {
    if args.is_empty() {
        log(LogLevel::Error, "csv.read: missing filename");
        return BuiltinResult::Error("missing filename".to_string());
    }
    let filename = &args[0];
    let mut errors = Vec::new();
    let mut contents_opt = None;

    for path in candidate_paths(filename, &app_state.path) {
        match std::fs::read_to_string(&path) {
            Ok(contents) => {
                contents_opt = Some(contents);
                break;
            }
            Err(e) => errors.push(format!("{} ({})", path.display(), e)),
        }
    }

    let contents = match contents_opt {
        Some(c) => c,
        None => {
            log(
                LogLevel::Warn,
                &format!(
                    "csv.read: unable to open {} via any candidate -> {}",
                    filename,
                    errors.join(", ")
                ),
            );
            if let Some(var_name) = assign_to {
                context.insert(var_name.to_string(), JsonValue::Array(Vec::new()));
            }
            return BuiltinResult::Ok;
        }
    };

    let rows = parse_csv(&contents);
    let mut records = Vec::new();
    if let Some((headers, data_rows)) = rows.split_first() {
        for row in data_rows {
            if row.len() != headers.len() {
                log(
                    LogLevel::Warn,
                    &format!(
                        "csv.read: record length {} does not match header length {}",
                        row.len(),
                        headers.len()
                    ),
                );
                continue;
            }
            let rec: HashMap<String, String> = headers
                .iter()
                .cloned()
                .zip(row.iter().cloned())
                .collect();
            records.push(JsonValue::Object(
                rec.into_iter()
                    .map(|(k, v)| (k, JsonValue::String(v)))
                    .collect(),
            ));
        }
    }

    if let Some(var_name) = assign_to {
        context.insert(var_name.to_string(), JsonValue::Array(records.clone()));
    }
    context.insert(
        LAST_EXEC_RESULT.to_string(),
        JsonValue::Array(records.clone()),
    );
    BuiltinResult::Ok
}

pub fn builtin_csv_write(
    args: &[String],
    ctx: &mut Context,
    app_state: &AppState,
) -> BuiltinResult {
    if args.len() < 2 {
        log(LogLevel::Error, "csv.write: missing filename");
        return BuiltinResult::Ok;
    }
    let filename = &args[0];
    let var = &args[1];
    let arr = match ctx.get(var) {
        Some(JsonValue::Array(arr)) => arr,
        _ => {
            log(
                LogLevel::Error,
                "csv.write: variable not found or not array",
            );
            return BuiltinResult::Error("variable not found or not array".to_string());
        }
    };

    let target_path = resolve_write_path(filename, &app_state.path);
    let mut wtr = match File::create(&target_path) {
        Ok(w) => io::BufWriter::new(w),
        Err(e) => {
            log(LogLevel::Error, "csv.write: unable to open write");
            return BuiltinResult::Error(e.to_string());
        }
    };

    let mut index = 0;
    for item in arr {
        if let Some(obj) = item.as_object() {
            if index == 0 {
                let headers: Vec<&str> = obj.keys().map(|k| k.as_str()).collect();
                if let Err(e) = write_csv_record(&mut wtr, &headers) {
                    log(LogLevel::Error, "csv.write: error writing headers");
                    return BuiltinResult::Error(e.to_string());
                }
            }
            let headers: Vec<&str> = obj.keys().map(|k| k.as_str()).collect();
            let values: Vec<&str> = headers
                .iter()
                .map(|&k| obj[k].as_str().unwrap_or(""))
                .collect();
            if let Err(e) = write_csv_record(&mut wtr, &values) {
                log(LogLevel::Error, "csv.write: error writing record");
                return BuiltinResult::Error(e.to_string());
            }
        }
        index += 1;
    }
    if let Err(e) = wtr.flush() {
        log(LogLevel::Error, "csv.write: unable to flush records");
        return BuiltinResult::Error(e.to_string());
    }
    ctx.insert(LAST_EXEC_RESULT.to_string(), arr.clone().into());
    BuiltinResult::Ok
}

pub fn builtin_csv_append(
    args: &[String],
    ctx: &mut Context,
    app_state: &AppState,
) -> BuiltinResult {
    if args.len() < 2 {
        log(LogLevel::Error, "csv.append: missing filename");
        return BuiltinResult::Error("missing arguments".to_string());
    }
    let filename = &args[0];
    let var = &args[1];
    let obj = match ctx.get(var) {
        Some(JsonValue::Object(obj)) => obj,
        _ => {
            log(
                LogLevel::Error,
                "csv.append: variable not found or not object",
            );
            return BuiltinResult::Error("variable not found or not object".to_string());
        }
    };

    let target_path = resolve_write_path(filename, &app_state.path);
    let file_exists = target_path.exists();
    let file = match OpenOptions::new()
        .append(true)
        .create(true)
        .open(&target_path)
    {
        Ok(f) => f,
        Err(e) => {
            log(LogLevel::Error, "csv.append: unable to open file");
            return BuiltinResult::Error(e.to_string());
        }
    };
    let mut wtr = io::BufWriter::new(file);

    if !file_exists {
        let headers: Vec<&str> = obj.keys().map(|k| k.as_str()).collect();
        if let Err(e) = write_csv_record(&mut wtr, &headers) {
            log(LogLevel::Error, "csv.append: error writing headers");
            return BuiltinResult::Error(e.to_string());
        }
    }

    let values: Vec<String> = obj
        .values()
        .map(|v| {
            if let Some(s) = v.as_str() {
                s.to_string()
            } else if let Some(n) = v.as_f64() {
                n.to_string()
            } else if let Some(b) = v.as_bool() {
                b.to_string()
            } else {
                "null".to_string()
            }
        })
        .collect();
    if let Err(e) = write_csv_record(&mut wtr, &values) {
        log(LogLevel::Error, "csv.append: error writing record");
        return BuiltinResult::Error(e.to_string());
    }
    if let Err(e) = wtr.flush() {
        log(LogLevel::Error, "csv.append: unable to flush records");
        return BuiltinResult::Error(e.to_string());
    }

    let obj_value = JsonValue::Object(obj.clone());
    ctx.insert(LAST_EXEC_RESULT.to_string(), obj_value.clone());
    BuiltinResult::Ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_parses_and_writes_quoted_commas_and_escaped_quotes() {
        let mut buf = Vec::new();
        write_csv_record(&mut buf, &["name", "note"]).unwrap();
        write_csv_record(&mut buf, &["Ada, Jr.", "said \"hello\""]).unwrap();
        write_csv_record(&mut buf, &["Bob", "plain"]).unwrap();

        let text = String::from_utf8(buf).unwrap();
        let rows = parse_csv(&text);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0], vec!["name", "note"]);
        assert_eq!(rows[1], vec!["Ada, Jr.", "said \"hello\""]);
        assert_eq!(rows[2], vec!["Bob", "plain"]);
    }

    #[test]
    fn csv_handles_crlf_and_embedded_newlines() {
        let input = "a,b\r\n\"line1\nline2\",ok\r\n";
        let rows = parse_csv(input);
        assert_eq!(rows, vec![vec!["a", "b"], vec!["line1\nline2", "ok"]]);
    }
}
