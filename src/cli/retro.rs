//! `vectrune retro` CLI subcommands: check, build, run, toolchain, emulators.

use crate::apps::retro::{
    chipset::Chipset,
    emulator,
    gbdk_codegen,
    genesis_codegen,
    nes_assets,
    nes_codegen,
    parse_and_validate,
    pce_codegen,
    snes_codegen,
    test_runner,
    tier1_codegen,
    tier3_codegen,
    toolchain,
    web_emu,
    web_preview,
};
use anyhow::{bail, ensure, Context, Result};
use clap::{value_parser, Arg, ArgAction, ArgMatches, Command};
use std::fs;
use std::path::PathBuf;

struct BuildProgress {
    spinner: super::spinner::Spinner,
    label: String,
}

impl BuildProgress {
    fn new(chipset: Chipset) -> Result<Self> {
        Ok(Self {
            spinner: super::ai::progress_spinner(String::new())?,
            label: format!("Retro ({})", chipset.id()),
        })
    }

    fn step(&self, message: impl AsRef<str>) {
        let message = format!("{}: {}", self.label, message.as_ref());
        self.spinner.set_message(message.clone());
        if self.spinner.is_hidden() {
            eprintln!("{message}");
        }
    }

    fn done_step(&self, message: impl AsRef<str>) {
        self.spinner.suspend(|| {
            eprintln!("  [ok] {}: {}", self.label, message.as_ref());
        });
    }

    fn finish(&self) {
        self.spinner.finish_and_clear();
    }
}

impl Drop for BuildProgress {
    fn drop(&mut self) {
        self.finish();
    }
}

fn format_rom_size(path: &std::path::Path) -> String {
    match fs::metadata(path) {
        Ok(meta) => {
            let bytes = meta.len();
            if bytes >= 1024 {
                format!("{} KB ({} bytes)", bytes / 1024, bytes)
            } else {
                format!("{bytes} bytes")
            }
        }
        Err(_) => "unknown size".to_string(),
    }
}

