use assert_cmd::Command;
use std::fs;
use tempfile::tempdir;

fn vectrune_cmd() -> Command {
    Command::cargo_bin("vectrune").expect("vectrune binary")
}

#[test]
fn retro_check_validates_cavern_hop_example() {
    let output = vectrune_cmd()
        .args([
            "retro",
            "check",
            "examples/games/retro/cavern_hop/cavern_hop.rune",
        ])
        .output()
        .expect("run vectrune retro check");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "retro check failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("Retro check: Cavern Hop"), "{stdout}");
    assert!(
        stdout.contains("Supported chipsets : atari2600, atari800, c64, zxspectrum, nes, amiga, sms, atari7800, pce, genesis, gb, gg, neogeo, snes, gbc, gba"),
        "{stdout}"
    );
    assert!(stdout.contains("<= 3 colors/palette"), "{stdout}");
    assert!(stdout.contains("<= 5 OAM sprites"), "{stdout}");
    assert!(stdout.contains("7 rooms"), "{stdout}");
    assert!(stdout.contains("9 rules"), "{stdout}");
    assert!(stdout.contains("Target setups"), "{stdout}");
    assert!(stdout.contains("@Palette/cave/gb (3 colors)"), "{stdout}");
    assert!(stdout.contains("@Palette/cave/c64 (3 colors)"), "{stdout}");
    assert!(stdout.contains("@Palette/cave/atari800 (3 colors)"), "{stdout}");
    assert!(stdout.contains("@Palette/cave/sms (5 colors)"), "{stdout}");
    assert!(stdout.contains("@Palette/cave/genesis (5 colors)"), "{stdout}");
    assert!(stdout.contains("@Hud/status/gb"), "{stdout}");
    assert!(stdout.contains("@Room/level_1/genesis"), "{stdout}");
    assert!(stdout.contains("@Sprite/hero/idle/16bit"), "{stdout}");
    assert!(stdout.contains("@Sprite/hero/idle/c64"), "{stdout}");
    assert!(stdout.contains("@Sprite/hero/idle/atari800"), "{stdout}");
}

/// The emulator suite must name every chipset Cavern Hop claims to support, plus the web preview,
/// so a newly supported target cannot be left untested without anyone noticing.
#[test]
fn cavern_hop_retro_suite_covers_every_supported_target() {
    fn list_after(src: &str, key: &str) -> std::collections::BTreeSet<String> {
        let line = src
            .lines()
            .find(|l| l.trim_start().starts_with(key))
            .unwrap_or_else(|| panic!("missing `{key}`"));
        let (_, list) = line.split_once('[').unwrap();
        list.trim_end()
            .trim_end_matches(']')
            .split(',')
            .map(|s| s.trim().to_string())
            .collect()
    }
    let dir = "examples/games/retro/cavern_hop";
    let game = fs::read_to_string(format!("{dir}/cavern_hop.rune")).unwrap();
    let suite = fs::read_to_string(format!("{dir}/cavern_hop.retro.test.rune")).unwrap();
    let mut expected = list_after(&game, "supported =");
    expected.insert("web".to_string());
    assert_eq!(list_after(&suite, "targets ="), expected);
}

#[test]
fn retro_check_enforces_nes_palette_limit() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("too_many_colors.rune");
    fs::write(
        &file,
        r##"
@App
name = Too Many Colors
type = retro
supported = [nes, genesis]

@Palette/main
colors = {
    ".": "transparent",
    "a": "#111111",
    "b": "#222222",
    "c": "#333333",
    "d": "#444444"
}

@Sprite/hero
palette = main
size = [8, 8]
pixels:
    "aaaaaaaa"
    "bbbbbbbb"
    "cccccccc"
    "dddddddd"
    "aaaaaaaa"
    "bbbbbbbb"
    "cccccccc"
    "dddddddd"

@Room/r1
legend = {}
grid:
    "........"
"##,
    )
    .unwrap();

    let output = vectrune_cmd()
        .args(["retro", "check"])
        .arg(&file)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("4 non-transparent colors") && stderr.contains("limit of 3"),
        "expected NES palette limit error, got:\n{stderr}"
    );
}

