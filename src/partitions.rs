//! Document Partitions & Partials for Vectrune.
//!
//! A Rune document can declare:
//! - `@Partition/<name>`: external `.rune` file (or directory) boundaries that are NOT
//!   loaded eagerly when the root document is parsed.
//! - `@Partial/<name>`: in-document lazy boundaries that claim one or more sections
//!   already declared in the main document (e.g. `type = lazy_image_loader` controlling
//!   full-screen PNG `@Sprite`s) so they are excluded from the eager root bundle and
//!   served/loaded on demand from disk or network.

use crate::apps::rune_web::{css::CssCompiler, parser::parse_rune_web_frontend};
use crate::rune_ast::{RuneDocument, Section, Value};
use crate::rune_parser::load_rune_document_from_path;
use anyhow::{anyhow, bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map as JsonMap, Value as JsonValue};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Metadata describing a declared `@Partition/<name>` boundary.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PartitionDescriptor {
    pub name: String,
    pub source: String,
    pub resolved_path: PathBuf,
    pub url: String,
    pub preload: bool,
    pub label: String,
}

/// Delivery strategy for an in-document `@Partial/<name>` boundary.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PartialKind {
    /// Serves raw binary raster image files (PNG/WebP/JPEG/GIF) on demand without base64-in-JSON.
    LazyImageLoader,
    /// Carves controlled sections out of the root document and serves them as a compiled partial JSON.
    Section,
}

/// A single raster image asset controlled by a `lazy_image_loader` `@Partial`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PartialImageAsset {
    pub section_kind: String,
    pub key: String,
    pub src: String,
    pub resolved_path: PathBuf,
    pub url: String,
    pub export_rel_path: String,
    pub content_type: String,
    pub origin: Option<[f64; 2]>,
    pub region: Option<[i64; 4]>,
    pub cell: Option<[i64; 2]>,
}

/// Metadata describing an in-document `@Partial/<name>` boundary.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PartialDescriptor {
    pub name: String,
    pub kind: PartialKind,
    /// Controlled sections as `(section_kind, key)` pairs, e.g. `("Sprite", "friends_fire")`.
    pub targets: Vec<(String, String)>,
    /// Populated when `kind == PartialKind::LazyImageLoader`.
    pub images: Vec<PartialImageAsset>,
    pub url: String,
    pub preload: bool,
    pub label: String,
}

fn section_str<'a>(section: &'a Section, key: &str) -> Option<&'a str> {
    section.kv.get(key).and_then(Value::as_str).map(str::trim)
}

fn section_bool(section: &Section, key: &str, default: bool) -> bool {
    match section.kv.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => matches!(
            s.trim().to_ascii_lowercase().as_str(),
            "true" | "on" | "yes" | "1"
        ),
        _ => default,
    }
}

fn validate_partition_name(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty(),
        "@Partition requires a name (e.g. @Partition/hive)"
    );
    ensure!(
        !name.starts_with('/') && !name.ends_with('/') && !name.contains(".."),
        "Invalid @Partition name '{name}': must not start/end with '/' or contain '..'"
    );
    ensure!(
        name.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'/')),
        "Invalid @Partition name '{name}': use letters, digits, '_', '-', or '/'"
    );
    Ok(())
}

fn default_base_path(doc: &RuneDocument) -> String {
    doc.sections
        .iter()
        .find(|s| s.path.first().map(String::as_str) == Some("Optimizer"))
        .and_then(|s| section_str(s, "partials_path").or_else(|| section_str(s, "chunk_path")))
        .unwrap_or("/partials")
        .trim_end_matches('/')
        .to_string()
}