pub fn command() -> Command {
    let chipset_values: Vec<&'static str> = Chipset::ALL_IDS.to_vec();
    let mut install_values = chipset_values.clone();
    install_values.push("all");

    Command::new("retro")
        .about("Build and run classic console ROMs (NES, Genesis, SNES, C64, PCE, Atari, GB/GBC, SMS/GG, GBA, Neo Geo, Amiga)")
        .subcommand_required(true)
        .subcommand(
            Command::new("check")
                .about("Validate a @App type = retro .rune game against its supported chipset budgets")
                .arg(
                    Arg::new("source")
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                ),
        )
        .subcommand(
            Command::new("build")
                .about("Compile a .rune retro game into a classic console ROM")
                .arg(
                    Arg::new("source")
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                )
                .arg(
                    Arg::new("chipset")
                        .long("chipset")
                        .short('c')
                        .required(true)
                        .value_parser(chipset_values.clone())
                        .help("Target console chipset (nes, genesis, snes, c64, pce, atari7800, atari800, gb, gbc, sms, gg, gba, neogeo, amiga)"),
                )
                .arg(
                    Arg::new("output")
                        .short('o')
                        .long("output")
                        .value_parser(value_parser!(PathBuf))
                        .help("Output ROM file path"),
                )
                .arg(
                    Arg::new("force")
                        .short('f')
                        .long("force")
                        .action(ArgAction::SetTrue)
                        .help("Overwrite an existing output ROM"),
                )
                .arg(
                    Arg::new("emit-c")
                        .long("emit-c")
                        .value_name("DIR")
                        .value_parser(value_parser!(PathBuf))
                        .help("Write generated C + tilemap sources into DIR (works even without the cross-compiler)"),
                )
                .arg(
                    Arg::new("cdn")
                        .long("cdn")
                        .action(ArgAction::SetTrue)
                        .help("Use public cdn.emulatorjs.org WASM cores when exporting -o web-emu"),
                ),
        )
        .subcommand(
            Command::new("pictures")
                .about("Draw every @Picture as each console shows it, side by side in one PNG")
                .arg(Arg::new("source").required(true).value_parser(value_parser!(PathBuf)))
                .arg(Arg::new("chipset").long("chipset").short('c').help("Only these consoles, such as nes,snes"))
                .arg(Arg::new("only").long("only").help("Only these pictures, such as meadow,sewer"))
                .arg(Arg::new("tock").long("tock").action(ArgAction::SetTrue).help("Draw the second beat of moving pictures"))
                .arg(
                    Arg::new("output")
                        .short('o')
                        .long("output")
                        .required(true)
                        .value_parser(value_parser!(PathBuf))
                        .help("Output PNG file path"),
                ),
        )
        .subcommand(
            Command::new("web")
                .about("Export a standalone retro-web AOT HTML5 playable preview (no console toolchain needed)")
                .arg(
                    Arg::new("source")
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                )
                .arg(
                    Arg::new("chipset")
                        .long("chipset")
                        .short('c')
                        .value_parser(chipset_values.clone())
                        .help("Initial chipset selected in the preview switcher"),
                )
                .arg(
                    Arg::new("output")
                        .short('o')
                        .long("output")
                        .value_parser(value_parser!(PathBuf))
                        .help("Output HTML file path (omit to print HTML to stdout)"),
                ),
        )
        .subcommand(
            Command::new("run")
                .about("Boot a built ROM in an installed retro emulator")
                .arg(
                    Arg::new("rom")
                        .required(true)
                        .value_parser(value_parser!(PathBuf))
                        .help("Path to ROM file (.nes, .bin, .sfc, .prg, .pce, .a78, .xex, .gb, .gbc, .sms, .gg, .gba, .neo, .adf)"),
                )
                .arg(
                    Arg::new("chipset")
                        .long("chipset")
                        .short('c')
                        .value_parser(chipset_values.clone())
                        .help("Override chipset detection (useful for .rom files)"),
                )
                .arg(
                    Arg::new("emulator")
                        .long("emulator")
                        .short('e')
                        .help("Preferred emulator id (e.g. mesen, fceux, blastem, ares, sameboy, mgba, vice, atari800, fs-uae, snes9x, retroarch)"),
                )
                .arg(
                    Arg::new("web")
                        .long("web")
                        .action(ArgAction::SetTrue)
                        .help("Boot the ROM in your browser via WebAssembly (retro-web-emu)"),
                )
                .arg(
                    Arg::new("port")
                        .long("port")
                        .default_value("3080")
                        .value_parser(value_parser!(u16))
                        .help("Local HTTP port when using --web (default: 3080)"),
                )
                .arg(
                    Arg::new("cdn")
                        .long("cdn")
                        .action(ArgAction::SetTrue)
                        .help("Load WASM cores from cdn.emulatorjs.org instead of ~/.vectrune/web-emus"),
                ),
        )
        .subcommand(
            Command::new("toolchain")
                .about("Inspect or install classic console compiler toolchains (llvm-mos, GBDK-2020, SGDK, PVSnesLib, devkitARM)")
                .subcommand_required(true)
                .subcommand(
                    Command::new("status")
                        .visible_alias("list")
                        .about("Show detected retro toolchains and install instructions for missing ones"),
                )
                .subcommand(
                    Command::new("install")
                        .about("Install a console toolchain (downloads llvm-mos or GBDK-2020 with inspection & Yes/No gates; shows setup guide for others)")
                        .arg(
                            Arg::new("chipset")
                                .required(true)
                                .value_parser(install_values),
                        )
                        .arg(
                            Arg::new("version")
                                .long("version")
                                .value_name("TAG")
                                .conflicts_with("latest")
                                .help("Install a specific upstream release tag (e.g. v25.03.0)"),
                        )
                        .arg(
                            Arg::new("latest")
                                .long("latest")
                                .action(ArgAction::SetTrue)
                                .conflicts_with("version")
                                .help("Install the latest upstream GitHub release"),
                        )
                        .arg(
                            Arg::new("sha256")
                                .long("sha256")
                                .value_name("HEX")
                                .help("Verify the downloaded archive against an expected 64-char SHA-256 digest"),
                        )
                        .arg(
                            Arg::new("yes")
                                .short('y')
                                .long("yes")
                                .action(ArgAction::SetTrue)
                                .help("Skip interactive Yes/No confirmation prompts"),
                        ),
                ),
        )
        .subcommand(
            Command::new("emulators")
                .about("Inspect installed retro emulators or install one via Homebrew / APT / Flatpak / winget")
                .arg(
                    Arg::new("chipset")
                        .long("chipset")
                        .short('c')
                        .value_parser(chipset_values.clone()),
                )
                .subcommand(
                    Command::new("status")
                        .visible_alias("list")
                        .about("Show [OK] / [MISSING] status of all supported retro emulators")
                        .arg(
                            Arg::new("chipset")
                                .long("chipset")
                                .short('c')
                                .value_parser(chipset_values),
                        ),
                )
                .subcommand(
                    Command::new("install")
                        .about("Install an emulator via your OS package manager (Homebrew, APT/Flatpak, winget) with Yes/No confirmation")
                        .arg(
                            Arg::new("emulator")
                                .required(true)
                                .value_parser(emulator::emulator_ids()),
                        )
                        .arg(
                            Arg::new("yes")
                                .short('y')
                                .long("yes")
                                .action(ArgAction::SetTrue)
                                .help("Skip interactive Yes/No confirmation prompt"),
                        ),
                )
                .subcommand(
                    Command::new("install-web")
                        .about("Download & cache EmulatorJS WebAssembly cores into ~/.vectrune/web-emus for offline `retro run --web`")
                        .arg(
                            Arg::new("version")
                                .long("version")
                                .value_name("TAG")
                                .help("Optional EmulatorJS GitHub release tag"),
                        )
                        .arg(
                            Arg::new("yes")
                                .short('y')
                                .long("yes")
                                .action(ArgAction::SetTrue)
                                .help("Skip interactive Yes/No confirmation prompts"),
                        ),
                ),
        )
        .subcommand(
            Command::new("test")
                .about("Run a declarative .retro.test.rune integration test against compiled ROMs (EmulatorJS WASM) and/or web preview")
                .arg(
                    Arg::new("source")
                        .required(true)
                        .value_parser(value_parser!(PathBuf))
                        .help("Path to .retro.test.rune test specification"),
                )
                .arg(
                    Arg::new("targets")
                        .long("targets")
                        .short('t')
                        .value_name("LIST")
                        .help("Comma-separated override targets (e.g. gb,sms,web)"),
                )
                .arg(
                    Arg::new("cdn")
                        .long("cdn")
                        .action(ArgAction::SetTrue)
                        .help("Force EmulatorJS CDN cores instead of local ~/.vectrune/web-emus"),
                )
                .arg(
                    Arg::new("strict")
                        .long("strict")
                        .action(ArgAction::SetTrue)
                        .help("Fail if any requested target toolchain is not installed"),
                )
                .arg(
                    Arg::new("out")
                        .long("out")
                        .short('o')
                        .value_parser(value_parser!(PathBuf))
                        .help("Directory for screenshots and JSON test report"),
                )
                .arg(
                    Arg::new("runner")
                        .long("runner")
                        .value_parser(value_parser!(PathBuf))
                        .help("Path to Playwright retro_test_runner.py script"),
                ),
        )
}

