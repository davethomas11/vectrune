//! Retro console emulator detection, status reporting, cross-platform installation
//! (macOS Homebrew, Linux APT/Flatpak, Windows winget), and ROM launching.

use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::toolchain::{
    compute_sha256_hex, extract_zip_safely, validate_zip_entries, vectrune_toolchains_dir,
};
use anyhow::{bail, Context, Result};
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const MESEN_REPO_URL: &str = "https://github.com/SourMesen/Mesen2";
pub const MESEN_RELEASES_API: &str =
    "https://api.github.com/repos/SourMesen/Mesen2/releases/latest";

pub fn vectrune_emulators_dir() -> PathBuf {
    vectrune_toolchains_dir()
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("emulators")
}

pub fn mesen_install_dir() -> PathBuf {
    vectrune_emulators_dir().join("mesen")
}

#[derive(Debug, Clone, Copy)]
pub struct PackageCommand {
    pub manager: &'static str,
    pub program: &'static str,
    pub args: &'static [&'static str],
}

impl PackageCommand {
    pub fn display_command(&self) -> String {
        if self.args.is_empty() {
            self.program.to_string()
        } else {
            format!("{} {}", self.program, self.args.join(" "))
        }
    }
}

#[derive(Debug, Clone)]
pub struct EmulatorSpec {
    pub id: &'static str,
    pub display_name: &'static str,
    pub chipsets: &'static [Chipset],
    pub binaries: &'static [&'static str],
    pub macos_apps: &'static [&'static str],
    pub notes: &'static str,
    pub macos_install: &'static str,
    pub linux_install: &'static str,
    pub windows_install: &'static str,
    pub macos_cmd: Option<PackageCommand>,
    pub linux_apt_cmd: Option<PackageCommand>,
    pub linux_flatpak_cmd: Option<PackageCommand>,
    pub windows_winget_cmd: Option<PackageCommand>,
    pub homepage: &'static str,
}

#[derive(Debug, Clone)]
pub struct DetectedEmulator {
    pub spec: &'static EmulatorSpec,
    pub executable: PathBuf,
    pub is_macos_bundle: bool,
}

