//! Native document and filesystem operations for extended scripts.
use anyhow::{bail, ensure, Context, Result};
use chrono::{DateTime, NaiveDate, Utc};
use pulldown_cmark::{html, Event, Parser, Tag};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Component, Path},
};

fn markdown(source: &str) -> String {
    let events = Parser::new(source).map(|mut event| {
        match &mut event {
            Event::Html(raw) | Event::InlineHtml(raw) => return Event::Text(raw.clone()),
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                let normalized = dest_url
                    .chars()
                    .filter(|c| !c.is_ascii_whitespace() && !c.is_control())
                    .collect::<String>();
                if let Ok(url) = reqwest::Url::parse(&normalized) {
                    if !matches!(url.scheme(), "http" | "https" | "mailto" | "tel") {
                        *dest_url = "".into();
                    }
                }
            }
            _ => {}
        }
        event
    });
    let mut out = String::new();
    html::push_html(&mut out, events);
    out
}

fn style(source: &str, name: &str) -> Result<String> {
    use crate::apps::rune_web::{
        ast::StyleDefinition, css::CssCompiler, parser::parse_style_section,
    };
    let doc = crate::rune_parser::parse_rune(source)?;
    let mut merged = StyleDefinition::default();
    let mut found = false;
    for section in doc.sections.iter().filter(|s| s.path == ["Style", name]) {
        merged.merge_from(&parse_style_section(section).map_err(|e| anyhow::anyhow!(e.0))?);
        found = true;
    }
    ensure!(found, "Missing @Style/{name}");
    Ok(CssCompiler::new(&merged).compile(&merged.rules))
}

const MARKER: &str = ".vectrune-output";

fn relative(path: &str) -> Result<&Path> {
    ensure!(
        !path.is_empty()
            && !path.contains(['\\', ':'])
            && path.split('/').all(|item| !matches!(item, "" | "." | ".."))
            && Path::new(path)
                .components()
                .all(|c| matches!(c, Component::Normal(_))),
        "Invalid relative path {path}"
    );
    Ok(Path::new(path))
}

fn publish(root: &Path, name: &str, files: &Value) -> Result<()> {
    let target = root.join(relative(name)?);
    let parent = target.parent().unwrap();
    let mut dir = root.to_owned();
    for child in parent.strip_prefix(root)?.components() {
        dir.push(child);
        if !dir.try_exists()? {
            fs::create_dir(&dir)?;
        }
        ensure!(
            dir.symlink_metadata()?.is_dir(),
            "Expected a real output directory"
        );
    }
    let temp = tempfile::tempdir_in(parent)?;
    let next = temp.path().join("next");
    fs::create_dir(&next)?;
    fs::write(next.join(MARKER), b"vectrune-v1\n")?;
    for file in files.as_array().context("Expected an array of files")? {
        let path = file["path"].as_str().context("Expected a file path")?;
        let dest = next.join(relative(path)?);
        fs::create_dir_all(dest.parent().unwrap())?;
        fs::File::create_new(&dest)
            .with_context(|| format!("Cannot create {path}"))?
            .write_all(file["text"].as_str().context("Expected text")?.as_bytes())?;
    }
    let old = temp.path().join("previous");
    if target.try_exists()? {
        let marker = target.join(MARKER);
        ensure!(
            target.symlink_metadata()?.is_dir()
                && marker.symlink_metadata().is_ok_and(|m| m.is_file())
                && fs::read(marker)? == b"vectrune-v1\n",
            "Refusing to replace unmanaged directory {name}"
        );
        fs::rename(&target, &old)?;
    }
    if let Err(err) = fs::rename(&next, &target) {
        if old.exists() && fs::rename(&old, &target).is_err() {
            bail!(
                "Publish failed ({err}), recover previous output from {}",
                temp.keep().join("previous").display()
            );
        }
        return Err(err.into());
    }
    Ok(())
}

pub(super) fn invoke(root: &Path, op: &str, args: &str) -> Result<Value> {
    let args: Vec<Value> = serde_json::from_str(args)?;
    let text = |i: usize| {
        args.get(i)
            .and_then(Value::as_str)
            .context("Expected a string argument")
    };
    let source = text(0)?;
    match op {
        "file.read" => Ok(json!(fs::read_to_string(root.join(source))
            .with_context(|| format!("Cannot read {source}"))?)),
        "file.list" => {
            let mut names = Vec::new();
            for entry in fs::read_dir(root.join(source))? {
                let entry = entry?;
                if entry.file_type()?.is_file() {
                    names.push(
                        entry
                            .file_name()
                            .into_string()
                            .map_err(|_| anyhow::anyhow!("Non UTF-8 file name"))?,
                    );
                }
            }
            names.sort();
            Ok(json!(names))
        }
        "file.mkdir" => {
            fs::create_dir_all(root.join(source))?;
            Ok(Value::Null)
        }
        "file.publish" => {
            publish(root, source, args.get(1).context("Missing files")?)?;
            Ok(Value::Null)
        }
        "yaml.parse" => Ok(crate::util::yaml::parse_value(source).map_err(anyhow::Error::msg)?),
        "markdown.render" => Ok(json!(markdown(source))),
        "rune.css" => Ok(json!(style(source, text(1)?)?)),
        "date.parse" => {
            let time = if source.len() == 10 {
                source
                    .parse::<NaiveDate>()?
                    .and_hms_opt(0, 0, 0)
                    .unwrap()
                    .and_utc()
            } else {
                DateTime::parse_from_rfc3339(source)?.with_timezone(&Utc)
            };
            Ok(
                json!({"ms": time.timestamp_millis(), "date":time.date_naive().to_string(), "rss":time.format("%a, %d %b %Y %H:%M:%S GMT").to_string()}),
            )
        }
        _ => bail!("Unknown native operation {op}"),
    }
}
