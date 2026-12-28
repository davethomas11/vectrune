use crate::util::{log, walk_dir_filtered, LogLevel, WalkEntry};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, SystemTime};

const POLL_INTERVAL: Duration = Duration::from_millis(250);

fn is_ignored_dir(entry: &WalkEntry) -> bool {
    entry.depth() > 0
        && entry.file_type().is_dir()
        && matches!(
            entry.file_name().to_str(),
            Some(
                "target"
                    | "node_modules"
                    | ".git"
                    | ".venv"
                    | ".vectrune"
                    | "_site"
                    | "dist"
                    | "build"
            )
        )
}

fn is_watched_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            matches!(
                ext,
                "rune" | "json" | "yaml" | "vect" | "vectrune"
            )
        })
        || path
            .file_name()
            .is_some_and(|name| name == "vectrune.toml" || name == "vectrune.lock")
}

fn snapshot_roots(roots: &[PathBuf]) -> BTreeMap<PathBuf, (u64, Option<SystemTime>)> {
    let mut state = BTreeMap::new();
    for root in roots {
        for entry in walk_dir_filtered(root, 0, |e| !is_ignored_dir(e))
            .into_iter()
            .filter_map(Result::ok)
        {
            if entry.file_type().is_file() && is_watched_file(entry.path()) {
                if let Ok(meta) = std::fs::metadata(entry.path()) {
                    state.insert(
                        entry.path().to_path_buf(),
                        (meta.len(), meta.modified().ok()),
                    );
                }
            }
        }
    }
    state
}

/// Start watching for file changes and return a receiver channel
pub fn start_file_watcher(script_paths: Vec<&str>) -> anyhow::Result<mpsc::Receiver<()>> {
    let (tx, rx) = mpsc::channel();
    let mut watch_roots = Vec::new();

    for path_str in &script_paths {
        if *path_str != "-" {
            let path = PathBuf::from(path_str);
            let watch_path = if let Some(root) = crate::packages::project_root(&path) {
                root
            } else if path.is_dir() {
                path
            } else {
                path.parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or_else(|| Path::new("."))
                    .to_path_buf()
            };
            if !watch_path.exists() {
                anyhow::bail!("Cannot watch non-existent path: {}", watch_path.display());
            }
            if !watch_roots.contains(&watch_path) {
                log(
                    LogLevel::Info,
                    &format!("Watching {} for changes...", watch_path.display()),
                );
                watch_roots.push(watch_path);
            }
        }
    }

    let mut previous = snapshot_roots(&watch_roots);
    std::thread::spawn(move || loop {
        std::thread::sleep(POLL_INTERVAL);
        let current = snapshot_roots(&watch_roots);
        if current != previous {
            previous = current;
            if tx.send(()).is_err() {
                break;
            }
        }
    });

    Ok(rx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polling_watcher_detects_rune_modification() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("app.rune");
        std::fs::write(&file, "@App\nname = Test\n").unwrap();

        let rx = start_file_watcher(vec![file.to_str().unwrap()]).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        std::fs::write(&file, "@App\nname = Updated\n").unwrap();

        rx.recv_timeout(Duration::from_secs(2))
            .expect("watcher should notify on .rune file change");
    }
}