/// Extract all declared `@Partition/<name>` descriptors from a document WITHOUT
/// reading any partition source files from disk.
pub fn extract_partitions(doc: &RuneDocument) -> Result<Vec<PartitionDescriptor>> {
    let base_url_path = default_base_path(doc);
    let mut seen = HashSet::new();
    let mut result = Vec::new();

    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Partition") {
            continue;
        }
        ensure!(section.path.len() >= 2, "Expected @Partition/<name>");
        let name = section.path[1..].join("/");
        validate_partition_name(&name)?;
        ensure!(
            seen.insert(name.clone()),
            "Duplicate @Partition/{name} declaration"
        );

        let source = section_str(section, "source")
            .filter(|s| !s.is_empty())
            .with_context(|| format!("@Partition/{name} requires source = \"<path.rune>\""))?
            .to_string();

        let base_dir = section
            .source_file
            .as_deref()
            .and_then(|f| Path::new(f).parent())
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let resolved_path = base_dir.join(&source);

        let url = if let Some(explicit_url) = section_str(section, "url").filter(|s| !s.is_empty())
        {
            explicit_url.to_string()
        } else {
            let prefix = section_str(section, "path")
                .map(|p| p.trim_end_matches('/').to_string())
                .unwrap_or_else(|| base_url_path.clone());
            format!("{prefix}/{name}.json")
        };

        let preload = section_bool(section, "preload", false);
        let label = section_str(section, "label")
            .filter(|s| !s.is_empty())
            .unwrap_or(&name)
            .to_string();

        result.push(PartitionDescriptor {
            name,
            source,
            resolved_path,
            url,
            preload,
            label,
        });
    }

    Ok(result)
}

/// Serialize partition and partial metadata (without reading partition files or lazy images from disk)
/// for client boot configs.
pub fn partitions_manifest_json(doc: &RuneDocument) -> Result<JsonValue> {
    let partitions = extract_partitions(doc)?;
    let partials = extract_partials(doc)?;
    let mut map = JsonMap::new();
    for desc in partitions {
        map.insert(
            desc.name.clone(),
            json!({
                "name": desc.name,
                "kind": "partition",
                "url": desc.url,
                "preload": desc.preload,
                "label": desc.label,
            }),
        );
    }
    for desc in partials {
        ensure!(
            !map.contains_key(&desc.name),
            "Duplicate boundary name '{}' declared as both @Partition and @Partial",
            desc.name
        );
        match desc.kind {
            PartialKind::LazyImageLoader => {
                let assets: Vec<JsonValue> = desc
                    .images
                    .iter()
                    .map(|img| {
                        json!({
                            "section": img.section_kind,
                            "key": img.key,
                            "url": img.url,
                            "origin": img.origin,
                            "region": img.region,
                            "cell": img.cell,
                        })
                    })
                    .collect();
                map.insert(
                    desc.name.clone(),
                    json!({
                        "name": desc.name,
                        "kind": "lazy_image_loader",
                        "url": desc.url,
                        "preload": desc.preload,
                        "label": desc.label,
                        "assets": assets,
                    }),
                );
            }
            PartialKind::Section => {
                map.insert(
                    desc.name.clone(),
                    json!({
                        "name": desc.name,
                        "kind": "partial",
                        "url": desc.url,
                        "preload": desc.preload,
                        "label": desc.label,
                    }),
                );
            }
        }
    }
    Ok(JsonValue::Object(map))
}

fn parse_control_targets(section: &Section, label: &str) -> Result<Vec<String>> {
    let mut raw_items = Vec::new();
    if let Some(val) = section.kv.get("control") {
        match val {
            Value::List(list) => {
                for item in list {
                    if let Some(s) = item.as_str() {
                        let t = s.trim();
                        if !t.is_empty() {
                            raw_items.push(t.to_string());
                        }
                    }
                }
            }
            Value::String(s) => {
                let trimmed = s.trim();
                if let Some(inner) = trimmed.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
                    for part in inner.split(',') {
                        let item = part.trim().trim_matches('"').trim_matches('\'').trim();
                        if !item.is_empty() {
                            raw_items.push(item.to_string());
                        }
                    }
                } else if !trimmed.is_empty() {
                    raw_items.push(trimmed.trim_matches('"').trim_matches('\'').to_string());
                }
            }
            _ => bail!("{label}: control must be a section name or list of section names"),
        }
    }
    if let Some(series) = section.series.get("control") {
        for item in series {
            if let Some(s) = item.as_str() {
                let t = s.trim().trim_matches('"').trim_matches('\'').trim();
                if !t.is_empty() && !t.starts_with('#') {
                    raw_items.push(t.to_string());
                }
            }
        }
    }
    ensure!(
        !raw_items.is_empty(),
        "{label} requires control = <section_name> or control = [<name1>, <name2>]"
    );
    Ok(raw_items)
}

const KNOWN_PARTIAL_SECTIONS: &[&str] = &[
    "Sprite",
    "Atlas",
    "Animation",
    "Cutscene",
    "Sound",
    "Music",
    "Style",
    "Map",
    "SideMap",
    "Data",
];

