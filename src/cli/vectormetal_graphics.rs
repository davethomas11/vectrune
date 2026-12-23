use std::{collections::BTreeMap, fs, path::PathBuf, process::Command};

use anyhow::{bail, ensure, Context, Result};
use clap::ArgMatches;
#[path = "../../runtime/vectormetal-graphics/config.rs"]
pub(crate) mod config;
use config::{Buffer, Config, Pipeline, Shader, Step, Window};

fn write_web_output(output: &std::path::Path, body: &str) -> Result<()> {
    use std::io::Write;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent)
        .with_context(|| format!("preparing {}", output.display()))?;
    file.write_all(body.as_bytes())
        .with_context(|| format!("writing {}", output.display()))?;
    file.persist_noclobber(output).with_context(|| {
        format!(
            "publishing {} (output must not already exist)",
            output.display()
        )
    })?;
    Ok(())
}

pub(super) fn build_web(config: &Config, args: &ArgMatches) -> Result<()> {
    let output = args.get_one::<PathBuf>("output").expect("output required");
    write_web_output(output, &web_module(config)?)
}

pub(crate) fn web_module(config: &Config) -> Result<String> {
    let json = serde_json::to_string(config)?;
    Ok(format!(
        "const config = {};\n{}\nexport function mount(canvas, options) {{ return mountProgram(canvas, config, options); }}",
        json,
        include_str!("../../runtime/vectormetal-graphics/web.js")
    ))
}

pub(crate) fn shared_web_module(config: &Config, runtime_url: &str) -> Result<String> {
    let json = serde_json::to_string(config)?.replace('<', "\\u003c");
    let filename = runtime_url
        .rsplit('/')
        .next()
        .context("missing VectorMetal runtime filename")?;
    let url = serde_json::to_string(&format!("./{filename}"))?.replace('<', "\\u003c");
    Ok(format!("import {{ mountProgram }} from {url};\nconst config = {json};\nexport function mount(canvas, options) {{ return mountProgram(canvas, config, options); }}\n"))
}

pub(super) fn build_web_loader(args: &ArgMatches) -> Result<()> {
    let output = args.get_one::<PathBuf>("output").expect("output required");
    write_web_output(
        output,
        include_str!("../../runtime/vectormetal-graphics/web-loader.js"),
    )
}

struct Section {
    path: String,
    values: BTreeMap<String, String>,
    blocks: BTreeMap<String, Vec<String>>,
}

pub fn is_graphics(source: &str) -> bool {
    source.lines().any(|line| line.trim() == "@Window")
}

fn sections(source: &str) -> Result<Vec<Section>> {
    let mut result: Vec<Section> = Vec::new();
    let mut block: Option<String> = None;
    for (index, line) in source.lines().enumerate() {
        let text = line.trim();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        if line.starts_with('@') {
            result.push(Section {
                path: text[1..].to_string(),
                values: BTreeMap::new(),
                blocks: BTreeMap::new(),
            });
            block = None;
            continue;
        }
        let section = result
            .last_mut()
            .with_context(|| format!("line {}: expected section", index + 1))?;
        if line.starts_with(char::is_whitespace) {
            let key = block
                .as_ref()
                .with_context(|| format!("line {}: unexpected indentation", index + 1))?;
            section.blocks.get_mut(key).unwrap().push(text.to_string());
        } else if let Some(key) = text.strip_suffix(':') {
            ensure!(
                !section.blocks.contains_key(key) && !section.values.contains_key(key),
                "duplicate key {key} in @{}",
                section.path
            );
            section.blocks.insert(key.to_string(), Vec::new());
            block = Some(key.to_string());
        } else {
            let (key, value) = text
                .split_once('=')
                .with_context(|| format!("line {}: expected KEY = VALUE", index + 1))?;
            let key = key.trim().to_string();
            ensure!(
                !section.values.contains_key(&key) && !section.blocks.contains_key(&key),
                "duplicate key {key} in @{}",
                section.path
            );
            section.values.insert(key, value.trim().to_string());
            block = None;
        }
    }
    Ok(result)
}