pub fn run(args: &ArgMatches) -> Result<()> {
    match args.subcommand() {
        Some(("check", sub)) => cmd_check(sub),
        Some(("build", sub)) => cmd_build(sub),
        Some(("web", sub)) => cmd_web(sub),
        Some(("pictures", sub)) => cmd_pictures(sub),
        Some(("run", sub)) => cmd_run(sub),
        Some(("toolchain", sub)) => cmd_toolchain(sub),
        Some(("emulators", sub)) => cmd_emulators(sub),
        Some(("test", sub)) => cmd_test(sub),
        _ => bail!("Unknown retro subcommand"),
    }
}

fn cmd_test(args: &ArgMatches) -> Result<()> {
    let source = args.get_one::<PathBuf>("source").expect("source required");
    let target_filter = args.get_one::<String>("targets").map(|s| {
        s.split(',')
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
    });
    let opts = test_runner::RunRetroTestOptions {
        target_filter,
        use_cdn: args.get_flag("cdn"),
        strict: args.get_flag("strict"),
        artifacts_dir: args.get_one::<PathBuf>("out").cloned(),
        runner_script: args.get_one::<PathBuf>("runner").cloned(),
    };
    test_runner::run_retro_test(source, &opts)
}

fn cmd_check(args: &ArgMatches) -> Result<()> {
    let source = args.get_one::<PathBuf>("source").expect("source required");
    let result = (|| -> Result<_> {
        let doc = crate::rune_parser::load_rune_document_from_path(source)
            .with_context(|| format!("reading {}", source.display()))?;
        parse_and_validate(&doc)
    })();

    let project = match result {
        Ok(project) => project,
        Err(err) => {
            eprintln!("{err:#}");
            eprintln!();
            eprintln!("\x1b[1;31mFAIL\x1b[0m: {}", source.display());
            std::process::exit(1);
        }
    };

    let supported: Vec<&str> = project.supported.iter().map(|c| c.id()).collect();
    println!("Retro check: {}", project.name);
    println!("  Supported chipsets : {}", supported.join(", "));
    println!(
        "  Strictest budget   : {}x{}, <= {} colors/palette, <= {} OAM sprites, {} B Work RAM",
        project.strictest_budget.screen_width,
        project.strictest_budget.screen_height,
        project.strictest_budget.max_colors_per_palette,
        project.strictest_budget.max_hardware_sprites,
        project.strictest_budget.work_ram_bytes
    );
    println!(
        "  Work RAM estimate  : {} / {} bytes",
        project.estimated_ram_bytes,
        project.strictest_budget.work_ram_bytes
    );
    println!(
        "  Assets             : {} palettes, {} tiles ({} 8x8), {} sprites ({} 8x8), {} animations",
        project.assets.palettes.len(),
        project.assets.tiles.len(),
        project.assets.total_bg_8x8_tiles,
        project.assets.sprites.len(),
        project.assets.total_sprite_8x8_tiles,
        project.assets.animations.len()
    );
    println!(
        "  Game structure     : {} rooms, {} actors (max {} OAM), {} rules, {} menus, {} HUDs",
        project.rooms.len(),
        project.actors.len(),
        project.estimated_max_oam,
        project.rules_count,
        project.menus.len(),
        project.huds.len()
    );
    println!(
        "  Audio              : {} sounds, {} music tracks",
        project.sounds.len(),
        project.music.len()
    );
    let any_target_cfg = project.targets.values().any(|c| !c.settings.is_empty());
    if any_target_cfg {
        println!("  Target setups      :");
        for (chipset, cfg) in &project.targets {
            if cfg.settings.is_empty() {
                continue;
            }
            let pairs: Vec<String> = cfg
                .settings
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect();
            println!(
                "    - {:9} [{}] -> {}",
                chipset.id(),
                cfg.sources.join(", "),
                pairs.join(", ")
            );
        }
    }
    if !project.assets.palette_overrides.is_empty()
        || !project.assets.sprite_overrides.is_empty()
        || !project.hud_overrides.is_empty()
        || !project.room_overrides.is_empty()
    {
        let mut overrides = Vec::new();
        for ((name, c), cols) in &project.assets.palette_overrides {
            overrides.push(format!("@Palette/{name}/{} ({cols} colors)", c.id()));
        }
        for (name, cols) in &project.assets.sprite_overrides {
            overrides.push(format!("@Sprite/{name} ({cols} colors)"));
        }
        for (name, c) in &project.hud_overrides {
            overrides.push(format!("@Hud/{name}/{}", c.id()));
        }
        for (name, c) in &project.room_overrides {
            overrides.push(format!("@Room/{name}/{}", c.id()));
        }
        println!("  Scoped overrides   : {}", overrides.join(", "));
    }
    println!();
    println!("\x1b[1;32mOK\x1b[0m");
    Ok(())
}