#[test]
fn retro_check_rejects_disallowed_web_and_shader_sections() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("bad_section.rune");
    fs::write(
        &file,
        r#"
@App
name = Bad Retro
type = retro
supported = [genesis]

@Shader/bloom
code = "wgsl"
"#,
    )
    .unwrap();

    let output = vectrune_cmd()
        .args(["retro", "check"])
        .arg(&file)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("@Shader/bloom") && stderr.contains("not supported in @App type = retro"),
        "unexpected stderr:\n{stderr}"
    );
}

#[test]
fn retro_build_rejects_unsupported_chipset_for_game() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("nes_only.rune");
    fs::write(
        &file,
        r##"
@App
name = NES Only
type = retro
supported = [nes]

@Palette/p
colors = {".": "transparent", "a": "#ffffff"}

@Sprite/s
palette = p
size = [8, 8]
pixels:
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"

@Room/r1
legend = {}
grid:
    "........"
"##,
    )
    .unwrap();
    let output = vectrune_cmd()
        .args(["retro", "build"])
        .arg(&file)
        .args(["--chipset", "amiga"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("does not include 'amiga'"),
        "unexpected stderr:\n{stderr}"
    );
}

#[test]
fn retro_build_gives_clear_missing_toolchain_instructions() {
    let dir = tempdir().unwrap();
    let output = vectrune_cmd()
        .env("PATH", "")
        .env("VECTRUNE_HOME", dir.path())
        .env_remove("VECTRUNE_LLVM_MOS")
        .args([
            "retro",
            "build",
            "examples/games/retro/cavern_hop/cavern_hop.rune",
            "--chipset",
            "nes",
            "-o",
        ])
        .arg(dir.path().join("cavern.nes"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Missing NES toolchain (llvm-mos)")
            && stderr.contains("vectrune retro toolchain install nes"),
        "expected helpful install instructions, got:\n{stderr}"
    );
}

#[test]
fn retro_toolchain_status_and_emulators_commands_succeed() {
    let dir = tempdir().unwrap();
    let status_out = vectrune_cmd()
        .env("PATH", "")
        .env("VECTRUNE_HOME", dir.path())
        .args(["retro", "toolchain", "status"])
        .output()
        .unwrap();
    assert!(status_out.status.success());
    let stdout = String::from_utf8_lossy(&status_out.stdout);
    assert!(stdout.contains("vectrune retro toolchain install nes"), "{stdout}");

    let emu_out = vectrune_cmd()
        .args(["retro", "emulators", "--chipset", "nes"])
        .output()
        .unwrap();
    assert!(emu_out.status.success());
    let emu_stdout = String::from_utf8_lossy(&emu_out.stdout);
    assert!(emu_stdout.contains("Mesen") && emu_stdout.contains("FCEUX"), "{emu_stdout}");
}

#[test]
fn retro_toolchain_install_shows_repo_details_and_respects_no_gate() {
    let dir = tempdir().unwrap();
    let out = vectrune_cmd()
        .env("VECTRUNE_HOME", dir.path())
        .args(["retro", "toolchain", "install", "nes", "--latest"])
        .write_stdin("n\n")
        .output()
        .unwrap();

    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("https://github.com/llvm-mos/llvm-mos-sdk"),
        "expected repo URL in plan:\n{stdout}"
    );
    assert!(
        stdout.contains("Inspect release"),
        "expected clickable release link in plan:\n{stdout}"
    );
    assert!(
        stdout.contains("Proceed with downloading llvm-mos from GitHub? [y/N]:"),
        "expected Yes/No prompt:\n{stdout}"
    );
    assert!(
        stdout.contains("Cancelled. Nothing was downloaded or modified."),
        "expected clean cancellation:\n{stdout}"
    );
    assert!(!dir.path().join("toolchains").join("llvm-mos").exists());
}