fn resolve_control_target(raw: &str, kind: PartialKind, label: &str) -> Result<(String, String)> {
    let stripped = raw.trim().trim_start_matches('@');
    if let Some((prefix, rest)) = stripped.split_once('/') {
        if KNOWN_PARTIAL_SECTIONS.contains(&prefix) {
            ensure!(!rest.is_empty(), "{label}: empty target name in '{raw}'");
            return Ok((prefix.to_string(), rest.to_string()));
        }
    }
    match kind {
        PartialKind::LazyImageLoader => Ok(("Sprite".to_string(), stripped.to_string())),
        PartialKind::Section => Ok(("Sprite".to_string(), stripped.to_string())),
    }
}

fn image_ext_and_mime(src: &str) -> (&'static str, &'static str) {
    let ext = Path::new(src)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();
    match ext.as_str() {
        "webp" => ("webp", "image/webp"),
        "jpg" | "jpeg" => ("jpg", "image/jpeg"),
        "gif" => ("gif", "image/gif"),
        "bmp" => ("bmp", "image/bmp"),
        _ => ("png", "image/png"),
    }
}

fn resolve_section_asset_path(section: &Section, src: &str) -> PathBuf {
    let rel = Path::new(src);
    if rel.is_absolute() {
        return rel.to_path_buf();
    }
    if let Some(source_file) = section.source_file.as_deref() {
        if let Some(parent) = Path::new(source_file).parent() {
            if !parent.as_os_str().is_empty() {
                return parent.join(rel);
            }
        }
    }
    rel.to_path_buf()
}