fn cmd_build(args: &ArgMatches) -> Result<()> {
    let source = args.get_one::<PathBuf>("source").expect("source required");
    let chipset_raw = args
        .get_one::<String>("chipset")
        .expect("chipset required");
    let chipset = Chipset::parse(chipset_raw)?;
    let progress = BuildProgress::new(chipset)?;

    progress.step(format!("Parsing {}", source.display()));
    let doc = crate::rune_parser::load_rune_document_from_path(source)
        .with_context(|| format!("reading {}", source.display()))?;
    progress.done_step(format!("Parsed {}", source.display()));

    progress.step("Validating assets & hardware budgets");
    let project = parse_and_validate(&doc)?;
    progress.done_step(format!(
        "Validated {} ({} rooms, {} actors, {} / {} B RAM)",
        project.name,
        project.rooms.len(),
        project.actors.len(),
        project.estimated_ram_bytes,
        project.strictest_budget.work_ram_bytes
    ));

    ensure!(
        project.supported.contains(&chipset),
        "{} declares supported = [{}], which does not include '{}'. Add '{}' to @App supported to build for this chipset.",
        source.display(),
        project
            .supported
            .iter()
            .map(|c| c.id())
            .collect::<Vec<_>>()
            .join(", "),
        chipset.id(),
        chipset.id()
    );

    let default_output = source.with_extension(chipset.default_rom_extension());
    let output = args.get_one::<PathBuf>("output").unwrap_or(&default_output);
    let emit_c_dir = args.get_one::<PathBuf>("emit-c").map(PathBuf::as_path);

    // Shortcut: `vectrune retro build game.rune --chipset nes -o web` writes `<game>.html` (retro-web).
    if output.as_os_str() == "web"
        || output
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("html"))
    {
        let html_path = if output.as_os_str() == "web" {
            source.with_extension("html")
        } else {
            output.clone()
        };
        progress.step("Compiling retro-web AOT HTML5 preview");
        let html = web_preview::compile_retro_web_html(&doc, Some(chipset))?;
        if let Some(parent) = html_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(&html_path, html)
            .with_context(|| format!("writing {}", html_path.display()))?;
        progress.finish();
        println!(
            "Built retro-web AOT preview {} (default chipset: {})",
            html_path.display(),
            chipset.id()
        );
        println!(
            "Open it in your browser, or serve live with:\n  vectrune {} -o web",
            source.display()
        );
        return Ok(());
    }

    // Shortcut: `vectrune retro build game.rune --chipset nes -o web-emu` builds the ROM and wraps it in a WASM HTML page.
    if output.as_os_str() == "web-emu" {
        let Some(detected) = toolchain::detect(chipset) else {
            progress.finish();
            bail!("{}", toolchain::missing_instructions(chipset));
        };
        let tmp_dir = tempfile::tempdir().context("creating temporary ROM directory")?;
        let tmp_rom = tmp_dir
            .path()
            .join(format!("game.{}", chipset.default_rom_extension()));
        progress.step(format!("Compiling {} ROM with {}", chipset.id(), detected.name));
        match chipset {
            Chipset::Nes => {
                let compiled = nes_assets::compile_nes_game(&doc)?;
                nes_codegen::build_nes_rom(&compiled, &detected, &tmp_rom, emit_c_dir)?;
            }
            Chipset::Genesis => genesis_codegen::build_genesis_rom(&doc, &detected, &tmp_rom, emit_c_dir)?,
            Chipset::Snes => snes_codegen::build_snes_rom(&doc, &detected, &tmp_rom, emit_c_dir)?,
            Chipset::Pce => pce_codegen::build_pce_rom(&doc, &detected, &tmp_rom, emit_c_dir)?,
            Chipset::Atari2600
        | Chipset::C64
        | Chipset::ZxSpectrum
        | Chipset::Atari7800
        | Chipset::Atari800 => {
                tier1_codegen::build_tier1_rom(&doc, chipset, &detected, &tmp_rom, emit_c_dir)?;
            }
            Chipset::Gb | Chipset::Gbc | Chipset::Sms | Chipset::Gg => {
                gbdk_codegen::build_gbdk_rom(&doc, chipset, &detected, &tmp_rom, emit_c_dir)?;
            }
            Chipset::Gba | Chipset::Neogeo | Chipset::Amiga => {
                tier3_codegen::build_tier3_rom(&doc, chipset, &detected, &tmp_rom, emit_c_dir)?;
            }
        }
        let rom_bytes = fs::read(&tmp_rom)?;
        let html_path = source.with_extension("emu.html");
        let html = web_emu::render_web_emu_html(
            &project.name,
            chipset,
            "",
            Some(&rom_bytes),
            web_emu::EMULATORJS_CDN_DATA,
            false,
        );
        fs::write(&html_path, html)?;
        progress.done_step(format!(
            "Bundled {} ROM ({} bytes) into {}",
            chipset.id(),
            rom_bytes.len(),
            html_path.display()
        ));
        progress.finish();
        println!("Built retro-web-emu HTML {}", html_path.display());
        return Ok(());
    }

    if output.exists() && !args.get_flag("force") && emit_c_dir.is_none() {
        bail!(
            "Output {} already exists. Pass --force to overwrite it.",
            output.display()
        );
    }

    match chipset {
        Chipset::Nes => {
            progress.step("Compiling 2bpp CHR-ROM, palettes, rooms, and C runtime");
            let compiled = nes_assets::compile_nes_game(&doc)?;
            progress.done_step(format!(
                "Compiled 2bpp CHR-ROM, {} rooms, {} sounds, {} music tracks into C",
                compiled.rooms.len(),
                compiled.sounds.len(),
                compiled.music.len()
            ));
            if let Some(dir) = emit_c_dir {
                let main_c = nes_codegen::emit_nes_c_project(&compiled, dir)?;
                progress.finish();
                println!(
                    "Emitted NES C project for {} into {} (entry: {})",
                    compiled.name,
                    dir.display(),
                    main_c.display()
                );
                if args.get_one::<PathBuf>("output").is_none() {
                    return Ok(());
                }
            }
            let Some(detected) = toolchain::detect(Chipset::Nes) else {
                progress.finish();
                bail!("{}", toolchain::missing_instructions(Chipset::Nes));
            };
            progress.step(format!("Compiling ROM with {}", detected.name));
            nes_codegen::build_nes_rom(&compiled, &detected, output, emit_c_dir)?;
            progress.done_step(format!("Verified iNES header & CHR bank ({})", format_rom_size(output)));
            progress.finish();
            println!(
                "Built NES ROM {} [{}] using {} ({})",
                output.display(),
                format_rom_size(output),
                detected.name,
                detected.compiler_path.display()
            );
            println!("Play it with:\n  vectrune retro run {}", output.display());
            Ok(())
        }
        Chipset::Genesis => {
            if let Some(dir) = emit_c_dir {
                progress.step("Generating Genesis 4bpp VDP tiles and SGDK C project");
                let main_c = genesis_codegen::emit_genesis_c_project(&doc, dir)?;
                progress.finish();
                println!(
                    "Emitted Genesis (SGDK) C project for {} into {} (entry: {})",
                    project.name,
                    dir.display(),
                    main_c.display()
                );
                if args.get_one::<PathBuf>("output").is_none() {
                    return Ok(());
                }
            }
            let Some(detected) = toolchain::detect(Chipset::Genesis) else {
                progress.finish();
                bail!("{}", toolchain::missing_instructions(Chipset::Genesis));
            };
            progress.step(format!("Compiling Genesis ROM with {}", detected.name));
            genesis_codegen::build_genesis_rom(&doc, &detected, output, emit_c_dir)?;
            progress.finish();
            println!(
                "Built Genesis ROM {} [{}] using {} ({})",
                output.display(),
                format_rom_size(output),
                detected.name,
                detected.compiler_path.display()
            );
            println!("Play it with:\n  vectrune retro run {}", output.display());
            Ok(())
        }
        Chipset::Snes => {
            if let Some(dir) = emit_c_dir {
                progress.step("Generating SNES 4bpp tiles and PVSnesLib C project");
                let main_c = snes_codegen::emit_snes_c_project(&doc, dir)?;
                progress.finish();
                println!(
                    "Emitted SNES (PVSnesLib) C project for {} into {} (entry: {})",
                    project.name,
                    dir.display(),
                    main_c.display()
                );
                if args.get_one::<PathBuf>("output").is_none() {
                    return Ok(());
                }
            }
            let Some(detected) = toolchain::detect(Chipset::Snes) else {
                progress.finish();
                bail!("{}", toolchain::missing_instructions(Chipset::Snes));
            };
            progress.step(format!("Compiling SNES ROM with {}", detected.name));
            snes_codegen::build_snes_rom(&doc, &detected, output, emit_c_dir)?;
            progress.finish();
            println!(
                "Built SNES ROM {} [{}] using {} ({})",
                output.display(),
                format_rom_size(output),
                detected.name,
                detected.compiler_path.display()
            );
            println!("Play it with:\n  vectrune retro run {}", output.display());
            Ok(())
        }
        Chipset::Pce => {
            if let Some(dir) = emit_c_dir {
                progress.step("Generating PC Engine C project");
                let main_c = pce_codegen::emit_pce_c_project(&doc, dir)?;
                progress.finish();
                println!(
                    "Emitted PC Engine C project for {} into {} (entry: {})",
                    project.name,
                    dir.display(),
                    main_c.display()
                );
                if args.get_one::<PathBuf>("output").is_none() {
                    return Ok(());
                }
            }
            let Some(detected) = toolchain::detect(chipset) else {
                progress.finish();
                bail!("{}", toolchain::missing_instructions(chipset));
            };
            progress.step(format!("Compiling pce ROM with {}", detected.name));
            pce_codegen::build_pce_rom(&doc, &detected, output, emit_c_dir)?;
            progress.finish();
            println!(
                "Built pce ROM {} [{}] using {} ({})",
                output.display(),
                format_rom_size(output),
                detected.name,
                detected.compiler_path.display()
            );
            println!("Play it with:\n  vectrune retro run {}", output.display());
            Ok(())
        }
        Chipset::Atari2600
        | Chipset::C64
        | Chipset::ZxSpectrum
        | Chipset::Atari7800
        | Chipset::Atari800 => {
            if let Some(dir) = emit_c_dir {
                progress.step(format!("Generating {} C project", chipset.display_name()));
                let main_c = tier1_codegen::emit_tier1_c_project(&doc, chipset, dir)?;
                progress.finish();
                println!(
                    "Emitted {} C project for {} into {} (entry: {})",
                    chipset.display_name(),
                    project.name,
                    dir.display(),
                    main_c.display()
                );
                if args.get_one::<PathBuf>("output").is_none() {
                    return Ok(());
                }
            }
            let Some(detected) = toolchain::detect(chipset) else {
                progress.finish();
                bail!("{}", toolchain::missing_instructions(chipset));
            };
            progress.step(format!("Compiling {} ROM with {}", chipset.id(), detected.name));
            tier1_codegen::build_tier1_rom(&doc, chipset, &detected, output, emit_c_dir)?;
            progress.finish();
            println!(
                "Built {} ROM {} [{}] using {} ({})",
                chipset.id(),
                output.display(),
                format_rom_size(output),
                detected.name,
                detected.compiler_path.display()
            );
            println!("Play it with:\n  vectrune retro run {}", output.display());
            Ok(())
        }
        Chipset::Gb | Chipset::Gbc | Chipset::Sms | Chipset::Gg => {
            if let Some(dir) = emit_c_dir {
                progress.step(format!("Generating {} GBDK-2020 C project", chipset.id()));
                let main_c = gbdk_codegen::emit_gbdk_c_project(&doc, chipset, dir)?;
                progress.finish();
                println!(
                    "Emitted {} (GBDK-2020) C project for {} into {} (entry: {})",
                    chipset.display_name(),
                    project.name,
                    dir.display(),
                    main_c.display()
                );
                if args.get_one::<PathBuf>("output").is_none() {
                    return Ok(());
                }
            }
            let Some(detected) = toolchain::detect(chipset) else {
                progress.finish();
                bail!("{}", toolchain::missing_instructions(chipset));
            };
            progress.step(format!("Compiling {} ROM with {}", chipset.id(), detected.name));
            gbdk_codegen::build_gbdk_rom(&doc, chipset, &detected, output, emit_c_dir)?;
            progress.finish();
            println!(
                "Built {} ROM {} [{}] using {} ({})",
                chipset.id(),
                output.display(),
                format_rom_size(output),
                detected.name,
                detected.compiler_path.display()
            );
            println!("Play it with:\n  vectrune retro run {}", output.display());
            Ok(())
        }
        Chipset::Gba | Chipset::Neogeo | Chipset::Amiga => {
            if let Some(dir) = emit_c_dir {
                progress.step(format!("Generating {} C project", chipset.display_name()));
                let main_c = tier3_codegen::emit_tier3_c_project(&doc, chipset, dir)?;
                progress.finish();
                println!(
                    "Emitted {} C project for {} into {} (entry: {})",
                    chipset.display_name(),
                    project.name,
                    dir.display(),
                    main_c.display()
                );
                if args.get_one::<PathBuf>("output").is_none() {
                    return Ok(());
                }
            }
            let Some(detected) = toolchain::detect(chipset) else {
                progress.finish();
                bail!("{}", toolchain::missing_instructions(chipset));
            };
            progress.step(format!("Compiling {} ROM with {}", chipset.id(), detected.name));
            tier3_codegen::build_tier3_rom(&doc, chipset, &detected, output, emit_c_dir)?;
            progress.finish();
            println!(
                "Built {} ROM {} [{}] using {} ({})",
                chipset.id(),
                output.display(),
                format_rom_size(output),
                detected.name,
                detected.compiler_path.display()
            );
            println!("Play it with:\n  vectrune retro run {}", output.display());
            Ok(())
        }
    }
}