#[test]
fn retro_build_nes_emit_c_generates_complete_nes_project() {
    let dir = tempdir().unwrap();
    let out_dir = dir.path().join("nes_c");
    let output = vectrune_cmd()
        .args([
            "retro",
            "build",
            "examples/games/retro/cavern_hop/cavern_hop.rune",
            "--chipset",
            "nes",
            "--emit-c",
        ])
        .arg(&out_dir)
        .output()
        .unwrap();

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "retro build --emit-c failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("Emitted NES C project for Cavern Hop"), "{stdout}");

    let hal = fs::read_to_string(out_dir.join("retro_hal_nes.c")).unwrap();
    let data = fs::read_to_string(out_dir.join("game_data.h")).unwrap();
    let main = fs::read_to_string(out_dir.join("game_main.c")).unwrap();

    assert!(hal.contains("retro_oam_dma_commit"));
    assert!(hal.contains("retro_play_apu_sfx"));
    assert!(data.contains("__attribute__((used, retain, section(\".chr_rom\")))"));
    assert!(data.contains("RETRO_CHR_ROM[8192]"));
    assert!(data.contains("RETRO_MENU_TITLE \"CAVERN HOP\""));
    assert!(data.contains("RETRO_ROOM_COUNT 7"));
    assert!(data.contains("RETRO_MUSIC_COUNT 4"));
    assert!(data.contains("anim_tiles"));
    assert!(main.contains("score += 10;"));
    assert!(main.contains("RETRO_BTN_SELECT"));
    assert!(main.contains("stomped = 1;"));
    assert!(main.contains("advance_level();"));
    assert!(main.contains("select_music("));
    assert!(main.contains("step_music();"));
    assert!(main.contains("entities[j].active = 0;"));
    assert!(main.contains("retro_play_apu_sfx("));
}

#[test]
fn retro_build_genesis_and_snes_emit_c_generate_complete_projects() {
    let dir = tempdir().unwrap();

    // 1. Genesis (--emit-c on cavern_hop.rune)
    let gen_dir = dir.path().join("gen_c");
    let gen_out = vectrune_cmd()
        .args([
            "retro",
            "build",
            "examples/games/retro/cavern_hop/cavern_hop.rune",
            "--chipset",
            "genesis",
            "--emit-c",
        ])
        .arg(&gen_dir)
        .output()
        .unwrap();
    assert!(
        gen_out.status.success(),
        "genesis --emit-c failed:\n{}",
        String::from_utf8_lossy(&gen_out.stderr)
    );
    let gen_data = fs::read_to_string(gen_dir.join("game_data.h")).unwrap();
    let gen_main = fs::read_to_string(gen_dir.join("main.c")).unwrap();
    assert!(gen_data.contains("RETRO_GEN_BG_TILES"));
    assert!(gen_main.contains("SYS_doVBlankProcess()"));
    assert!(gen_main.contains("score += 10;"));
    assert!(gen_dir.join("retro_hal_genesis.c").is_file());

    // 2. SNES (--emit-c on a 3-chipset game)
    let snes_proj = dir.path().join("snes_proj");
    fs::create_dir_all(&snes_proj).unwrap();
    for f in ["art.rune", "actors.rune", "music.rune", "rooms.rune"] {
        fs::copy(
            format!("examples/games/retro/cavern_hop/{f}"),
            snes_proj.join(f),
        )
        .unwrap();
    }
    let snes_src = snes_proj.join("snes_game.rune");
    let cavern = fs::read_to_string("examples/games/retro/cavern_hop/cavern_hop.rune").unwrap();
    fs::write(
        &snes_src,
        cavern.replace(
            "supported = [atari2600, atari800, c64, zxspectrum, nes, amiga, sms, atari7800, pce, genesis, gb, gg, neogeo, snes, gbc, gba]",
            "supported = [nes, genesis, snes]",
        ),
    )
    .unwrap();
    let snes_dir = dir.path().join("snes_c");
    let snes_out = vectrune_cmd()
        .args(["retro", "build"])
        .arg(&snes_src)
        .args(["--chipset", "snes", "--emit-c"])
        .arg(&snes_dir)
        .output()
        .unwrap();
    assert!(
        snes_out.status.success(),
        "snes --emit-c failed:\n{}",
        String::from_utf8_lossy(&snes_out.stderr)
    );
    let snes_data = fs::read_to_string(snes_dir.join("game_data.h")).unwrap();
    let snes_main = fs::read_to_string(snes_dir.join("main.c")).unwrap();
    let snes_mk = fs::read_to_string(snes_dir.join("Makefile")).unwrap();
    assert!(snes_data.contains("RETRO_SNES_BG_TILES"));
    let snes_hal = fs::read_to_string(snes_dir.join("retro_hal_snes.c")).unwrap();
    assert!(snes_hal.contains("WaitForVBlank()"));
    assert!(snes_main.contains("score += 10;"));
    assert!(snes_mk.contains("snes_rules"));
}