pub const EMULATORS: &[EmulatorSpec] = &[
    EmulatorSpec {
        id: "mesen",
        display_name: "Mesen",
        chipsets: &[
            Chipset::Nes,
            Chipset::Snes,
            Chipset::Pce,
            Chipset::Gb,
            Chipset::Gbc,
            Chipset::Sms,
            Chipset::Gg,
            Chipset::Gba,
        ],
        binaries: &["mesen", "Mesen"],
        macos_apps: &["/Applications/Mesen.app"],
        notes: "High-accuracy multi-system emulator (NES, SNES, PCE, GB/GBC, SMS/GG, GBA) with built-in debugger.",
        macos_install: "vectrune retro emulators install mesen  (downloads from https://github.com/SourMesen/Mesen2/releases)",
        linux_install: "vectrune retro emulators install mesen  (downloads from https://github.com/SourMesen/Mesen2/releases)",
        windows_install: "vectrune retro emulators install mesen  (downloads from https://github.com/SourMesen/Mesen2/releases)",
        macos_cmd: None,
        linux_apt_cmd: None,
        linux_flatpak_cmd: None,
        windows_winget_cmd: None,
        homepage: "https://github.com/SourMesen/Mesen2",
    },
    EmulatorSpec {
        id: "ares",
        display_name: "ares",
        chipsets: &[
            Chipset::Nes,
            Chipset::Genesis,
            Chipset::Snes,
            Chipset::Pce,
            Chipset::Atari7800,
            Chipset::Gb,
            Chipset::Gbc,
            Chipset::Sms,
            Chipset::Gg,
            Chipset::Gba,
            Chipset::Neogeo,
        ],
        binaries: &["ares"],
        macos_apps: &["/Applications/ares.app"],
        notes: "Preservation-focused multi-system emulator covering NES, Genesis, SNES, PCE, Atari 7800, GB/GBC, SMS/GG, GBA, and Neo Geo.",
        macos_install: "brew install --cask ares-emulator  (or https://ares-emu.net)",
        linux_install: "flatpak install flathub dev.ares.ares",
        windows_install: "winget install -e --id ares-emulator.ares  (or https://ares-emu.net/download)",
        macos_cmd: Some(PackageCommand {
            manager: "Homebrew",
            program: "brew",
            args: &["install", "--cask", "ares-emulator"],
        }),
        linux_apt_cmd: None,
        linux_flatpak_cmd: Some(PackageCommand {
            manager: "Flatpak",
            program: "flatpak",
            args: &["install", "-y", "flathub", "dev.ares.ares"],
        }),
        windows_winget_cmd: Some(PackageCommand {
            manager: "winget",
            program: "winget",
            args: &["install", "-e", "--id", "ares-emulator.ares"],
        }),
        homepage: "https://ares-emu.net",
    },
    EmulatorSpec {
        id: "fceux",
        display_name: "FCEUX",
        chipsets: &[Chipset::Nes],
        binaries: &["fceux"],
        macos_apps: &["/Applications/fceux.app", "/Applications/FCEUX.app"],
        notes: "Fast, lightweight NES emulator with hex editor, nametable viewer, and TAS tools.",
        macos_install: "brew install fceux",
        linux_install: "sudo apt-get install -y fceux  (or flatpak install flathub com.fceux.FCEUX)",
        windows_install: "winget install -e --id FCEUX.FCEUX",
        macos_cmd: Some(PackageCommand {
            manager: "Homebrew",
            program: "brew",
            args: &["install", "fceux"],
        }),
        linux_apt_cmd: Some(PackageCommand {
            manager: "APT",
            program: "sudo",
            args: &["apt-get", "install", "-y", "fceux"],
        }),
        linux_flatpak_cmd: Some(PackageCommand {
            manager: "Flatpak",
            program: "flatpak",
            args: &["install", "-y", "flathub", "com.fceux.FCEUX"],
        }),
        windows_winget_cmd: Some(PackageCommand {
            manager: "winget",
            program: "winget",
            args: &["install", "-e", "--id", "FCEUX.FCEUX"],
        }),
        homepage: "https://fceux.com",
    },
    EmulatorSpec {
        id: "blastem",
        display_name: "BlastEm",
        chipsets: &[Chipset::Genesis],
        binaries: &["blastem"],
        macos_apps: &["/Applications/BlastEm.app"],
        notes: "Cycle-accurate Sega Genesis / Mega Drive emulator with GDB & VDP debugging.",
        macos_install: "Download from https://www.retrodev.com/blastem/",
        linux_install: "sudo apt-get install -y blastem  (or https://www.retrodev.com/blastem/)",
        windows_install: "Download from https://www.retrodev.com/blastem/",
        macos_cmd: None,
        linux_apt_cmd: Some(PackageCommand {
            manager: "APT",
            program: "sudo",
            args: &["apt-get", "install", "-y", "blastem"],
        }),
        linux_flatpak_cmd: None,
        windows_winget_cmd: None,
        homepage: "https://www.retrodev.com/blastem/",
    },
    EmulatorSpec {
        id: "sameboy",
        display_name: "SameBoy",
        chipsets: &[Chipset::Gb, Chipset::Gbc],
        binaries: &["sameboy"],
        macos_apps: &["/Applications/SameBoy.app"],
        notes: "Highly accurate Game Boy and Game Boy Color emulator with built-in debugger.",
        macos_install: "brew install --cask sameboy",
        linux_install: "flatpak install flathub io.github.LIJI32.SameBoy",
        windows_install: "Download from https://sameboy.github.io/downloads/",
        macos_cmd: Some(PackageCommand {
            manager: "Homebrew",
            program: "brew",
            args: &["install", "--cask", "sameboy"],
        }),
        linux_apt_cmd: None,
        linux_flatpak_cmd: Some(PackageCommand {
            manager: "Flatpak",
            program: "flatpak",
            args: &["install", "-y", "flathub", "io.github.LIJI32.SameBoy"],
        }),
        windows_winget_cmd: None,
        homepage: "https://sameboy.github.io",
    },
    EmulatorSpec {
        id: "mgba",
        display_name: "mGBA",
        chipsets: &[Chipset::Gba, Chipset::Gb, Chipset::Gbc],
        binaries: &["mgba", "mgba-qt"],
        macos_apps: &["/Applications/mGBA.app"],
        notes: "Fast, accurate Game Boy Advance (and GB/GBC) emulator.",
        macos_install: "brew install --cask mgba-app",
        linux_install: "sudo apt-get install -y mgba-qt  (or flatpak install flathub io.mgba.mGBA)",
        windows_install: "winget install -e --id mGBA.mGBA",
        macos_cmd: Some(PackageCommand {
            manager: "Homebrew",
            program: "brew",
            args: &["install", "--cask", "mgba-app"],
        }),
        linux_apt_cmd: Some(PackageCommand {
            manager: "APT",
            program: "sudo",
            args: &["apt-get", "install", "-y", "mgba-qt"],
        }),
        linux_flatpak_cmd: Some(PackageCommand {
            manager: "Flatpak",
            program: "flatpak",
            args: &["install", "-y", "flathub", "io.mgba.mGBA"],
        }),
        windows_winget_cmd: Some(PackageCommand {
            manager: "winget",
            program: "winget",
            args: &["install", "-e", "--id", "mGBA.mGBA"],
        }),
        homepage: "https://mgba.io",
    },
    EmulatorSpec {
        id: "vice",
        display_name: "VICE (x64sc)",
        chipsets: &[Chipset::C64],
        binaries: &["x64sc", "x64"],
        macos_apps: &["/Applications/VICE/x64sc.app", "/Applications/x64sc.app"],
        notes: "Cycle-accurate Commodore 64 emulator (VIC-II & SID).",
        macos_install: "brew install vice",
        linux_install: "sudo apt-get install -y vice",
        windows_install: "Download from https://vice-emu.sourceforge.io",
        macos_cmd: Some(PackageCommand {
            manager: "Homebrew",
            program: "brew",
            args: &["install", "vice"],
        }),
        linux_apt_cmd: Some(PackageCommand {
            manager: "APT",
            program: "sudo",
            args: &["apt-get", "install", "-y", "vice"],
        }),
        linux_flatpak_cmd: None,
        windows_winget_cmd: None,
        homepage: "https://vice-emu.sourceforge.io",
    },
    EmulatorSpec {
        id: "atari800",
        display_name: "Atari800",
        chipsets: &[Chipset::Atari800],
        binaries: &["atari800"],
        macos_apps: &["/Applications/Atari800MacX.app"],
        notes: "Portable Atari 800 / XL / XE emulator.",
        macos_install: "brew install atari800",
        linux_install: "sudo apt-get install -y atari800",
        windows_install: "Download Altirra (https://www.virtualdub.org/altirra.html) or Atari800",
        macos_cmd: Some(PackageCommand {
            manager: "Homebrew",
            program: "brew",
            args: &["install", "atari800"],
        }),
        linux_apt_cmd: Some(PackageCommand {
            manager: "APT",
            program: "sudo",
            args: &["apt-get", "install", "-y", "atari800"],
        }),
        linux_flatpak_cmd: None,
        windows_winget_cmd: None,
        homepage: "https://atari800.github.io",
    },
    EmulatorSpec {
        id: "fs-uae",
        display_name: "FS-UAE",
        chipsets: &[Chipset::Amiga],
        binaries: &["fs-uae"],
        macos_apps: &["/Applications/FS-UAE.app"],
        notes: "Cross-platform Commodore Amiga emulator.",
        macos_install: "brew install --cask fs-uae-emulator",
        linux_install: "sudo apt-get install -y fs-uae",
        windows_install: "Download from https://fs-uae.net",
        macos_cmd: Some(PackageCommand {
            manager: "Homebrew",
            program: "brew",
            args: &["install", "--cask", "fs-uae-emulator"],
        }),
        linux_apt_cmd: Some(PackageCommand {
            manager: "APT",
            program: "sudo",
            args: &["apt-get", "install", "-y", "fs-uae"],
        }),
        linux_flatpak_cmd: None,
        windows_winget_cmd: None,
        homepage: "https://fs-uae.net",
    },
    EmulatorSpec {
        id: "snes9x",
        display_name: "Snes9x",
        chipsets: &[Chipset::Snes],
        binaries: &["snes9x", "snes9x-gtk"],
        macos_apps: &["/Applications/Snes9x.app"],
        notes: "Lightweight, portable Super Nintendo emulator.",
        macos_install: "brew install --cask snes9x",
        linux_install: "flatpak install flathub com.snes9x.Snes9x",
        windows_install: "Download from https://www.snes9x.com",
        macos_cmd: Some(PackageCommand {
            manager: "Homebrew",
            program: "brew",
            args: &["install", "--cask", "snes9x"],
        }),
        linux_apt_cmd: None,
        linux_flatpak_cmd: Some(PackageCommand {
            manager: "Flatpak",
            program: "flatpak",
            args: &["install", "-y", "flathub", "com.snes9x.Snes9x"],
        }),
        windows_winget_cmd: None,
        homepage: "https://www.snes9x.com",
    },
    EmulatorSpec {
        id: "retroarch",
        display_name: "RetroArch",
        chipsets: &Chipset::ALL,
        binaries: &["retroarch"],
        macos_apps: &["/Applications/RetroArch.app"],
        notes: "Multi-system frontend with libretro cores for all supported Vectrune Retro chipsets.",
        macos_install: "brew install --cask retroarch",
        linux_install: "sudo apt-get install -y retroarch  (or flatpak install flathub org.libretro.RetroArch)",
        windows_install: "winget install -e --id Libretro.RetroArch",
        macos_cmd: Some(PackageCommand {
            manager: "Homebrew",
            program: "brew",
            args: &["install", "--cask", "retroarch"],
        }),
        linux_apt_cmd: Some(PackageCommand {
            manager: "APT",
            program: "sudo",
            args: &["apt-get", "install", "-y", "retroarch"],
        }),
        linux_flatpak_cmd: Some(PackageCommand {
            manager: "Flatpak",
            program: "flatpak",
            args: &["install", "-y", "flathub", "org.libretro.RetroArch"],
        }),
        windows_winget_cmd: Some(PackageCommand {
            manager: "winget",
            program: "winget",
            args: &["install", "-e", "--id", "Libretro.RetroArch"],
        }),
        homepage: "https://www.retroarch.com",
    },
];