/// Extract all declared `@Partial/<name>` descriptors from a document WITHOUT
/// reading any controlled image files from disk.
pub fn extract_partials(doc: &RuneDocument) -> Result<Vec<PartialDescriptor>> {
    let base_url_path = default_base_path(doc);
    let mut seen_names = HashSet::new();
    let mut claimed_targets: HashMap<(String, String), String> = HashMap::new();
    let mut result = Vec::new();

    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Partial") {
            continue;
        }
        ensure!(section.path.len() >= 2, "Expected @Partial/<name>");
        let name = section.path[1..].join("/");
        validate_partition_name(&name)?;
        ensure!(
            seen_names.insert(name.clone()),
            "Duplicate @Partial/{name} declaration"
        );
        let label_tag = format!("@Partial/{name}");

        let kind = match section_str(section, "type")
            .unwrap_or("section")
            .to_ascii_lowercase()
            .as_str()
        {
            "lazy_image_loader" | "lazy_image" | "image" => PartialKind::LazyImageLoader,
            "section" | "partial" | "json" => PartialKind::Section,
            other => bail!(
                "{label_tag}: unsupported type '{other}' (expected lazy_image_loader or section)"
            ),
        };

        let raw_targets = parse_control_targets(section, &label_tag)?;
        let mut targets = Vec::with_capacity(raw_targets.len());
        let mut target_sections: Vec<&Section> = Vec::with_capacity(raw_targets.len());

        for raw in &raw_targets {
            let (sec_kind, key) = resolve_control_target(raw, kind, &label_tag)?;
            let target_sec = doc
                .sections
                .iter()
                .find(|s| {
                    s.path.first().map(String::as_str) == Some(sec_kind.as_str())
                        && s.path.len() >= 2
                        && s.path[1..].join("/") == key
                })
                .with_context(|| {
                    format!(
                        "{label_tag}: controlled section @{sec_kind}/{key} not found in document"
                    )
                })?;

            if let Some(prev_owner) =
                claimed_targets.insert((sec_kind.clone(), key.clone()), name.clone())
            {
                bail!(
                    "{label_tag}: @{sec_kind}/{key} is already controlled by @Partial/{prev_owner}"
                );
            }
            targets.push((sec_kind, key));
            target_sections.push(target_sec);
        }

        let prefix = section_str(section, "path")
            .map(|p| p.trim_end_matches('/').to_string())
            .unwrap_or_else(|| base_url_path.clone());
        let explicit_url = section_str(section, "url")
            .filter(|s| !s.is_empty())
            .map(String::from);

        let mut images = Vec::new();
        let primary_url = match kind {
            PartialKind::LazyImageLoader => {
                let multi = targets.len() > 1;
                if multi && explicit_url.is_some() {
                    bail!(
                        "{label_tag}: url = \"...\" cannot be used when controlling multiple images; use path = \"...\" instead"
                    );
                }
                for ((sec_kind, key), target_sec) in targets.iter().zip(target_sections.iter()) {
                    ensure!(
                        matches!(sec_kind.as_str(), "Sprite" | "Atlas"),
                        "{label_tag}: lazy_image_loader can only control @Sprite or @Atlas sections (got @{sec_kind}/{key})"
                    );
                    let src = section_str(target_sec, "src")
                        .filter(|s| !s.is_empty())
                        .with_context(|| {
                            format!("{label_tag}: @{sec_kind}/{key} must declare src = \"<image>\" for lazy_image_loader")
                        })?
                        .to_string();
                    let resolved_path = resolve_section_asset_path(target_sec, &src);
                    let (ext, content_type) = image_ext_and_mime(&src);

                    let export_rel_path = if multi {
                        format!("{name}/{key}.{ext}")
                    } else {
                        format!("{name}.{ext}")
                    };
                    let url = if let Some(ref u) = explicit_url {
                        u.clone()
                    } else {
                        format!("{prefix}/{export_rel_path}")
                    };

                    let origin = if target_sec.kv.contains_key("origin") {
                        let o = crate::apps::sprite2d::assets::numbers(
                            target_sec.kv.get("origin"),
                            2,
                            &format!("@{sec_kind}/{key} origin"),
                        )?;
                        Some([o[0], o[1]])
                    } else {
                        None
                    };
                    let region = if target_sec.kv.contains_key("region") {
                        let r = crate::apps::sprite2d::assets::integers(
                            target_sec.kv.get("region"),
                            4,
                            &format!("@{sec_kind}/{key} region"),
                        )?;
                        ensure!(
                            r[0] >= 0 && r[1] >= 0 && r[2] > 0 && r[3] > 0,
                            "@{sec_kind}/{key}: invalid region"
                        );
                        Some([r[0], r[1], r[2], r[3]])
                    } else {
                        None
                    };
                    let cell = if sec_kind == "Atlas" && target_sec.kv.contains_key("cell") {
                        let c = crate::apps::sprite2d::assets::integers(
                            target_sec.kv.get("cell"),
                            2,
                            &format!("@{sec_kind}/{key} cell"),
                        )?;
                        ensure!(
                            c[0] > 0 && c[1] > 0,
                            "@{sec_kind}/{key}: cell dimensions must be positive"
                        );
                        Some([c[0], c[1]])
                    } else {
                        None
                    };

                    images.push(PartialImageAsset {
                        section_kind: sec_kind.clone(),
                        key: key.clone(),
                        src,
                        resolved_path,
                        url,
                        export_rel_path,
                        content_type: content_type.to_string(),
                        origin,
                        region,
                        cell,
                    });
                }
                images
                    .first()
                    .map(|i| i.url.clone())
                    .unwrap_or_else(|| format!("{prefix}/{name}.png"))
            }
            PartialKind::Section => explicit_url.unwrap_or_else(|| format!("{prefix}/{name}.json")),
        };

        let preload = section_bool(section, "preload", false);
        let label = section_str(section, "label")
            .filter(|s| !s.is_empty())
            .unwrap_or(&name)
            .to_string();

        result.push(PartialDescriptor {
            name,
            kind,
            targets,
            images,
            url: primary_url,
            preload,
            label,
        });
    }

    Ok(result)
}

/// Return all `(section_kind, key)` pairs controlled by `@Partial` declarations in `doc`.
/// Eager root compilers skip these sections so they are only loaded on demand.
pub fn controlled_section_keys(doc: &RuneDocument) -> Result<HashSet<(String, String)>> {
    let partials = extract_partials(doc)?;
    let mut keys = HashSet::new();
    for p in partials {
        for target in p.targets {
            keys.insert(target);
        }
    }
    Ok(keys)
}

/// Load a single named partition's `.rune` source from disk on demand.
#[allow(dead_code)]
pub fn load_partition_document(doc: &RuneDocument, name: &str) -> Result<RuneDocument> {
    let descriptors = extract_partitions(doc)?;
    let desc = descriptors
        .into_iter()
        .find(|d| d.name == name)
        .with_context(|| format!("Unknown partition '{name}'"))?;

    load_rune_document_from_path(&desc.resolved_path).map_err(|err| {
        anyhow!(
            "Failed to load partition '{}' from '{}': {}",
            name,
            desc.resolved_path.display(),
            err
        )
    })
}