#[test]
fn retro_tiers_1_2_3_emit_c_and_gbdk_installer_gate() {
    let dir = tempdir().unwrap();

    // Verify GBDK-2020 installer shows repo + release inspection link and respects No gate.
    let gb_install = vectrune_cmd()
        .env("VECTRUNE_HOME", dir.path())
        .args(["retro", "toolchain", "install", "gb", "--latest"])
        .write_stdin("n\n")
        .output()
        .unwrap();
    assert!(gb_install.status.success());
    let gb_stdout = String::from_utf8_lossy(&gb_install.stdout);
    assert!(gb_stdout.contains("https://github.com/gbdk-2020/gbdk-2020"), "{gb_stdout}");
    assert!(gb_stdout.contains("Cancelled. Nothing was downloaded or modified."), "{gb_stdout}");

    // Build a multi-tier game supporting Tier 1, Tier 2, and Tier 3 targets (using <= 8 OAM for C64/Atari800).
    let multi_proj = dir.path().join("multi_proj");
    fs::create_dir_all(&multi_proj).unwrap();
    for f in ["art.rune", "music.rune", "rooms.rune"] {
        fs::copy(
            format!("examples/games/retro/cavern_hop/{f}"),
            multi_proj.join(f),
        )
        .unwrap();
    }
    let actors_src = fs::read_to_string("examples/games/retro/cavern_hop/actors.rune").unwrap();
    fs::write(
        multi_proj.join("actors.rune"),
        actors_src
            .replace("max_instances = 10", "max_instances = 1")
            .replace("max_instances = 3", "max_instances = 1")
            .replace("max_instances = 2", "max_instances = 1"),
    )
    .unwrap();
    let cavern = fs::read_to_string("examples/games/retro/cavern_hop/cavern_hop.rune").unwrap();
    let multi = cavern.replace(
        "supported = [atari2600, atari800, c64, zxspectrum, nes, amiga, sms, atari7800, pce, genesis, gb, gg, neogeo, snes, gbc, gba]",
        "supported = [nes, atari2600, c64, zxspectrum, pce, atari7800, atari800, gb, gbc, sms, gg, gba, neogeo, amiga]",
    );
    let multi_src = multi_proj.join("all_tiers.rune");
    fs::write(&multi_src, multi).unwrap();

    for (chipset, expected_marker) in [
        ("atari2600", "TIA_WSYNC"),
        ("c64", "VIC_BORDER"),
        ("zxspectrum", "ZX_ATTR_RAM"),
        ("pce", "retro_pce_wait_vblank()"),
        ("atari7800", "MARIA_MSTAT"),
        ("atari800", "ANTIC_VCOUNT"),
        ("gb", "wait_vbl_done()"),
        ("gbc", "cpu_fast();"),
        ("sms", "wait_vbl_done()"),
        ("gg", "wait_vbl_done()"),
        ("gba", "REG_DISPCNT"),
        ("neogeo", "REG_LSPCMODE"),
        ("amiga", "CUSTOM_VHPOSR"),
    ] {
        let out_dir = dir.path().join(format!("out_{chipset}"));
        let out = vectrune_cmd()
            .args(["retro", "build"])
            .arg(&multi_src)
            .args(["--chipset", chipset, "--emit-c"])
            .arg(&out_dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "tier --emit-c failed for {chipset}:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let main_c = fs::read_to_string(out_dir.join("main.c")).unwrap();
        assert!(
            main_c.contains(expected_marker),
            "expected '{expected_marker}' in {chipset} main.c"
        );
    }
}

#[test]
fn retro_check_enforces_scroll_none_viewport_and_work_ram_budgets() {
    let dir = tempdir().unwrap();

    // 1. A 24-tile-wide room with scroll = none exceeds Game Boy's 20x18 viewport.
    let too_wide = dir.path().join("gb_too_wide.rune");
    fs::write(
        &too_wide,
        r##"
@App
name = Too Wide GB
type = retro
supported = [gb]

@Palette/p
colors = {".": "transparent", "a": "#ffffff"}

@Sprite/s
palette = p
size = [8, 8]
pixels:
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"

@Room/r1
scroll = none
legend = {}
grid:
    "........................"
"##,
    )
    .unwrap();

    let out = vectrune_cmd()
        .args(["retro", "check"])
        .arg(&too_wide)
        .output()
        .unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("scroll = none") && stderr.contains("20x18 tiles"),
        "expected GB viewport error, got:\n{stderr}"
    );

    // 2. Too many @Logic state variables exceed NES's 2048-byte Work RAM budget.
    let too_much_ram = dir.path().join("nes_ram_overflow.rune");
    let mut state_lines = String::new();
    for i in 0..220 {
        state_lines.push_str(&format!("    var_{i} = 0\n"));
    }
    fs::write(
        &too_much_ram,
        format!(
            r##"
@App
name = RAM Overflow
type = retro
supported = [nes]

@Palette/p
colors = {{".": "transparent", "a": "#ffffff"}}

@Sprite/s
palette = p
size = [8, 8]
pixels:
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"

@Logic/main
state:
{state_lines}

@Room/r1
scroll = none
legend = {{}}
grid:
    "........"
"##
        ),
    )
    .unwrap();

    let ram_out = vectrune_cmd()
        .args(["retro", "check"])
        .arg(&too_much_ram)
        .output()
        .unwrap();
    assert!(!ram_out.status.success());
    let ram_stderr = String::from_utf8_lossy(&ram_out.stderr);
    assert!(
        ram_stderr.contains("Estimated Work RAM") && ram_stderr.contains("2048 bytes"),
        "expected NES Work RAM budget error, got:\n{ram_stderr}"
    );
}