pub fn emulator_ids() -> Vec<&'static str> {
    EMULATORS.iter().map(|e| e.id).collect()
}

pub fn find_spec(id: &str) -> Option<&'static EmulatorSpec> {
    let lower = id.trim().to_ascii_lowercase();
    EMULATORS
        .iter()
        .find(|e| e.id == lower || e.display_name.to_ascii_lowercase() == lower)
}

fn find_in_path(binary: &str) -> Option<PathBuf> {
    let candidates: Vec<String> = if cfg!(windows) {
        vec![format!("{binary}.exe"), binary.to_string()]
    } else {
        vec![binary.to_string()]
    };
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        for cand in &candidates {
            let full = dir.join(cand);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

fn winget_package_id(spec: &EmulatorSpec) -> Option<&'static str> {
    let cmd = spec.windows_winget_cmd?;
    cmd.args
        .windows(2)
        .find(|w| w[0] == "--id")
        .map(|w| w[1])
}

fn find_binary_in_dir_tree(dir: &Path, binary: &str, max_depth: usize) -> Option<PathBuf> {
    fn walk(dir: &Path, candidates: &[String], depth: usize, max_depth: usize) -> Option<PathBuf> {
        if !dir.is_dir() {
            return None;
        }
        for cand in candidates {
            let full = dir.join(cand);
            if full.is_file() {
                return Some(full);
            }
        }
        if depth >= max_depth {
            return None;
        }
        let entries = fs::read_dir(dir).ok()?;
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if let Some(found) = walk(&p, candidates, depth + 1, max_depth) {
                    return Some(found);
                }
            }
        }
        None
    }

    let candidates = [format!("{binary}.exe"), binary.to_string()];
    walk(dir, &candidates, 0, max_depth)
}