/// Determine the primary `@Logic` name for a document (`@Scene`, `@Frontend`, or first `@Logic`).
pub fn infer_target_logic_name(doc: &RuneDocument) -> Option<String> {
    if let Some(app) = doc.get_section("App") {
        if let Some(scene_name) = section_str(app, "scene") {
            if let Some(scene) = doc
                .sections
                .iter()
                .find(|s| s.path == ["Scene", scene_name])
            {
                if let Some(logic) = section_str(scene, "logic") {
                    return Some(logic.to_string());
                }
            }
        }
    }
    if let Some(frontend) = doc
        .sections
        .iter()
        .find(|s| s.path.first().map(String::as_str) == Some("Frontend"))
    {
        if let Some(page_name) = section_str(frontend, "page") {
            if let Some(page) = doc.sections.iter().find(|s| s.path == ["Page", page_name]) {
                if let Some(logic) = section_str(page, "logic") {
                    return Some(logic.to_string());
                }
            }
        }
    }
    doc.sections
        .iter()
        .find(|s| s.path.first().map(String::as_str) == Some("Logic") && s.path.len() >= 2)
        .map(|s| s.path[1..].join("/"))
}

/// Load a named `@Partition` or `@Partial` from disk on demand and compile it into a partial JSON
/// payload consumable by Rune-Web, Sprite2D, and headless QuickJS logic runtimes.
pub fn compile_partial(
    base_doc: &RuneDocument,
    name: &str,
    target_logic: Option<&str>,
) -> Result<JsonValue> {
    if let Some(desc) = extract_partitions(base_doc)?
        .into_iter()
        .find(|d| d.name == name)
    {
        let partial_doc = load_rune_document_from_path(&desc.resolved_path).map_err(|err| {
            anyhow!(
                "Failed to load partition '{}' from '{}': {}",
                name,
                desc.resolved_path.display(),
                err
            )
        })?;
        return compile_partial_document(
            base_doc,
            &partial_doc,
            &desc.name,
            &desc.label,
            target_logic,
        );
    }

    if let Some(desc) = extract_partials(base_doc)?
        .into_iter()
        .find(|d| d.name == name)
    {
        match desc.kind {
            PartialKind::LazyImageLoader => {
                let mut sprites = JsonMap::new();
                let mut atlases = JsonMap::new();
                for img in &desc.images {
                    let (w, h) =
                        image::image_dimensions(&img.resolved_path).with_context(|| {
                            format!(
                                "Failed to load lazy image '{}' from '{}'",
                                img.key,
                                img.resolved_path.display()
                            )
                        })?;
                    if img.section_kind == "Atlas" {
                        atlases.insert(
                            img.key.clone(),
                            json!({
                                "width": w,
                                "height": h,
                                "cell": img.cell,
                                "url": img.url,
                            }),
                        );
                    } else {
                        let region = if let Some(r) = img.region {
                            ensure!(
                                (r[0] + r[2]) as u32 <= w && (r[1] + r[3]) as u32 <= h,
                                "@Sprite/{}: region out of image bounds ({w}x{h})",
                                img.key
                            );
                            r
                        } else {
                            [0, 0, w as i64, h as i64]
                        };
                        let origin = img
                            .origin
                            .unwrap_or([region[2] as f64 / 2.0, region[3] as f64 / 2.0]);
                        sprites.insert(
                            img.key.clone(),
                            json!({
                                "type": "png",
                                "url": img.url,
                                "region": region,
                                "width": region[2],
                                "height": region[3],
                                "origin": origin,
                            }),
                        );
                    }
                }
                return Ok(json!({
                    "name": desc.name,
                    "label": desc.label,
                    "sprites": sprites,
                    "atlases": atlases,
                }));
            }
            PartialKind::Section => {
                let target_set: HashSet<(&str, &str)> = desc
                    .targets
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str()))
                    .collect();
                let sections: Vec<Section> = base_doc
                    .sections
                    .iter()
                    .filter(|s| {
                        s.path.len() >= 2
                            && target_set
                                .contains(&(s.path[0].as_str(), s.path[1..].join("/").as_str()))
                    })
                    .cloned()
                    .collect();
                let partial_doc = RuneDocument::new(sections);
                return compile_partial_document(
                    base_doc,
                    &partial_doc,
                    &desc.name,
                    &desc.label,
                    target_logic,
                );
            }
        }
    }

    bail!("Unknown partition or partial '{name}'")
}