#[test]
fn retro_emulators_status_and_install_gate() {
    let status = vectrune_cmd()
        .args(["retro", "emulators", "status", "--chipset", "gb"])
        .output()
        .unwrap();
    assert!(status.status.success());
    let stdout = String::from_utf8_lossy(&status.stdout);
    assert!(stdout.contains("Vectrune Retro Emulator Status"), "{stdout}");
    assert!(stdout.contains("sameboy"), "{stdout}");
    assert!(stdout.contains("mesen"), "{stdout}");

    // Verify `emulators install fceux` shows package manager & homepage and respects No gate.
    let install = vectrune_cmd()
        .env("PATH", "")
        .args(["retro", "emulators", "install", "fceux"])
        .write_stdin("n\n")
        .output()
        .unwrap();
    assert!(
        install.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&install.stderr)
    );
    let inst_out = String::from_utf8_lossy(&install.stdout);
    // On macOS/Linux/Windows where fceux isn't already installed in /Applications, it shows the plan + cancels.
    if !inst_out.contains("is already installed") {
        assert!(inst_out.contains("https://fceux.com"), "{inst_out}");
        assert!(inst_out.contains("Package manager"), "{inst_out}");
        assert!(inst_out.contains("Cancelled. Nothing was installed."), "{inst_out}");
    }

    // Verify `emulators install ares` shows package manager & homepage (including winget on Windows) and respects No gate.
    let install_ares = vectrune_cmd()
        .env("PATH", "")
        .args(["retro", "emulators", "install", "ares"])
        .write_stdin("n\n")
        .output()
        .unwrap();
    assert!(
        install_ares.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&install_ares.stderr)
    );
    let ares_out = String::from_utf8_lossy(&install_ares.stdout);
    if !ares_out.contains("is already installed") {
        assert!(ares_out.contains("https://ares-emu.net"), "{ares_out}");
        assert!(ares_out.contains("Package manager"), "{ares_out}");
        assert!(ares_out.contains("Cancelled. Nothing was installed."), "{ares_out}");
    }
}

