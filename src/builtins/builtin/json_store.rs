#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use crate::{
    builtins::{BuiltinResult, Context, LAST_EXEC_RESULT},
    core::AppState,
};

#[path = "../../json_file.rs"]
mod json_file;
use json_file::{Failed, FileStore, Operation, IO_ERROR};

pub async fn run(
    args: &[String],
    ctx: &mut Context,
    state: &AppState,
    target: Option<&str>,
) -> BuiltinResult {
    match execute(args, ctx, state, target).await {
        Ok(()) => BuiltinResult::Ok,
        Err(Failed(status, message)) => BuiltinResult::Respond(status, message.into()),
    }
}

async fn execute(
    args: &[String],
    ctx: &mut Context,
    state: &AppState,
    target: Option<&str>,
) -> Result<(), Failed> {
    const SYNTAX: Failed = Failed(500, "json.store: expected a datasource and operation");
    let (source, operation) = args.first().zip(args.get(1)).ok_or(SYNTAX)?;
    let operation = match operation.as_str() {
        "get" => Operation::Get,
        "create" => Operation::Create,
        "put" => Operation::Put,
        "patch" => Operation::Patch,
        "delete" => Operation::Delete,
        _ => return Err(SYNTAX),
    };
    let body = if operation.has_body() {
        if args.len() != 3 || args[2] != "body" {
            return Err(SYNTAX);
        }
        ctx.get("body")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    } else {
        if args.len() != 2 {
            return Err(SYNTAX);
        }
        String::new()
    };
    const CONFIG: Failed = Failed(500, "json.store: invalid json-file datasource");
    let section = state.data_sources.get(source).ok_or(CONFIG)?;
    if section.kv.len() != 2
        || !section.series.is_empty()
        || !section.records.is_empty()
        || section.kv.get("type").and_then(|value| value.as_str()) != Some("json-file")
    {
        return Err(CONFIG);
    }
    let path = section
        .kv
        .get("native_path")
        .and_then(|value| value.as_str())
        .ok_or(CONFIG)?;
    if !path.ends_with(".json")
        || path.len() > 1024
        || !path.split('/').all(|part| {
            !part.is_empty()
                && part.len() <= 200
                && part != "."
                && part != ".."
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
        })
    {
        return Err(CONFIG);
    }
    let base = section
        .source_file
        .as_deref()
        .and_then(|file| Path::new(file).parent())
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(&state.path);
    let file = FileBackend {
        path: base.join(path),
    };
    let result = tokio::task::spawn_blocking(move || {
        let lock = store_file_options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(file.sidecar("lock"))
            .map_err(|_| IO_ERROR)?;
        lock.lock().map_err(|_| IO_ERROR)?;
        json_file::apply(&file, operation, body.as_bytes())
    })
    .await
    .map_err(|_| IO_ERROR)??;
    if let Some(value) = result {
        if let Some(target) = target {
            ctx.insert(target.into(), value.clone());
        }
        ctx.insert(LAST_EXEC_RESULT.into(), value);
    }
    Ok(())
}

struct FileBackend {
    path: PathBuf,
}

fn store_file_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    options
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .mode(0o600);
    #[cfg(not(unix))]
    let _ = &mut options;
    options
}

impl FileBackend {
    fn sidecar(&self, suffix: &str) -> PathBuf {
        let name = self.path.file_name().unwrap().to_string_lossy();
        self.path.with_file_name(format!("{name}.{suffix}"))
    }

    #[cfg(unix)]
    fn sync_directory(&self) -> Result<(), Failed> {
        let directory = self
            .path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        File::open(directory)
            .and_then(|file| file.sync_all())
            .map_err(|_| IO_ERROR)
    }

    #[cfg(not(unix))]
    fn sync_directory(&self) -> Result<(), Failed> {
        Ok(())
    }
}

impl FileStore for FileBackend {
    fn read(&self, output: &mut [u8]) -> Result<Option<usize>, Failed> {
        let mut file = match store_file_options().read(true).open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(IO_ERROR),
        };
        let mut length = 0;
        while length < output.len() {
            let count = match file.read(&mut output[length..]) {
                Ok(count) => count,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return Err(IO_ERROR),
            };
            if count == 0 {
                break;
            }
            length += count;
        }
        Ok(Some(length))
    }

    fn replace(&self, bytes: &[u8]) -> Result<(), Failed> {
        let temporary = self.sidecar("tmp");
        match fs::remove_file(&temporary) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(IO_ERROR),
        }
        let result = (|| -> io::Result<()> {
            let mut file = store_file_options()
                .write(true)
                .create_new(true)
                .open(&temporary)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temporary, &self.path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
            return Err(IO_ERROR);
        }
        self.sync_directory()
    }

    fn delete(&self) -> Result<bool, Failed> {
        match fs::remove_file(&self.path) {
            Ok(()) => self.sync_directory().map(|()| true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(_) => Err(IO_ERROR),
        }
    }
}