fn find_in_winget_root(winget_root: &Path, spec: &EmulatorSpec, binary: &str) -> Option<PathBuf> {
    // 1. WinGet\Links (symlinks created when Developer Mode / symlink permissions are available)
    let links_dir = winget_root.join("Links");
    if let Some(found) = find_binary_in_dir_tree(&links_dir, binary, 0) {
        return Some(found);
    }

    // 2. WinGet\Packages\<PackageId>_* (portable zips extracted directly and added to User PATH)
    let pkg_id = winget_package_id(spec)?;
    let prefix = format!("{}_", pkg_id.to_ascii_lowercase());
    let exact = pkg_id.to_ascii_lowercase();
    let packages_dir = winget_root.join("Packages");
    let entries = fs::read_dir(&packages_dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if name == exact || name.starts_with(&prefix) {
            if let Some(found) = find_binary_in_dir_tree(&p, binary, 2) {
                return Some(found);
            }
        }
    }
    None
}

fn find_in_winget(spec: &EmulatorSpec, binary: &str) -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let local_app_data = env::var_os("LOCALAPPDATA")?;
    let winget_root = PathBuf::from(local_app_data)
        .join("Microsoft")
        .join("WinGet");
    find_in_winget_root(&winget_root, spec, binary)
}

fn detect_mesen_in_dir(root: &Path, spec: &'static EmulatorSpec) -> Option<DetectedEmulator> {
    fn walk(dir: &Path, depth: usize, spec: &'static EmulatorSpec) -> Option<DetectedEmulator> {
        if depth > 3 || !dir.is_dir() {
            return None;
        }
        let entries = fs::read_dir(dir).ok()?;
        let mut subdirs = Vec::new();
        let mut fallback_bin = None;

        for entry in entries.flatten() {
            let p = entry.path();
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();

            if p.is_dir() {
                if cfg!(target_os = "macos") && name.ends_with(".app") && name.contains("mesen") {
                    return Some(DetectedEmulator {
                        spec,
                        executable: p,
                        is_macos_bundle: true,
                    });
                }
                if !name.ends_with(".app") {
                    subdirs.push(p);
                }
            } else if p.is_file() && name.contains("mesen") {
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let is_valid_bin = if cfg!(windows) {
                    ext == "exe"
                } else {
                    !matches!(
                        ext.as_str(),
                        "dll" | "dylib" | "so" | "txt" | "md" | "json" | "xml" | "zip" | "pdb" | "plist" | "icns" | "png"
                    )
                };
                if is_valid_bin && fallback_bin.is_none() {
                    fallback_bin = Some(DetectedEmulator {
                        spec,
                        executable: p,
                        is_macos_bundle: false,
                    });
                }
            }
        }

        for sub in subdirs {
            if let Some(found) = walk(&sub, depth + 1, spec) {
                return Some(found);
            }
        }
        fallback_bin
    }

    walk(root, 0, spec)
}

pub fn detect_one(spec: &'static EmulatorSpec) -> Option<DetectedEmulator> {
    if spec.id == "mesen" {
        if let Some(found) = detect_mesen_in_dir(&mesen_install_dir(), spec) {
            return Some(found);
        }
    }
    for bin in spec.binaries {
        if let Some(path) = find_in_path(bin).or_else(|| find_in_winget(spec, bin)) {
            return Some(DetectedEmulator {
                spec,
                executable: path,
                is_macos_bundle: false,
            });
        }
    }
    if cfg!(target_os = "macos") {
        for app in spec.macos_apps {
            let path = PathBuf::from(app);
            if path.exists() {
                return Some(DetectedEmulator {
                    spec,
                    executable: path,
                    is_macos_bundle: true,
                });
            }
        }
    }
    None
}