#[test]
fn retro_web_aot_preview_works_via_dash_o_html_and_retro_web() {
    let dir = tempdir().unwrap();

    // 1. `vectrune cavern_hop.rune -o html`
    let html_out = vectrune_cmd()
        .args([
            "examples/games/retro/cavern_hop/cavern_hop.rune",
            "-o",
            "html",
        ])
        .output()
        .unwrap();
    assert!(
        html_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&html_out.stderr)
    );
    let html = String::from_utf8_lossy(&html_out.stdout);
    assert!(html.contains("<!DOCTYPE html>"), "missing doctype");
    assert!(html.contains("retro-web AOT"), "missing badge");
    assert!(html.contains("state.score += 10;"), "missing AOT rule");
    assert!(html.contains("cave/gb"), "missing GB palette override");
    assert!(html.contains("cave/genesis"), "missing Genesis palette override");
    assert!(html.contains("level_1/genesis"), "missing Genesis 40-tile room override");
    assert!(html.contains("hero/idle/16bit"), "missing 16-bit sprite override");
    assert!(html.contains("animFrames"), "missing sprite animation frames");
    assert!(html.contains("ym2612"), "missing Genesis FM synth");
    assert!(html.contains("spc700"), "missing SNES echo synth");
    assert!(html.contains("chunkyPixels"), "missing C64/Atari 2:1 pixel mode");
    assert!(html.contains("cave_theme/16bit"), "missing 16-bit music override");
    assert!(html.contains("drawParallaxBackdrop"), "missing 16-bit parallax");
    assert!(html.contains("data-btn=\"select\""), "missing select pause control");
    assert!(html.contains("ERA_THEMES"), "missing per-console outer webpage themes");
    assert!(html.contains("btn-crt"), "missing CRT filter toggle");
    assert!(html.contains("btn-tv"), "missing 4:3 classic TV scale toggle");
    assert!(html.contains("\"defaultChipset\":\"atari2600\""), "should start at earliest year (1977)");
    assert!(html.contains("\"year\":1977"), "missing 1977 Atari 2600 timeline entry");
    assert!(html.contains("\"id\":\"zxspectrum\""), "missing 1982 ZX Spectrum timeline entry");

    // 2. `vectrune retro build ... --chipset gb -o <file.html>`
    let gb_html = dir.path().join("cavern_gb.html");
    let build_out = vectrune_cmd()
        .args([
            "retro",
            "build",
            "examples/games/retro/cavern_hop/cavern_hop.rune",
            "--chipset",
            "gb",
            "-o",
        ])
        .arg(&gb_html)
        .output()
        .unwrap();
    assert!(
        build_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&build_out.stderr)
    );
    let gb_contents = fs::read_to_string(&gb_html).unwrap();
    assert!(gb_contents.contains("\"defaultChipset\":\"gb\""));
}

#[test]
fn retro_web_emu_status_and_install_web_gate() {
    let dir = tempdir().unwrap();

    // 1. `emulators status` shows `web-emu` entry.
    let status = vectrune_cmd()
        .env("VECTRUNE_HOME", dir.path())
        .args(["retro", "emulators", "status"])
        .output()
        .unwrap();
    assert!(status.status.success());
    let stdout = String::from_utf8_lossy(&status.stdout);
    assert!(stdout.contains("web-emu"), "{stdout}");
    assert!(stdout.contains("install-web"), "{stdout}");

    // 2. `emulators install-web` shows EmulatorJS GitHub repo + respects No gate.
    let install = vectrune_cmd()
        .env("VECTRUNE_HOME", dir.path())
        .args(["retro", "emulators", "install-web"])
        .write_stdin("n\n")
        .output()
        .unwrap();
    assert!(install.status.success());
    let inst_out = String::from_utf8_lossy(&install.stdout);
    assert!(
        inst_out.contains("https://github.com/EmulatorJS/EmulatorJS"),
        "{inst_out}"
    );
    assert!(
        inst_out.contains("Cancelled. Nothing was downloaded or installed."),
        "{inst_out}"
    );
}