fn keys(s: &Section, values: &[&str], blocks: &[&str]) -> Result<()> {
    for key in s.values.keys() {
        ensure!(
            values.contains(&key.as_str()),
            "unknown option {key} in @{}",
            s.path
        );
    }
    for key in s.blocks.keys() {
        ensure!(
            blocks.contains(&key.as_str()),
            "unknown block {key} in @{}",
            s.path
        );
    }
    Ok(())
}
fn required<'a>(s: &'a Section, key: &str) -> Result<&'a str> {
    s.values
        .get(key)
        .map(String::as_str)
        .with_context(|| format!("@{} requires {key}", s.path))
}
fn number(s: &Section, key: &str, default: u32, max: u32) -> Result<u32> {
    let n = s
        .values
        .get(key)
        .map(|v| v.parse::<u32>())
        .transpose()
        .with_context(|| format!("invalid {key} in @{}", s.path))?
        .unwrap_or(default);
    ensure!(n > 0 && n <= max, "@{} {key} must be 1..{max}", s.path);
    Ok(n)
}
fn named<'a>(path: &'a str, prefix: &str) -> Result<&'a str> {
    let name = path.strip_prefix(prefix).context("invalid section")?;
    ensure!(super::identifier(name), "invalid section name {name}");
    Ok(name)
}

pub fn compile(source: &str) -> Result<Config> {
    compile_with_growable_buffers(source, &[])
}