pub fn detect_for_chipset(chipset: Chipset) -> Vec<DetectedEmulator> {
    EMULATORS
        .iter()
        .filter(|spec| spec.chipsets.contains(&chipset))
        .filter_map(detect_one)
        .collect()
}

pub fn install_hint_for_os(spec: &EmulatorSpec) -> &'static str {
    match env::consts::OS {
        "macos" => spec.macos_install,
        "windows" => spec.windows_install,
        _ => spec.linux_install,
    }
}

/// Select the best automated package-manager command for the given OS & available tools.
pub fn select_install_command_for_os(
    spec: &EmulatorSpec,
    os: &str,
    has_apt: bool,
    has_flatpak: bool,
) -> Option<PackageCommand> {
    match os {
        "macos" => spec.macos_cmd,
        "windows" => spec.windows_winget_cmd,
        "linux" => {
            if has_apt && spec.linux_apt_cmd.is_some() {
                spec.linux_apt_cmd
            } else if has_flatpak && spec.linux_flatpak_cmd.is_some() {
                spec.linux_flatpak_cmd
            } else {
                spec.linux_apt_cmd.or(spec.linux_flatpak_cmd)
            }
        }
        _ => None,
    }
}

pub fn format_emulator_install_plan(spec: &EmulatorSpec, cmd: &PackageCommand) -> String {
    let chipsets: Vec<&str> = spec.chipsets.iter().map(|c| c.id()).collect();
    format!(
        "Vectrune Retro Emulator Installer — {} ({})\n\
         ===================================================\n\
         Official homepage : {}\n\
         Supported systems : {}\n\
         Package manager   : {} ({})\n\
         Command to run    : {}\n\n\
         What this command will do:\n\
           1. Run `{}` via {} to install {}.\n\
           2. Verify that Vectrune detects {} for `vectrune retro run`.\n\n\
         Tip: Click the official homepage link above to inspect the project first.",
        spec.display_name,
        spec.id,
        spec.homepage,
        chipsets.join(", "),
        cmd.manager,
        env::consts::OS,
        cmd.display_command(),
        cmd.display_command(),
        cmd.manager,
        spec.display_name,
        spec.display_name
    )
}

fn prompt_yes_no(prompt: &str) -> Result<bool> {
    print!("{prompt} [y/N]: ");
    io::stdout().flush().context("flushing stdout")?;
    let mut input = String::new();
    let bytes = io::stdin()
        .read_line(&mut input)
        .context("reading confirmation input")?;
    if bytes == 0 {
        return Ok(false);
    }
    let answer = input.trim().to_ascii_lowercase();
    Ok(answer == "y" || answer == "yes")
}

/// Install an emulator via the host OS package manager (Homebrew on macOS,
/// APT/Flatpak on Linux, winget on Windows) with transparent details and Yes/No gate.
pub fn install_emulator(id: &str, assume_yes: bool) -> Result<()> {
    let spec = find_spec(id).with_context(|| {
        format!(
            "Unknown emulator '{id}'. Available emulators: {}",
            emulator_ids().join(", ")
        )
    })?;

    if let Some(existing) = detect_one(spec) {
        println!(
            "{} is already installed at {}",
            spec.display_name,
            existing.executable.display()
        );
        return Ok(());
    }

    if spec.id == "mesen" {
        return install_mesen_from_github(spec, assume_yes);
    }

    let has_apt = find_in_path("apt-get").is_some();
    let has_flatpak = find_in_path("flatpak").is_some();
    let Some(pkg_cmd) =
        select_install_command_for_os(spec, env::consts::OS, has_apt, has_flatpak)
    else {
        println!(
            "Automatic package-manager installation is not available for {} on {}.\n\
             Official homepage: {}\n\
             Manual install   : {}",
            spec.display_name,
            env::consts::OS,
            spec.homepage,
            install_hint_for_os(spec)
        );
        return Ok(());
    };

    println!("{}\n", format_emulator_install_plan(spec, &pkg_cmd));

    if !assume_yes {
        if !prompt_yes_no(&format!(
            "Proceed with installing {} via {}?",
            spec.display_name, pkg_cmd.manager
        ))? {
            println!("Cancelled. Nothing was installed.");
            return Ok(());
        }
    }

    // Check that the required package manager binary is available before invoking it.
    let manager_bin = if pkg_cmd.program == "sudo" {
        pkg_cmd.args.first().copied().unwrap_or("sudo")
    } else {
        pkg_cmd.program
    };
    if find_in_path(manager_bin).is_none() {
        bail!(
            "{} (`{manager_bin}`) was not found on PATH.\n\
             Install {} first or download {} directly from:\n  {}\n  Manual: {}",
            pkg_cmd.manager,
            pkg_cmd.manager,
            spec.display_name,
            spec.homepage,
            install_hint_for_os(spec)
        );
    }

    let status = Command::new(pkg_cmd.program)
        .args(pkg_cmd.args)
        .status()
        .with_context(|| format!("running `{}`", pkg_cmd.display_command()))?;
    if !status.success() {
        bail!(
            "`{}` exited with status {:?}",
            pkg_cmd.display_command(),
            status.code()
        );
    }

    if let Some(found) = detect_one(spec) {
        println!(
            "Installed {} successfully at {}",
            spec.display_name,
            found.executable.display()
        );
    } else {
        println!(
            "Finished running `{}`. Run `vectrune retro emulators status` to verify detection.",
            pkg_cmd.display_command()
        );
    }
    Ok(())
}