#[test]
fn test_retro_atari2600_needs_its_own_single_screen_rooms() {
    let dir = tempdir().unwrap();
    for f in ["art.rune", "music.rune", "actors.rune", "rooms.rune", "cavern_hop.rune"] {
        fs::copy(format!("examples/games/retro/cavern_hop/{f}"), dir.path().join(f)).unwrap();
    }
    let build = |label: &str| {
        let out_dir = dir.path().join(label);
        let out = vectrune_cmd()
            .args(["retro", "build"])
            .arg(dir.path().join("cavern_hop.rune"))
            .args(["--chipset", "atari2600", "--emit-c"])
            .arg(&out_dir)
            .output()
            .unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned(), out_dir)
    };
    let rooms_path = dir.path().join("rooms.rune");
    let rooms = fs::read_to_string(&rooms_path).unwrap();

    let (ok, err, out_dir) = build("cut");
    assert!(ok, "{err}");
    let data = fs::read_to_string(out_dir.join("game_data.h")).unwrap();
    assert!(data.contains("#define RETRO_LEVELS 3"), "only the 20x10 levels ship");

    // Two objects in one row cannot be drawn.
    fs::write(&rooms_path, rooms.replace(".P........^.........", ".P...o....^.........")).unwrap();
    let (ok, err, _) = build("crowded");
    assert!(!ok && err.contains("one object per row"), "{err}");

    // Without any Atari 2600 rooms the error says what to add.
    fs::write(&rooms_path, rooms.replace("/atari2600\n", "/zxspectrum\n")).unwrap();
    let (ok, err, _) = build("none");
    assert!(!ok && err.contains("20x10 @Room/<name>/atari2600"), "{err}");
}

#[test]
fn test_retro_run_web_serves_the_rom() {
    use std::io::{BufRead, BufReader, Read, Write};

    let dir = tempdir().unwrap();
    let rom = dir.path().join("game.a26");
    fs::write(&rom, [0xEAu8; 4096]).unwrap();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_vectrune"))
        .args(["retro", "run"])
        .arg(&rom)
        .args(["--web", "--cdn", "--port", "0"])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // Lines end at EOF if the server dies, so this cannot hang on a crash.
    let addr = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
        .find_map(|l| Some(l.split("http://").nth(1)?.split('/').next()?.to_string()));
    let fetch = |addr: &str, path: &str| -> std::io::Result<Vec<u8>> {
        let mut conn = std::net::TcpStream::connect(addr)?;
        write!(conn, "GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n")?;
        let mut body = Vec::new();
        conn.read_to_end(&mut body)?;
        Ok(body)
    };
    let replies = addr.as_deref().map(|a| (fetch(a, "/"), fetch(a, "/game.a26")));
    let _ = child.kill();
    let _ = child.wait();

    let (page, served) = replies.expect("the web emulator server did not start");
    assert!(String::from_utf8_lossy(&page.unwrap()).contains("atari2600"));
    assert!(served.unwrap().ends_with(&[0xEA; 4096]));
}

/// The Rules Course plays through bridges, stomps, coins, doors, and spikes in an emulator
/// (`vectrune retro test tests/fixtures/retro/rules_course/rules_course.retro.test.rune`).
/// This is the part that needs no emulator: every console's game must contain those rules.
#[test]
fn rules_course_reaches_every_console() {
    let dir = tempdir().unwrap();
    for chipset in ["gb", "gbc", "sms", "gg", "pce", "genesis", "snes", "gba", "c64"] {
        let out_dir = dir.path().join(chipset);
        let out = vectrune_cmd()
            .args(["retro", "build", "tests/fixtures/retro/rules_course/rules_course.rune"])
            .args(["--chipset", chipset, "--emit-c"])
            .arg(&out_dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "{chipset}:\n{}", String::from_utf8_lossy(&out.stderr));
        let main_c = fs::read_to_string(out_dir.join("main.c")).unwrap();
        for needed in ["score += 888;", "stomped = 1;", "level_req = 1;", "step_enemy(Entity *e", "One-way tiles", "VICTORY", "player_hp == 0"] {
            assert!(main_c.contains(needed), "{chipset} main.c is missing `{needed}`");
        }
    }
}