fn cmd_pictures(args: &ArgMatches) -> Result<()> {
    use crate::apps::retro::picture;
    let source = args.get_one::<PathBuf>("source").expect("source required");
    let out = args.get_one::<PathBuf>("output").expect("output required");
    let doc = crate::rune_parser::load_rune_document_from_path(source)
        .with_context(|| format!("reading {}", source.display()))?;
    let pictures = picture::Pictures::read(&doc)?;
    let chipsets = match args.get_one::<String>("chipset") {
        Some(list) => list.split(',').map(|c| Chipset::parse(c.trim())).collect::<Result<Vec<_>>>()?,
        None => parse_and_validate(&doc)?.supported,
    };
    let ids: Vec<String> = match args.get_one::<String>("only") {
        Some(list) => list.split(',').map(|id| id.trim().to_string()).collect(),
        None => pictures.all.keys().cloned().collect(),
    };
    for id in &ids {
        anyhow::ensure!(pictures.all.contains_key(id), "unknown @Picture/{id}");
    }
    let backdrops = picture::backdrop_ids(&doc);
    let sheet = picture::sheet(&pictures, &ids, &chipsets, args.get_flag("tock"), |c, id| {
        let backdrop = backdrops.contains(id);
        let (cols, rows) = picture::screen(c, backdrop);
        (cols, rows, if backdrop { picture::Keep::Ground } else { picture::Keep::Middle })
    })?;
    fs::write(out, sheet).with_context(|| format!("writing {}", out.display()))?;
    println!("Drew {} pictures for {} consoles in {}", ids.len(), chipsets.len(), out.display());
    Ok(())
}