/// Compile with runtime-sized storage arrays for host-managed growable buffers.
pub fn compile_with_growable_buffers(source: &str, growable: &[&str]) -> Result<Config> {
    let sections = sections(source)?;
    let mut names = std::collections::HashSet::new();
    for s in &sections {
        ensure!(names.insert(&s.path), "duplicate section @{}", s.path);
    }
    let app = sections
        .iter()
        .find(|s| s.path == "App")
        .context("missing @App")?;
    keys(app, &["type"], &[])?;
    ensure!(
        required(app, "type")?.eq_ignore_ascii_case("vectormetal"),
        "expected type = vectormetal"
    );
    let window = sections
        .iter()
        .find(|s| s.path == "Window")
        .context("missing @Window")?;
    keys(window, &["title", "width", "height"], &[])?;
    let mut config = Config {
        window: Window {
            title: window
                .values
                .get("title")
                .cloned()
                .unwrap_or_else(|| "VectorMetal".to_string()),
            width: number(window, "width", 1280, 8192)?,
            height: number(window, "height", 720, 8192)?,
        },
        buffers: vec![],
        targets: vec![],
        shaders: vec![],
        pipelines: vec![],
        frame: vec![],
    };
    for s in sections.iter().filter(|s| s.path.starts_with("Buffer/")) {
        let name = named(&s.path, "Buffer/")?;
        keys(s, &["count"], &["fields"])?;
        let fields = s.blocks.get("fields").context("buffer requires fields:")?;
        ensure!(
            !fields.is_empty() && fields.len() <= 32,
            "buffer requires 1..32 fields"
        );
        let mut stride = 0;
        let mut alignment = 4;
        let mut parsed = vec![];
        let mut used = std::collections::HashSet::new();
        for field in fields {
            let (key, ty) = field.split_once('=').context("expected FIELD = TYPE")?;
            let (key, ty) = (key.trim(), ty.trim());
            ensure!(
                super::identifier(key) && used.insert(key),
                "invalid or duplicate field {key}"
            );
            let (align, size) = match ty {
                "f32" | "u32" | "i32" => (4, 4),
                "vec2f" => (8, 8),
                "vec3f" => (16, 12),
                "vec4f" | "vec4u" => (16, 16),
                _ => bail!("unsupported GPU field type {ty}"),
            };
            alignment = alignment.max(align);
            stride = (stride + align - 1) / align * align + size;
            parsed.push((key.to_string(), ty.to_string()));
        }
        stride = (stride + alignment - 1) / alignment * alignment;
        let count = number(s, "count", 1, 1_000_000)?;
        ensure!(
            u64::from(count) * u64::from(stride) <= 128 * 1024 * 1024,
            "buffer exceeds 128 MiB"
        );
        config.buffers.push(Buffer {
            name: name.to_string(),
            count,
            stride,
            fields: parsed,
        });
    }
    ensure!(
        config.buffers.len() <= 4,
        "at most four storage buffers are supported"
    );
    for section in sections.iter().filter(|s| s.path.starts_with("Target/")) {
        let name = named(&section.path, "Target/")?;
        keys(section, &[], &[])?;
        config.targets.push(name.to_owned());
    }
    ensure!(
        config.targets.len() <= 1,
        "at most one render target is supported"
    );
    let mut prelude = String::from("struct Frame { resolution: vec2f, time: f32, delta: f32, pointer: vec2f, pressed: u32, index: u32, scroll: f32, scroll_velocity: f32, }\n@group(0) @binding(0) var<uniform> frame: Frame;\n");
    for (index, buffer) in config.buffers.iter().enumerate() {
        prelude.push_str(&format!("struct VM_{} {{\n", buffer.name));
        for (field, ty) in &buffer.fields {
            prelude.push_str(&format!("{field}: {ty},\n"));
        }
        let array = if growable.contains(&buffer.name.as_str()) {
            format!("array<VM_{}>", buffer.name)
        } else {
            format!("array<VM_{}, {}>", buffer.name, buffer.count)
        };
        prelude.push_str(&format!("}}\nconst {}_count: u32 = {}u;\n@group(0) @binding({}) var<storage, read_write> {}: {};\n", buffer.name, buffer.count, index + 1, buffer.name, array));
    }
    for (index, name) in config.targets.iter().enumerate() {
        prelude.push_str(&format!(
            "@group(0) @binding({}) var target_{}: texture_2d<f32>;\n",
            config.buffers.len() + index + 1,
            name
        ));
    }
    // Render shaders use read-only storage; compute shaders use the writable declaration.
    for s in sections.iter().filter(|s| s.path.starts_with("Shader/")) {
        let name = named(&s.path, "Shader/")?;
        keys(s, &[], &["code"])?;
        let body = s
            .blocks
            .get("code")
            .context("shader requires code:")?
            .join("\n");
        ensure!(!body.is_empty(), "shader code cannot be empty");
        let text = format!("{prelude}{body}");
        let module = naga::front::wgsl::parse_str(&text)
            .map_err(|e| anyhow::anyhow!("@Shader/{name}: {}", e.emit_to_string(&text)))?;
        let compute = module
            .entry_points
            .iter()
            .any(|e| e.stage == naga::ShaderStage::Compute);
        ensure!(
            !compute
                || module
                    .entry_points
                    .iter()
                    .all(|e| e.stage == naga::ShaderStage::Compute),
            "compute and render entry points must use separate @Shader sections"
        );
        let text = if compute {
            text
        } else {
            format!(
                "{}{body}",
                prelude.replace("var<storage, read_write>", "var<storage, read>")
            )
        };
        let module = naga::front::wgsl::parse_str(&text)
            .map_err(|e| anyhow::anyhow!("@Shader/{name}: {}", e.emit_to_string(&text)))?;
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .map_err(|e| anyhow::anyhow!("@Shader/{name}: {}", e.emit_to_string(&text)))?;
        config.shaders.push(Shader {
            name: name.to_string(),
            source: text,
        });
    }
    for s in sections.iter().filter(|s| s.path.starts_with("Pipeline/")) {
        let name = named(&s.path, "Pipeline/")?;
        keys(
            s,
            &[
                "shader",
                "compute",
                "vertex",
                "fragment",
                "blend",
                "depth",
                "target",
                "texture",
                "vertices",
                "instances",
            ],
            &[],
        )?;
        let shader_name = required(s, "shader")?;
        let shader = config
            .shaders
            .iter()
            .position(|p| p.name == shader_name)
            .with_context(|| format!("unknown pipeline shader {shader_name}"))?;
        let compute = s.values.get("compute").cloned();
        let vertex = s
            .values
            .get("vertex")
            .cloned()
            .unwrap_or_else(|| "vs_main".to_string());
        let fragment = s
            .values
            .get("fragment")
            .cloned()
            .unwrap_or_else(|| "fs_main".to_string());
        let blend = s
            .values
            .get("blend")
            .cloned()
            .unwrap_or_else(|| "replace".to_string());
        ensure!(
            ["replace", "alpha", "additive"].contains(&blend.as_str()),
            "unsupported blend mode {blend}"
        );
        let depth_mode = s.values.get("depth").map(String::as_str).unwrap_or("none");
        let (depth, depth_equal) = match depth_mode {
            "none" => (false, false),
            "less" => (true, false),
            "equal" => (true, true),
            other => bail!("unsupported depth mode {other}"),
        };
        let target_index = |key: &str| -> Result<Option<usize>> {
            s.values
                .get(key)
                .map(|name| {
                    config
                        .targets
                        .iter()
                        .position(|target| target == name)
                        .with_context(|| format!("unknown render target {name}"))
                })
                .transpose()
        };
        let target = target_index("target")?;
        let texture = target_index("texture")?;
        ensure!(
            target.is_none() || target != texture,
            "a pipeline cannot sample its render target"
        );
        if compute.is_some() {
            ensure!(
                [
                    "vertex",
                    "fragment",
                    "blend",
                    "depth",
                    "target",
                    "texture",
                    "vertices",
                    "instances"
                ]
                .iter()
                .all(|key| !s.values.contains_key(*key)),
                "compute pipeline cannot have render options"
            );
        }
        let module = naga::front::wgsl::parse_str(&config.shaders[shader].source)?;
        let info = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)?;
        let mut bindings = std::collections::BTreeSet::new();
        let entries: Vec<_> = if let Some(entry) = &compute {
            vec![(entry, naga::ShaderStage::Compute)]
        } else {
            vec![
                (&vertex, naga::ShaderStage::Vertex),
                (&fragment, naga::ShaderStage::Fragment),
            ]
        };
        for (entry, stage) in entries {
            let index = module
                .entry_points
                .iter()
                .position(|e| &e.name == entry && e.stage == stage)
                .with_context(|| format!("pipeline {name} missing {stage:?} entry {entry}"))?;
            if stage == naga::ShaderStage::Compute {
                let [x, y, z] = module.entry_points[index].workgroup_size;
                ensure!(
                    x > 0
                        && y > 0
                        && z > 0
                        && x <= 256
                        && y <= 256
                        && z <= 64
                        && u64::from(x) * u64::from(y) * u64::from(z) <= 256,
                    "compute pipeline {name} exceeds portable workgroup limits (256 invocations)"
                );
                ensure!(
                    module.entry_points[index]
                        .workgroup_size_overrides
                        .is_none(),
                    "compute workgroup overrides are not supported"
                );
            }
            let function = info.get_entry_point(index);
            for (handle, global) in module.global_variables.iter() {
                if let Some(binding) = &global.binding {
                    ensure!(
                        binding.group == 0
                            && binding.binding as usize <= config.buffers.len() + config.targets.len(),
                        "custom shader bindings are not supported; use @Buffer and frame"
                    );
                    if !function[handle].is_empty() {
                        if binding.binding as usize > config.buffers.len() {
                            ensure!(
                                texture == Some(binding.binding as usize - config.buffers.len() - 1),
                                "pipeline {name} must declare the texture it samples"
                            );
                        }
                        bindings.insert(binding.binding);
                    }
                }
            }
        }
        if let Some(texture) = texture {
            ensure!(
                bindings.contains(&((config.buffers.len() + texture + 1) as u32)),
                "pipeline {name} must use its declared texture"
            );
        }
        config.pipelines.push(Pipeline {
            name: name.to_string(),
            shader,
            compute,
            vertex,
            fragment,
            blend,
            depth,
            depth_equal,
            target,
            texture,
            vertices: number(s, "vertices", 3, 1_000_000)?,
            instances: number(s, "instances", 1, 1_000_000)?,
            bindings: bindings.into_iter().collect(),
        });
    }
    let pass = sections
        .iter()
        .find(|s| s.path == "Pass/frame")
        .context("missing @Pass/frame")?;
    keys(pass, &[], &["run"])?;
    for line in pass
        .blocks
        .get("run")
        .context("@Pass/frame requires run:")?
    {
        let words: Vec<_> = line.split_whitespace().collect();
        let (name, groups) = match words.as_slice() {
            ["draw", name] => (*name, None),
            ["dispatch", name, groups] => (
                *name,
                Some(groups.parse::<u32>().context("invalid dispatch count")?),
            ),
            _ => bail!("expected draw PIPELINE or dispatch PIPELINE GROUPS"),
        };
        let pipeline = config
            .pipelines
            .iter()
            .position(|p| p.name == name)
            .with_context(|| format!("unknown pipeline {name}"))?;
        ensure!(
            groups.is_some() == config.pipelines[pipeline].compute.is_some(),
            "pipeline {name} used with wrong command"
        );
        config.frame.push(if let Some(groups) = groups {
            ensure!(
                groups > 0 && groups <= 65535,
                "dispatch groups must be 1..65535"
            );
            Step::Dispatch { pipeline, groups }
        } else {
            Step::Draw { pipeline }
        });
    }
    ensure!(
        config.frame.iter().any(|s| matches!(s, Step::Draw { .. })),
        "frame must contain a draw command"
    );
    let mut rendered_targets = std::collections::BTreeSet::new();
    let mut depth_written = false;
    for step in &config.frame {
        if let Step::Draw { pipeline } = step {
            let pipeline = &config.pipelines[*pipeline];
            ensure!(
                !pipeline.depth_equal || depth_written,
                "depth = equal requires an earlier depth-writing draw"
            );
            if pipeline.depth && !pipeline.depth_equal {
                depth_written = true;
            }
            if let Some(texture) = pipeline.texture {
                ensure!(
                    rendered_targets.contains(&texture),
                    "render target must be drawn before it is sampled"
                );
            }
            if let Some(target) = pipeline.target {
                rendered_targets.insert(target);
            }
        }
    }
    for s in &sections {
        ensure!(
            matches!(s.path.as_str(), "App" | "Window" | "Pass/frame")
                || ["Buffer/", "Target/", "Shader/", "Pipeline/"]
                    .iter()
                    .any(|prefix| s.path.starts_with(prefix)),
            "unsupported graphics section @{}",
            s.path
        );
    }
    Ok(config)
}