fn compile_partial_document(
    base_doc: &RuneDocument,
    partial_doc: &RuneDocument,
    name: &str,
    label: &str,
    target_logic: Option<&str>,
) -> Result<JsonValue> {
    // Collect names of sounds/music defined specifically in the partial so we don't duplicate root assets.
    let partial_sound_names: HashSet<String> = partial_doc
        .sections
        .iter()
        .filter(|s| s.path.first().map(String::as_str) == Some("Sound") && s.path.len() >= 2)
        .map(|s| s.path[1..].join("/"))
        .collect();
    let partial_music_names: HashSet<String> = partial_doc
        .sections
        .iter()
        .filter(|s| s.path.first().map(String::as_str) == Some("Music") && s.path.len() >= 2)
        .map(|s| s.path[1..].join("/"))
        .collect();

    // Determine which @Logic block in the partial to compile.
    let partial_logic_name = target_logic
        .filter(|target| {
            partial_doc.sections.iter().any(|s| {
                s.path.first().map(String::as_str) == Some("Logic")
                    && s.path[1..].join("/") == *target
            })
        })
        .map(String::from)
        .or_else(|| {
            partial_doc
                .sections
                .iter()
                .find(|s| s.path.first().map(String::as_str) == Some("Logic") && s.path.len() >= 2)
                .map(|s| s.path[1..].join("/"))
        });

    // Build a temporary document for rune_web::parser that inherits @Voice from base_doc
    // (so @Music in the partial can use shared voices) and adds a synthetic @Page if needed.
    let mut parse_doc = RuneDocument::new(Vec::new());
    for sec in &base_doc.sections {
        if sec.path.first().map(String::as_str) == Some("Voice") {
            parse_doc.sections.push(sec.clone());
        }
    }
    for sec in &partial_doc.sections {
        parse_doc.sections.push(sec.clone());
    }
    let synthetic_page = "__rune_partial__";
    let mut page_kv = HashMap::new();
    if let Some(ref logic_name) = partial_logic_name {
        page_kv.insert("logic".into(), Value::String(logic_name.clone()));
    }
    parse_doc.sections.push(Section {
        path: vec!["Page".into(), synthetic_page.into()],
        kv: page_kv,
        series: HashMap::from([("view".into(), vec![Value::String("div \"\"".into())])]),
        records: vec![],
        mapper_config: None,
        source_file: None,
    });

    let frontend = parse_rune_web_frontend(&parse_doc, synthetic_page)
        .map_err(|e| anyhow!("Failed to parse partial '{}': {}", name, e))?;

    // Extract logic definitions if the partial declares @Logic.
    let (state_val, helpers_val, actions_val, derived_val, computed_val, watchers_val) =
        if let Some(logic_def) = partial_logic_name
            .as_deref()
            .and_then(|n| frontend.logic_definitions.get(n))
        {
            let mut state_map = JsonMap::new();
            for (k, raw) in &logic_def.state {
                let parsed = crate::object_syntax::evaluate(raw, &|_| None)
                    .or_else(|_| serde_json::from_str::<JsonValue>(raw).map_err(|e| anyhow!(e)))
                    .unwrap_or_else(|_| JsonValue::String(raw.clone()));
                state_map.insert(k.clone(), parsed);
            }
            let mut normalized_derived = JsonMap::new();
            for (dname, def) in &logic_def.derived {
                let cases: Vec<JsonValue> = def
                    .cases
                    .iter()
                    .map(|c| json!({ "matcher": c.matcher, "value": c.value }))
                    .collect();
                normalized_derived.insert(
                    dname.clone(),
                    json!({ "source": def.source, "cases": cases }),
                );
            }
            (
                JsonValue::Object(state_map),
                serde_json::to_value(&logic_def.helpers)?,
                serde_json::to_value(&logic_def.actions)?,
                JsonValue::Object(normalized_derived),
                serde_json::to_value(&logic_def.computed)?,
                serde_json::to_value(&logic_def.watchers)?,
            )
        } else {
            (
                json!({}),
                json!({}),
                json!({}),
                json!({}),
                json!([]),
                json!([]),
            )
        };

    // Filter sounds and music to only those declared in the partial.
    let sounds: HashMap<_, _> = frontend
        .sounds
        .into_iter()
        .filter(|(k, _)| partial_sound_names.contains(k))
        .collect();
    let music: HashMap<_, _> = frontend
        .music
        .into_iter()
        .filter(|(k, _)| partial_music_names.contains(k))
        .collect();

    // Compile CSS styles declared in the partial.
    let mut style_chunks = Vec::new();
    for (style_name, style_def) in &frontend.style_definitions {
        if partial_doc.sections.iter().any(|s| {
            s.path.first().map(String::as_str) == Some("Style")
                && s.path.get(1).map(String::as_str) == Some(style_name.as_str())
        }) {
            let mut compiler = CssCompiler::new(style_def);
            let compiled = compiler.compile(&style_def.rules);
            if !compiled.trim().is_empty() {
                style_chunks.push(compiled);
            }
        }
    }
    let styles_css = style_chunks.join("\n");

    // Compile Sprite2D assets (sprites, atlases, animations, cutscenes).
    let assets = crate::apps::sprite2d::assets::compile_partial_assets(base_doc, &partial_doc)?;

    // Compile @Map and @SideMap if present in the partial.
    let mut maps = JsonMap::new();
    let mut side_maps = JsonMap::new();
    for section in &partial_doc.sections {
        if section.path.first().map(String::as_str) == Some("Map") && section.path.len() >= 2 {
            let map_name = section.path[1..].join("/");
            maps.insert(map_name, crate::apps::pixel3d::parse_map_simple(section)?);
        } else if section.path.first().map(String::as_str) == Some("SideMap")
            && section.path.len() >= 2
        {
            let map_name = section.path[1..].join("/");
            side_maps.insert(map_name, crate::apps::pixel3d::parse_side_map(section)?);
        }
    }

    // Collect any @Data/<name> sections as structured JSON data.
    let mut data_map = JsonMap::new();
    for section in &partial_doc.sections {
        if section.path.first().map(String::as_str) == Some("Data") && section.path.len() >= 2 {
            let data_name = section.path[1..].join("/");
            let mut obj = JsonMap::new();
            for (k, v) in &section.kv {
                obj.insert(k.clone(), v.to_json());
            }
            for (k, list) in &section.series {
                obj.insert(
                    k.clone(),
                    JsonValue::Array(list.iter().map(Value::to_json).collect()),
                );
            }
            if !section.records.is_empty() {
                let recs: Vec<JsonValue> = section
                    .records
                    .iter()
                    .map(|r| {
                        let mut m = JsonMap::new();
                        for (k, v) in &r.kv {
                            m.insert(k.clone(), v.to_json());
                        }
                        JsonValue::Object(m)
                    })
                    .collect();
                obj.insert("records".into(), JsonValue::Array(recs));
            }
            data_map.insert(data_name, JsonValue::Object(obj));
        }
    }

    Ok(json!({
        "name": name,
        "label": label,
        "state": state_val,
        "helpers": helpers_val,
        "actions": actions_val,
        "derived": derived_val,
        "computed": computed_val,
        "watchers": watchers_val,
        "sprites": assets["sprites"],
        "atlases": assets["atlases"],
        "animations": assets["animations"],
        "cutscenes": assets["cutscenes"],
        "sounds": sounds,
        "music": music,
        "styles": styles_css,
        "maps": maps,
        "sideMaps": side_maps,
        "data": data_map,
    }))
}