fn cmd_web(args: &ArgMatches) -> Result<()> {
    let source = args.get_one::<PathBuf>("source").expect("source required");
    let chipset = args
        .get_one::<String>("chipset")
        .map(|s| Chipset::parse(s))
        .transpose()?;
    let doc = crate::rune_parser::load_rune_document_from_path(source)
        .with_context(|| format!("reading {}", source.display()))?;
    let html = web_preview::compile_retro_web_html(&doc, chipset)?;
    if let Some(out) = args.get_one::<PathBuf>("output") {
        if let Some(parent) = out.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(out, html).with_context(|| format!("writing {}", out.display()))?;
        println!("Built retro-web AOT preview {}", out.display());
    } else {
        println!("{html}");
    }
    Ok(())
}

fn cmd_run(args: &ArgMatches) -> Result<()> {
    let rom = args.get_one::<PathBuf>("rom").expect("rom required");
    let chipset = if let Some(raw) = args.get_one::<String>("chipset") {
        Chipset::parse(raw)?
    } else {
        let ext = rom
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        Chipset::from_rom_extension(ext).with_context(|| {
            format!(
                "Could not infer chipset from '{}'. Pass --chipset nes|genesis|snes.",
                rom.display()
            )
        })?
    };
    if args.get_flag("web") {
        let port = *args.get_one::<u16>("port").unwrap_or(&3080);
        let use_cdn = args.get_flag("cdn");
        #[cfg(not(target_arch = "wasm32"))]
        return web_emu::serve_web_emu(rom, chipset, port, use_cdn);
        #[cfg(target_arch = "wasm32")]
        bail!("--web server is not supported on wasm32");
    }
    let preferred = args.get_one::<String>("emulator").map(String::as_str);
    emulator::launch_rom(rom, chipset, preferred)
}