pub(super) fn build(
    config: &Config,
    args: &ArgMatches,
    progress: &super::BuildProgress,
) -> Result<()> {
    build_with_program(config, args, progress, None)
}

pub(in crate::cli) fn build_guppie(
    config: &Config,
    args: &ArgMatches,
    program: &str,
    progress: &super::BuildProgress,
) -> Result<()> {
    build_with_program(config, args, progress, Some(program))
}

fn build_with_program(
    config: &Config,
    args: &ArgMatches,
    progress: &super::BuildProgress,
    program: Option<&str>,
) -> Result<()> {
    let target = args.get_one::<String>("target").unwrap();
    let arch = args.get_one::<String>("arch").unwrap();
    let triple = match (target.as_str(), arch.as_str()) {
        ("macos", "arm64") => "aarch64-apple-darwin",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("linux", "arm64") => "aarch64-unknown-linux-gnu",
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("windows", "arm64") => "aarch64-pc-windows-msvc",
        ("windows", "x86_64") => {
            if cfg!(all(target_os = "windows", target_env = "gnu")) {
                "x86_64-pc-windows-gnu"
            } else {
                "x86_64-pc-windows-msvc"
            }
        }
        _ => unreachable!("clap validates target"),
    };
    let output = std::path::absolute(args.get_one::<PathBuf>("output").unwrap())?;
    let parent = output
        .parent()
        .context("output requires a parent directory")?;
    progress.step("Preparing graphics runtime and embedded shaders");
    let workspace = tempfile::Builder::new()
        .prefix(".vectormetal-graphics-")
        .tempdir_in(parent)?;
    fs::write(
        workspace.path().join("Cargo.toml"),
        include_str!("../../runtime/vectormetal-graphics/Cargo.toml"),
    )?;
    fs::write(
        workspace.path().join("Cargo.lock"),
        include_str!("../../runtime/vectormetal-graphics/Cargo.lock"),
    )?;
    let graphics = include_str!("../../runtime/vectormetal-graphics/main.rs");
    if let Some(program) = program {
        fs::write(workspace.path().join("main.rs"), program)?;
        fs::write(workspace.path().join("graphics.rs"), graphics)?;
        for (name, contents) in [
            (
                "lifecycle.rs",
                include_str!("../../runtime/guppie/native.rs"),
            ),
            ("host.rs", include_str!("../../runtime/guppie/host.rs")),
            ("persistence.rs", include_str!("../../runtime/guppie/persistence.rs")),
            ("audio.rs", include_str!("../../runtime/guppie/audio.rs")),
            ("tone.rs", include_str!("../../src/apps/pixel/tone.rs")),
            (
                "native_audio.rs",
                include_str!("../../src/apps/pixel/native_audio.rs"),
            ),
            (
                "native_audio/output.rs",
                include_str!("../../src/apps/pixel/native_audio/output.rs"),
            ),
            (
                "rune-native-audio.js",
                include_str!("../../runtime/rune-web/dist/rune-native-audio.js"),
            ),
            (
                "rune-guppie-audio.js",
                include_str!("../../runtime/rune-web/dist/rune-guppie-audio.js"),
            ),
            ("gpu_ui.rs", include_str!("../../runtime/guppie/gpu_ui.rs")),
            ("window.rs", include_str!("../../runtime/guppie/window.rs")),
        ] {
            let path = workspace.path().join(name);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(path, contents)?;
        }
    } else {
        fs::write(workspace.path().join("main.rs"), graphics)?;
    }
    fs::write(
        workspace.path().join("config.rs"),
        include_str!("../../runtime/vectormetal-graphics/config.rs"),
    )?;
    fs::write(
        workspace.path().join("upload.rs"),
        include_str!("../../runtime/vectormetal-graphics/upload.rs"),
    )?;
    fs::write(
        workspace.path().join("app.json"),
        serde_json::to_vec(config)?,
    )?;
    let cache = std::env::current_dir()?.join("target/vectormetal-graphics");
    fs::create_dir_all(&cache)?;
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(cache.join("build.lock"))?;
    progress.step("Waiting for graphics build cache");
    lock.lock().context("locking graphics build cache")?;
    progress.step(format!(
        "Compiling and linking GPU executable for {triple} with Cargo"
    ));
    let mut compiler = Command::new("cargo");
    compiler
        .args([
            "build",
            "--locked",
            "--quiet",
            "--release",
            "--target",
            triple,
            "--manifest-path",
        ])
        .arg(workspace.path().join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", &cache);
    if program.is_some() {
        compiler.args(["--features", "native-audio"]);
    }
    let status = progress.run_compiler(&mut compiler).context(
        "starting Cargo; graphics builds require Rust, the target toolchain and platform SDK",
    )?;
    ensure!(
        status.success(),
        "graphics build failed; install Rust target {triple} and a compatible linker/SDK"
    );
    let built = cache.join(triple).join(if target == "windows" {
        "release/vectormetal-graphics.exe"
    } else {
        "release/vectormetal-graphics"
    });
    progress.step("Validating executable architecture");
    super::validate_binary(&built, target, arch)?;
    progress.step(format!("Publishing {}", output.display()));
    let staging = workspace.path().join("program");
    fs::copy(&built, &staging)?;
    super::publish_binary(&staging, &output, args.get_flag("force"))?;
    progress.finish();
    println!("Built {}", output.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRIANGLE: &str = include_str!("../../examples/vectormetal/graphics/triangle.rune");
    const STARS: &str = include_str!("../../examples/vectormetal/graphics/starfield.rune");

    #[test]
    fn validates_examples_and_reflects_used_bindings() {
        let triangle = compile(TRIANGLE).unwrap();
        assert_eq!(triangle.pipelines[0].bindings, [0]);
        let stars = compile(STARS).unwrap();
        assert_eq!(stars.buffers[0].stride, 16);
        assert_eq!(stars.buffers[0].count, 24000);
        assert_eq!(stars.pipelines[0].bindings, [0, 1]);
        assert_eq!(stars.pipelines[1].bindings, [0]);
        assert_eq!(stars.pipelines[2].bindings, [0, 1]);
        assert!(matches!(stars.frame[0], Step::Dispatch { groups: 375, .. }));
        let unused = TRIANGLE.replace(
            "@Shader/Triangle",
            "@Buffer/unused\ncount = 1\nfields:\n    position = vec4f\n\n@Shader/Triangle",
        );
        let config = compile(&unused).unwrap();
        assert_eq!(config.pipelines[0].bindings, [0]);
        let depth = compile(include_str!(
            "../../examples/vectormetal/graphics/depth.rune"
        ))
        .unwrap();
        assert!(depth.pipelines[0].depth && !depth.pipelines[1].depth && depth.pipelines[2].depth);
        assert!(triangle.pipelines.iter().all(|pipeline| !pipeline.depth));
    }

    #[test]
    fn rejects_invalid_configuration_and_shaders() {
        for source in [
            TRIANGLE.replace("width = 960", "width = 0"),
            TRIANGLE.replace("width = 960", "width = 9000"),
            TRIANGLE.replace("width = 960", "width = 960\nwidth = 900"),
            TRIANGLE.replace("width = 960", "unknown = 960"),
            TRIANGLE.replace("shader = Triangle", "shader = Missing"),
            TRIANGLE.replace("vertices = 3", "vertices = 0"),
            TRIANGLE.replace("vertices = 3", "blend = magic"),
            TRIANGLE.replace("vertices = 3", "depth = magic"),
            TRIANGLE.replace("draw Triangle", "dispatch Triangle 1"),
            TRIANGLE.replace("draw Triangle", "draw Missing"),
            TRIANGLE.replace("draw Triangle", ""),
            TRIANGLE.replace(
                "@Shader/Triangle",
                "@Program\nrun:\n    exit 0\n@Shader/Triangle",
            ),
            TRIANGLE.replace("return vec4f(vertex.color, 1.0);", "return nonexistent;"),
            TRIANGLE.replace("shader = Triangle", "shader = Triangle\nvertex = missing"),
            STARS.replace("count = 24000", "count = 0"),
            STARS.replace("position = vec4f", "position = magic"),
            STARS.replace("@workgroup_size(64)", "@workgroup_size(512)"),
            STARS.replace("dispatch Update 375", "dispatch Update 0"),
            STARS.replace("dispatch Update 375", "dispatch Update 65536"),
            STARS.replace("dispatch Update 375", "draw Update"),
            STARS.replace("compute = update", "compute = missing"),
            STARS.replace("compute = update", "compute = update\ndepth = less"),
        ] {
            assert!(
                compile(&source).is_err(),
                "unexpectedly accepted graphics source"
            );
        }
    }

    #[test]
    fn validates_binding_free_shader_and_buffer_alignment() {
        let source = TRIANGLE
            .replace("let angle = frame.time * 0.3;", "let angle = 0.0;")
            .replace("frame.resolution.y / frame.resolution.x", "1.0")
            .replace("@Shader/Triangle", "@Buffer/data\ncount = 2\nfields:\n    first = vec3f\n    second = f32\n    third = vec2f\n\n@Shader/Triangle");
        let config = compile(&source).unwrap();
        assert!(config.pipelines[0].bindings.is_empty());
        assert_eq!(config.buffers[0].stride, 32);
    }
}