/// Compile and write all declared `@Partition/<name>` and `@Partial/<name>` assets
/// into `out_dir` (for static site builds).
pub fn export_partials(
    doc: &RuneDocument,
    out_dir: &Path,
    target_logic: Option<&str>,
) -> Result<usize> {
    let partitions = extract_partitions(doc)?;
    let partials = extract_partials(doc)?;
    if partitions.is_empty() && partials.is_empty() {
        return Ok(0);
    }
    let logic_name = target_logic
        .map(String::from)
        .or_else(|| infer_target_logic_name(doc));

    std::fs::create_dir_all(out_dir)?;
    let mut count = 0;
    for desc in partitions {
        let partial = compile_partial(doc, &desc.name, logic_name.as_deref())?;
        let dest = out_dir.join(format!("{}.json", desc.name));
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let encoded = serde_json::to_string(&partial)?;
        std::fs::write(&dest, encoded)?;
        count += 1;
    }
    for desc in partials {
        match desc.kind {
            PartialKind::LazyImageLoader => {
                for img in &desc.images {
                    let dest = out_dir.join(&img.export_rel_path);
                    if let Some(parent) = dest.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::copy(&img.resolved_path, &dest).with_context(|| {
                        format!(
                            "Failed to export lazy image '{}' from '{}' to '{}'",
                            img.key,
                            img.resolved_path.display(),
                            dest.display()
                        )
                    })?;
                    count += 1;
                }
            }
            PartialKind::Section => {
                let partial = compile_partial(doc, &desc.name, logic_name.as_deref())?;
                let dest = out_dir.join(format!("{}.json", desc.name));
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let encoded = serde_json::to_string(&partial)?;
                std::fs::write(&dest, encoded)?;
                count += 1;
            }
        }
    }
    Ok(count)
}