fn cmd_toolchain(args: &ArgMatches) -> Result<()> {
    match args.subcommand() {
        Some(("status", _)) => {
            println!("Vectrune Retro Toolchain Status");
            println!(
                "Managed directory: {}\n",
                toolchain::vectrune_toolchains_dir().display()
            );
            for chipset in Chipset::ALL {
                match toolchain::detect(chipset) {
                    Some(found) => {
                        println!(
                            "[OK]      {:8} -> {} ({})",
                            chipset.id(),
                            found.name,
                            found.compiler_path.display()
                        );
                    }
                    None => {
                        println!(
                            "[MISSING] {:8} -> run `vectrune retro toolchain install {}`",
                            chipset.id(),
                            chipset.id()
                        );
                    }
                }
            }
            Ok(())
        }
        Some(("install", sub)) => {
            let target = sub.get_one::<String>("chipset").expect("chipset required");
            let opts = toolchain::InstallOptions {
                version: sub.get_one::<String>("version").cloned(),
                latest: sub.get_flag("latest"),
                sha256: sub.get_one::<String>("sha256").cloned(),
                assume_yes: sub.get_flag("yes"),
            };
            if target == "all" {
                for chipset in Chipset::ALL {
                    toolchain::install(chipset, &opts)?;
                }
                Ok(())
            } else {
                toolchain::install(Chipset::parse(target)?, &opts)
            }
        }
        _ => bail!("Unknown toolchain subcommand"),
    }
}