/// Choose the matching Mesen2 GitHub release asset name & URL for a given `(os, arch)`.
pub fn pick_mesen_asset_for_platform(
    assets: &[(String, String)],
    os: &str,
    arch: &str,
) -> Option<(String, String)> {
    let patterns: &[&str] = match (os, arch) {
        ("macos", "aarch64") => &["macos_arm64", "applesilicon", "osx_arm64"],
        ("macos", _) => &["macos_x64", "intel", "osx_x64"],
        ("linux", "aarch64") => &["linux_arm64"],
        ("linux", _) => &["linux_x64", "linux_ubuntu"],
        ("windows", _) => &["windows"],
        _ => &[],
    };
    for pat in patterns {
        if let Some(found) = assets.iter().find(|(name, _)| {
            let lower = name.to_ascii_lowercase();
            lower.ends_with(".zip") && lower.contains(pat)
        }) {
            return Some(found.clone());
        }
    }
    None
}

fn install_mesen_from_github(spec: &'static EmulatorSpec, assume_yes: bool) -> Result<()> {
    let dest = mesen_install_dir();
    println!("Vectrune Retro Emulator Installer — Mesen (GitHub Releases)");
    println!("===========================================================");
    println!("Upstream Git repo : {MESEN_REPO_URL}");
    println!("Releases page     : {MESEN_REPO_URL}/releases");
    println!("Install directory : {}\n", dest.display());

    #[cfg(not(target_arch = "wasm32"))]
    {
        let api_out = Command::new("curl")
            .args([
                "-fsSL",
                "-H",
                "User-Agent: vectrune-retro",
                "-H",
                "Accept: application/vnd.github+json",
                MESEN_RELEASES_API,
            ])
            .output()
            .context("querying GitHub Releases API for SourMesen/Mesen2")?;
        if !api_out.status.success() {
            bail!(
                "Failed to fetch latest release metadata from {MESEN_RELEASES_API}.\n\
                 Download Mesen manually from {MESEN_REPO_URL}/releases"
            );
        }

        let release: serde_json::Value = serde_json::from_slice(&api_out.stdout)
            .context("parsing GitHub release JSON for SourMesen/Mesen2")?;
        let tag = release
            .get("tag_name")
            .and_then(|v| v.as_str())
            .unwrap_or("latest");
        let html_url = release
            .get("html_url")
            .and_then(|v| v.as_str())
            .unwrap_or("https://github.com/SourMesen/Mesen2/releases");
        let assets: Vec<(String, String)> = release
            .get("assets")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| {
                        Some((
                            a.get("name")?.as_str()?.to_string(),
                            a.get("browser_download_url")?.as_str()?.to_string(),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();

        let (asset_name, download_url) =
            pick_mesen_asset_for_platform(&assets, env::consts::OS, env::consts::ARCH)
                .with_context(|| {
                    format!(
                        "No matching Mesen zip asset found for {}/{} in release {tag}.\n\
                         Inspect available downloads at: {html_url}",
                        env::consts::OS,
                        env::consts::ARCH
                    )
                })?;

        println!("Release tag       : {tag}");
        println!("Inspect release   : {html_url}");
        println!("Asset selected    : {asset_name}");
        println!("Archive URL       : {download_url}");
        if cfg!(target_os = "macos") {
            println!("macOS note        : Mesen requires SDL2 (`brew install sdl2`) if not already installed.");
        }
        println!();

        if !assume_yes {
            if !prompt_yes_no(&format!("Proceed with downloading {asset_name} from GitHub?"))? {
                println!("Cancelled. Nothing was downloaded or installed.");
                return Ok(());
            }
        }

        let tmp_dir = tempfile::tempdir().context("creating temporary download directory")?;
        let zip_path = tmp_dir.path().join(&asset_name);
        let dl = Command::new("curl")
            .args(["-fSL", "--progress-bar", &download_url, "-o"])
            .arg(&zip_path)
            .status()
            .context("downloading Mesen release archive with curl")?;
        if !dl.success() {
            bail!("Failed to download {download_url}");
        }

        let sha = compute_sha256_hex(&zip_path)?;
        println!("\nDownloaded archive SHA-256:\n  {sha}");
        println!("Compare against release page: {html_url}");
        if !assume_yes {
            if !prompt_yes_no(&format!("Extract {asset_name} into {}?", dest.display()))? {
                println!("Cancelled before extraction. Temporary download discarded.");
                return Ok(());
            }
        }

        extract_zip_safely(&zip_path, &dest)?;
        extract_nested_zips_safely(&dest)?;

        if cfg!(target_os = "macos") {
            ensure_macos_sdl2(assume_yes)?;
        }

        if let Some(found) = detect_one(spec) {
            println!(
                "Installed {} successfully at {}",
                spec.display_name,
                found.executable.display()
            );
        } else {
            println!(
                "Extracted Mesen into {}. Run `vectrune retro emulators status` to verify.",
                dest.display()
            );
        }
        Ok(())
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (spec, assume_yes);
        bail!("Emulator installation is not supported on wasm32 targets")
    }
}

fn has_macos_sdl2() -> bool {
    [
        "/opt/homebrew/opt/sdl2",
        "/opt/homebrew/opt/sdl2-compat",
        "/opt/homebrew/lib/libSDL2.dylib",
        "/usr/local/opt/sdl2",
        "/usr/local/opt/sdl2-compat",
        "/usr/local/lib/libSDL2.dylib",
        "/Library/Frameworks/SDL2.framework",
    ]
    .iter()
    .any(|p| Path::new(p).exists())
}

fn ensure_macos_sdl2(assume_yes: bool) -> Result<()> {
    if has_macos_sdl2() {
        println!("SDL2 detected (required by Mesen on macOS).");
        return Ok(());
    }
    println!("\nMesen on macOS requires SDL2 (not detected in Homebrew or /Library/Frameworks).");
    println!("  Package manager : Homebrew");
    println!("  Command to run  : brew install sdl2\n");
    if !assume_yes {
        if !prompt_yes_no("Install SDL2 via Homebrew (`brew install sdl2`) now?")? {
            println!("Skipped SDL2 install. If Mesen fails to launch, run `brew install sdl2`.");
            return Ok(());
        }
    }
    if find_in_path("brew").is_none() {
        println!(
            "Homebrew (`brew`) was not found on PATH. Install SDL2 manually or install Homebrew first."
        );
        return Ok(());
    }
    let status = Command::new("brew")
        .args(["install", "sdl2"])
        .status()
        .context("running `brew install sdl2`")?;
    if !status.success() {
        bail!("`brew install sdl2` exited with status {:?}", status.code());
    }
    println!("Installed SDL2 via Homebrew.");
    Ok(())
}

fn extract_nested_zips_safely(dest: &Path) -> Result<()> {
    let entries = fs::read_dir(dest).with_context(|| format!("reading {}", dest.display()))?;
    let nested_zips: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
        })
        .collect();

    for nested in nested_zips {
        validate_zip_entries(&nested)?;
        if cfg!(target_os = "macos") {
            let status = Command::new("ditto")
                .args(["-xk"])
                .arg(&nested)
                .arg(dest)
                .status()
                .with_context(|| format!("extracting {} with ditto", nested.display()))?;
            if !status.success() {
                bail!("Failed to extract nested archive {}", nested.display());
            }
        } else {
            extract_zip_safely(&nested, dest)?;
        }
        let _ = fs::remove_file(&nested);
    }
    Ok(())
}

pub fn format_emulator_recommendations(chipset: Chipset) -> String {
    let mut out = format!("Recommended emulators for {}:\n", chipset.display_name());
    for spec in EMULATORS.iter().filter(|s| s.chipsets.contains(&chipset)) {
        out.push_str(&format!(
            "  - {} ({}): {}\n    Install: {}  (or `vectrune retro emulators install {}`)\n",
            spec.display_name,
            spec.id,
            spec.notes,
            install_hint_for_os(spec),
            spec.id
        ));
    }
    out
}

/// Boot a ROM file in an installed emulator for the given chipset.
pub fn launch_rom(
    rom_path: &Path,
    chipset: Chipset,
    preferred_emulator: Option<&str>,
) -> Result<()> {
    if !rom_path.is_file() {
        bail!("ROM file not found: {}", rom_path.display());
    }

    let installed = detect_for_chipset(chipset);
    let chosen = if let Some(req) = preferred_emulator {
        let req_lower = req.to_ascii_lowercase();
        installed
            .into_iter()
            .find(|e| e.spec.id == req_lower || e.spec.display_name.to_ascii_lowercase() == req_lower)
            .with_context(|| {
                format!(
                    "Requested emulator '{req}' was not found for {}.\n\n{}",
                    chipset.id(),
                    format_emulator_recommendations(chipset)
                )
            })?
    } else {
        installed.into_iter().next().with_context(|| {
            format!(
                "No installed emulator found for {}.\n\n{}\nAfter installing, re-run:\n  vectrune retro run {}",
                chipset.display_name(),
                format_emulator_recommendations(chipset),
                rom_path.display()
            )
        })?
    };

    println!(
        "Launching {} with {} ({})...",
        rom_path.display(),
        chosen.spec.display_name,
        chosen.executable.display()
    );

    let abs_rom = fs::canonicalize(rom_path).unwrap_or_else(|_| rom_path.to_path_buf());
    let mut cmd = if chosen.is_macos_bundle {
        let mut c = Command::new("open");
        c.arg("-a").arg(&chosen.executable).arg("--args").arg(&abs_rom);
        c
    } else {
        let mut c = Command::new(&chosen.executable);
        c.arg(&abs_rom);
        c
    };

    let status = cmd
        .status()
        .with_context(|| format!("launching {}", chosen.spec.display_name))?;
    if !status.success() {
        bail!(
            "{} exited with status {:?}",
            chosen.spec.display_name,
            status.code()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_install_command_supports_macos_linux_and_windows() {
        let fceux = find_spec("fceux").unwrap();
        let mac = select_install_command_for_os(fceux, "macos", false, false).unwrap();
        assert_eq!(mac.manager, "Homebrew");
        assert_eq!(mac.display_command(), "brew install fceux");

        let linux_apt = select_install_command_for_os(fceux, "linux", true, true).unwrap();
        assert_eq!(linux_apt.manager, "APT");
        assert_eq!(linux_apt.display_command(), "sudo apt-get install -y fceux");

        let linux_fp = select_install_command_for_os(fceux, "linux", false, true).unwrap();
        assert_eq!(linux_fp.manager, "Flatpak");
        assert!(linux_fp.display_command().contains("flatpak install"));

        let win = select_install_command_for_os(fceux, "windows", false, false).unwrap();
        assert_eq!(win.manager, "winget");
        assert_eq!(win.display_command(), "winget install -e --id FCEUX.FCEUX");

        let ares = find_spec("ares").unwrap();
        let ares_mac = select_install_command_for_os(ares, "macos", false, false).unwrap();
        assert_eq!(ares_mac.manager, "Homebrew");
        assert_eq!(ares_mac.display_command(), "brew install --cask ares-emulator");

        let ares_linux = select_install_command_for_os(ares, "linux", true, true).unwrap();
        assert_eq!(ares_linux.manager, "Flatpak");
        assert_eq!(
            ares_linux.display_command(),
            "flatpak install -y flathub dev.ares.ares"
        );

        let ares_win = select_install_command_for_os(ares, "windows", false, false).unwrap();
        assert_eq!(ares_win.manager, "winget");
        assert_eq!(
            ares_win.display_command(),
            "winget install -e --id ares-emulator.ares"
        );
    }

    #[test]
    fn pick_mesen_asset_matches_macos_linux_and_windows() {
        let assets = vec![
            (
                "Mesen_2.1.1_macOS_ARM64_AppleSilicon.zip".to_string(),
                "https://example.invalid/mac-arm.zip".to_string(),
            ),
            (
                "Mesen_2.1.1_macOS_x64_Intel.zip".to_string(),
                "https://example.invalid/mac-x64.zip".to_string(),
            ),
            (
                "Mesen_2.1.1_Linux_x64.zip".to_string(),
                "https://example.invalid/linux.zip".to_string(),
            ),
            (
                "Mesen_2.1.1_Windows.zip".to_string(),
                "https://example.invalid/win.zip".to_string(),
            ),
        ];
        assert_eq!(
            pick_mesen_asset_for_platform(&assets, "macos", "aarch64").unwrap().0,
            "Mesen_2.1.1_macOS_ARM64_AppleSilicon.zip"
        );
        assert_eq!(
            pick_mesen_asset_for_platform(&assets, "macos", "x86_64").unwrap().0,
            "Mesen_2.1.1_macOS_x64_Intel.zip"
        );
        assert_eq!(
            pick_mesen_asset_for_platform(&assets, "linux", "x86_64").unwrap().0,
            "Mesen_2.1.1_Linux_x64.zip"
        );
        assert_eq!(
            pick_mesen_asset_for_platform(&assets, "windows", "x86_64").unwrap().0,
            "Mesen_2.1.1_Windows.zip"
        );
    }

    #[test]
    fn find_in_winget_root_detects_portable_package_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let pkg_dir = tmp
            .path()
            .join("Packages")
            .join("ares-emulator.ares_Microsoft.Winget.Source_8wekyb3d8bbwe")
            .join("ares-v148");
        fs::create_dir_all(&pkg_dir).unwrap();
        let exe = pkg_dir.join("ares.exe");
        fs::write(&exe, b"stub").unwrap();

        let ares = find_spec("ares").unwrap();
        let found = find_in_winget_root(tmp.path(), ares, "ares").unwrap();
        assert_eq!(found, exe);
    }
}