/// Mount lazy on-demand partial JSON and raw image routes onto an Axum router.
/// Each partition/partial is read from disk only when requested!
pub fn mount_partial_routes(
    mut router: axum::Router,
    doc: std::sync::Arc<RuneDocument>,
    target_logic: Option<String>,
) -> axum::Router {
    use axum::{http::StatusCode, routing::get};

    let partitions = extract_partitions(&doc).unwrap_or_default();
    let partials = extract_partials(&doc).unwrap_or_default();
    if partitions.is_empty() && partials.is_empty() {
        return router;
    }

    let logic_name = target_logic.or_else(|| infer_target_logic_name(&doc));
    for desc in partitions {
        let route_path = if desc.url.starts_with('/') {
            desc.url.clone()
        } else {
            format!("/{}", desc.url)
        };
        let doc_ref = doc.clone();
        let name = desc.name.clone();
        let logic_ref = logic_name.clone();
        router = router.route(
            &route_path,
            get(move || {
                let doc_ref = doc_ref.clone();
                let name = name.clone();
                let logic_ref = logic_ref.clone();
                async move {
                    match compile_partial(&doc_ref, &name, logic_ref.as_deref()) {
                        Ok(partial) => match serde_json::to_string(&partial) {
                            Ok(body) => Ok((
                                [(
                                    axum::http::header::CONTENT_TYPE,
                                    "application/json; charset=utf-8",
                                )],
                                body,
                            )),
                            Err(err) => Err((
                                StatusCode::INTERNAL_SERVER_ERROR,
                                format!("Failed to serialize partial '{name}': {err}"),
                            )),
                        },
                        Err(err) => Err((
                            StatusCode::INTERNAL_SERVER_ERROR,
                            format!("Failed to load partial '{name}': {err}"),
                        )),
                    }
                }
            }),
        );
    }

    for desc in partials {
        match desc.kind {
            PartialKind::LazyImageLoader => {
                for img in desc.images {
                    let route_path = if img.url.starts_with('/') {
                        img.url.clone()
                    } else {
                        format!("/{}", img.url)
                    };
                    let file_path = img.resolved_path.clone();
                    let content_type = img.content_type.clone();
                    let key = img.key.clone();
                    router = router.route(
                        &route_path,
                        get(move || {
                            let file_path = file_path.clone();
                            let content_type = content_type.clone();
                            let key = key.clone();
                            async move {
                                match std::fs::read(&file_path) {
                                    Ok(bytes) => Ok((
                                        [(axum::http::header::CONTENT_TYPE, content_type)],
                                        bytes,
                                    )),
                                    Err(err) => Err((
                                        StatusCode::NOT_FOUND,
                                        format!(
                                            "Failed to read lazy image '{key}' from '{}': {err}",
                                            file_path.display()
                                        ),
                                    )),
                                }
                            }
                        }),
                    );
                }
            }
            PartialKind::Section => {
                let route_path = if desc.url.starts_with('/') {
                    desc.url.clone()
                } else {
                    format!("/{}", desc.url)
                };
                let doc_ref = doc.clone();
                let name = desc.name.clone();
                let logic_ref = logic_name.clone();
                router = router.route(
                    &route_path,
                    get(move || {
                        let doc_ref = doc_ref.clone();
                        let name = name.clone();
                        let logic_ref = logic_ref.clone();
                        async move {
                            match compile_partial(&doc_ref, &name, logic_ref.as_deref()) {
                                Ok(partial) => match serde_json::to_string(&partial) {
                                    Ok(body) => Ok((
                                        [(
                                            axum::http::header::CONTENT_TYPE,
                                            "application/json; charset=utf-8",
                                        )],
                                        body,
                                    )),
                                    Err(err) => Err((
                                        StatusCode::INTERNAL_SERVER_ERROR,
                                        format!("Failed to serialize partial '{name}': {err}"),
                                    )),
                                },
                                Err(err) => Err((
                                    StatusCode::INTERNAL_SERVER_ERROR,
                                    format!("Failed to load partial '{name}': {err}"),
                                )),
                            }
                        }
                    }),
                );
            }
        }
    }

    router
}