fn cmd_emulators(args: &ArgMatches) -> Result<()> {
    match args.subcommand() {
        Some(("status", sub)) => {
            let filter_chipset = sub
                .get_one::<String>("chipset")
                .map(|s| Chipset::parse(s))
                .transpose()?;
            print_emulator_status(filter_chipset);
            Ok(())
        }
        Some(("install", sub)) => {
            let emu = sub.get_one::<String>("emulator").expect("emulator required");
            let assume_yes = sub.get_flag("yes");
            emulator::install_emulator(emu, assume_yes)
        }
        Some(("install-web", sub)) => {
            let version = sub.get_one::<String>("version").map(String::as_str);
            let assume_yes = sub.get_flag("yes");
            web_emu::install_web_emu(version, assume_yes)
        }
        _ => {
            let filter_chipset = args
                .get_one::<String>("chipset")
                .map(|s| Chipset::parse(s))
                .transpose()?;
            print_emulator_status(filter_chipset);

            let chipsets: Vec<Chipset> = match filter_chipset {
                Some(c) => vec![c],
                None => vec![Chipset::Nes, Chipset::Gb, Chipset::Genesis, Chipset::Snes],
            };
            println!();
            for chipset in chipsets {
                println!("{}", emulator::format_emulator_recommendations(chipset));
            }
            Ok(())
        }
    }
}

fn print_emulator_status(filter_chipset: Option<Chipset>) {
    println!("Vectrune Retro Emulator Status ({})\n", std::env::consts::OS);
    for spec in emulator::EMULATORS {
        if let Some(c) = filter_chipset {
            if !spec.chipsets.contains(&c) {
                continue;
            }
        }
        let systems: Vec<&str> = spec.chipsets.iter().map(|c| c.id()).collect();
        match emulator::detect_one(spec) {
            Some(found) => {
                println!(
                    "[OK]      {:10} ({}) -> {}",
                    spec.id,
                    systems.join(", "),
                    found.executable.display()
                );
            }
            None => {
                println!(
                    "[MISSING] {:10} ({}) -> run `vectrune retro emulators install {}`",
                    spec.id,
                    systems.join(", "),
                    spec.id
                );
            }
        }
    }
    println!();
    match web_emu::local_data_dir() {
        Some(dir) => println!(
            "[OK]      web-emu    (all 14 chipsets, WASM) -> {}",
            dir.display()
        ),
        None => println!(
            "[MISSING] web-emu    (all 14 chipsets, WASM) -> run `vectrune retro emulators install-web` (or pass `--web --cdn`)"
        ),
    }
}
