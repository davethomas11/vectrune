//! Retro console toolchain detection, automated installers (`llvm-mos` & `GBDK-2020`)
//! with Yes/No confirmation gates & SHA-256 verification, and install guidance.

use crate::apps::retro::chipset::Chipset;
use anyhow::{bail, ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

pub const LLVM_MOS_REPO_URL: &str = "https://github.com/llvm-mos/llvm-mos-sdk";
pub const LLVM_MOS_RELEASES_URL: &str = "https://github.com/llvm-mos/llvm-mos-sdk/releases";
pub const GBDK_REPO_URL: &str = "https://github.com/gbdk-2020/gbdk-2020";
pub const GBDK_RELEASES_URL: &str = "https://github.com/gbdk-2020/gbdk-2020/releases";
pub const PVSNESLIB_REPO_URL: &str = "https://github.com/alekmaul/pvsneslib";
pub const PVSNESLIB_RELEASES_URL: &str = "https://github.com/alekmaul/pvsneslib/releases";
pub const SGDK_REPO_URL: &str = "https://github.com/Stephane-D/SGDK";
pub const SGDK_RELEASES_URL: &str = "https://github.com/Stephane-D/SGDK/releases";

#[derive(Debug, Clone)]
pub struct DetectedToolchain {
    pub chipset: Chipset,
    pub name: String,
    pub compiler_path: PathBuf,
    pub sdk_root: Option<PathBuf>,
}

#[derive(Debug, Clone, Default)]
pub struct InstallOptions {
    /// Specific release tag to install (e.g. `v25.03.0` or `4.3.0`).
    pub version: Option<String>,
    /// Explicitly install the latest GitHub release.
    pub latest: bool,
    /// Optional expected 64-char SHA-256 hex digest to verify before extraction.
    pub sha256: Option<String>,
    /// Skip interactive Yes/No confirmation gates (for CI/scripts).
    pub assume_yes: bool,
}

pub fn vectrune_toolchains_dir() -> PathBuf {
    if let Ok(home) = env::var("VECTRUNE_HOME") {
        return PathBuf::from(home).join("toolchains");
    }
    let home = env::var("HOME")
        .or_else(|_| env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".vectrune").join("toolchains")
}

pub fn llvm_mos_install_dir() -> PathBuf {
    vectrune_toolchains_dir().join("llvm-mos")
}

pub fn gbdk_install_dir() -> PathBuf {
    vectrune_toolchains_dir().join("gbdk")
}

fn find_in_path(binary: &str) -> Option<PathBuf> {
    let candidates: Vec<String> = if cfg!(windows) {
        vec![
            format!("{binary}.exe"),
            format!("{binary}.bat"),
            format!("{binary}.cmd"),
            binary.to_string(),
        ]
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

/// Locate GNU `make` (prefers SDK-bundled `bin/make.exe`, then SGDK's bundled `make.exe`, then `PATH`).
pub fn find_make(sdk_root: Option<&Path>) -> PathBuf {
    if let Some(root) = sdk_root {
        if let Some(m) = find_in_dir(&root.join("bin"), "make") {
            return m;
        }
    }
    if let Some(m) = find_in_dir(&vectrune_toolchains_dir().join("sgdk").join("bin"), "make") {
        return m;
    }
    if let Some(m) = find_in_path("make") {
        return m;
    }
    PathBuf::from("make")
}

fn find_in_dir(dir: &Path, binary: &str) -> Option<PathBuf> {
    let names: Vec<String> = if cfg!(windows) {
        vec![
            format!("{binary}.exe"),
            format!("{binary}.bat"),
            format!("{binary}.cmd"),
            binary.to_string(),
        ]
    } else {
        vec![binary.to_string()]
    };
    for name in names {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Detect an installed toolchain for any supported chipset.
pub fn detect(chipset: Chipset) -> Option<DetectedToolchain> {
    match chipset {
        Chipset::Nes => detect_llvm_mos(chipset, &["mos-nes-nrom-clang", "mos-nes-clang", "mos-nes-mmc1-clang"]),
        Chipset::Atari2600 => detect_llvm_mos(chipset, &["mos-atari2600-3e-clang", "mos-atari2600-4k-clang"]),
        Chipset::C64 => detect_llvm_mos(chipset, &["mos-c64-clang"]),
        Chipset::Pce => detect_llvm_mos(chipset, &["mos-pce-clang"]),
        Chipset::Atari7800 => detect_llvm_mos(chipset, &["mos-atari7800-clang"]),
        Chipset::Atari800 => detect_llvm_mos(chipset, &["mos-atari8-dos-clang", "mos-atari8-stdcart-clang"]),
        Chipset::ZxSpectrum => detect_z88dk(chipset),
        Chipset::Gb | Chipset::Gbc | Chipset::Sms | Chipset::Gg => detect_gbdk(chipset),
        Chipset::Genesis => detect_m68k(chipset, "GDK", "sgdk", "SGDK / m68k-elf-gcc"),
        Chipset::Neogeo => detect_m68k(chipset, "NEODEV", "neodev", "NGDevKit / m68k-elf-gcc"),
        Chipset::Amiga => detect_m68k(chipset, "AMIGA_GCC", "amiga", "Amiga GCC / m68k-elf-gcc"),
        Chipset::Snes => detect_snes(),
        Chipset::Gba => detect_gba(),
    }
}

fn detect_llvm_mos(chipset: Chipset, bins: &[&str]) -> Option<DetectedToolchain> {
    if let Ok(root) = env::var("VECTRUNE_LLVM_MOS") {
        let root_path = PathBuf::from(&root);
        for &bin in bins {
            if let Some(p) = find_in_dir(&root_path.join("bin"), bin)
                .or_else(|| find_in_dir(&root_path, bin))
            {
                return Some(DetectedToolchain {
                    chipset,
                    name: "llvm-mos".to_string(),
                    compiler_path: p,
                    sdk_root: Some(root_path),
                });
            }
        }
    }

    let managed = llvm_mos_install_dir();
    for &bin in bins {
        if let Some(p) = find_in_dir(&managed.join("bin"), bin)
            .or_else(|| find_in_dir(&managed.join("llvm-mos").join("bin"), bin))
        {
            return Some(DetectedToolchain {
                chipset,
                name: "llvm-mos".to_string(),
                compiler_path: p,
                sdk_root: Some(managed),
            });
        }
    }

    for &bin in bins {
        if let Some(p) = find_in_path(bin) {
            return Some(DetectedToolchain {
                chipset,
                name: "llvm-mos".to_string(),
                compiler_path: p,
                sdk_root: None,
            });
        }
    }
    if matches!(chipset, Chipset::Nes | Chipset::C64 | Chipset::Atari800) {
        if let Some(p) = find_in_path("cl65") {
            return Some(DetectedToolchain {
                chipset,
                name: "cc65 (fallback)".to_string(),
                compiler_path: p,
                sdk_root: None,
            });
        }
    }
    None
}

fn detect_gbdk(chipset: Chipset) -> Option<DetectedToolchain> {
    if let Ok(root) = env::var("GBDK_HOME").or_else(|_| env::var("VECTRUNE_GBDK")) {
        let root_path = PathBuf::from(&root);
        if let Some(p) = find_in_dir(&root_path.join("bin"), "lcc")
            .or_else(|| find_in_dir(&root_path.join("gbdk").join("bin"), "lcc"))
        {
            return Some(DetectedToolchain {
                chipset,
                name: "GBDK-2020 (lcc)".to_string(),
                compiler_path: p,
                sdk_root: Some(root_path),
            });
        }
    }

    let managed = gbdk_install_dir();
    if let Some(p) = find_in_dir(&managed.join("bin"), "lcc")
        .or_else(|| find_in_dir(&managed.join("gbdk").join("bin"), "lcc"))
    {
        return Some(DetectedToolchain {
            chipset,
            name: "GBDK-2020 (lcc)".to_string(),
            compiler_path: p,
            sdk_root: Some(managed),
        });
    }

    if let Some(p) = find_in_path("lcc") {
        return Some(DetectedToolchain {
            chipset,
            name: "GBDK-2020 (lcc)".to_string(),
            compiler_path: p,
            sdk_root: None,
        });
    }
    None
}

fn detect_m68k(
    chipset: Chipset,
    env_var: &str,
    subdir: &str,
    label: &str,
) -> Option<DetectedToolchain> {
    let sdk_root = env::var(env_var)
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(|| {
            let managed = vectrune_toolchains_dir().join(subdir);
            let nested = managed.join(subdir);
            if nested.join("bin").is_dir() {
                Some(nested)
            } else {
                managed.is_dir().then_some(managed)
            }
        });

    let compiler = sdk_root
        .as_ref()
        .and_then(|root| {
            find_in_dir(&root.join("bin"), "m68k-elf-gcc")
                .or_else(|| find_in_dir(&root.join("bin"), "gcc"))
        })
        .or_else(|| find_in_path("m68k-elf-gcc"))
        .or_else(|| find_in_path("m68k-none-elf-gcc"));

    compiler.map(|compiler_path| DetectedToolchain {
        chipset,
        name: label.to_string(),
        compiler_path,
        sdk_root,
    })
}

fn detect_snes() -> Option<DetectedToolchain> {
    let sdk_root = env::var("PVSNESLIB_HOME")
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(|| {
            let managed = vectrune_toolchains_dir().join("pvsneslib");
            let nested = managed.join("pvsneslib");
            if nested.join("devkitsnes").is_dir() {
                Some(nested)
            } else {
                managed.is_dir().then_some(managed)
            }
        });

    let compiler = sdk_root
        .as_ref()
        .and_then(|root| {
            find_in_dir(&root.join("devkitsnes").join("bin"), "816-tcc")
                .or_else(|| find_in_dir(&root.join("bin"), "816-tcc"))
        })
        .or_else(|| find_in_path("816-tcc"));

    compiler.map(|compiler_path| DetectedToolchain {
        chipset: Chipset::Snes,
        name: "PVSnesLib (816-tcc)".to_string(),
        compiler_path,
        sdk_root,
    })
}

fn detect_z88dk(chipset: Chipset) -> Option<DetectedToolchain> {
    let managed = vectrune_toolchains_dir().join("z88dk");
    let compiler = find_in_dir(&managed.join("bin"), "zcc").or_else(|| find_in_path("zcc"));
    compiler.map(|compiler_path| DetectedToolchain {
        chipset,
        name: "z88dk (zcc)".to_string(),
        compiler_path,
        sdk_root: managed.is_dir().then_some(managed),
    })
}

fn detect_gba() -> Option<DetectedToolchain> {
    let sdk_root = env::var("DEVKITARM")
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(|| {
            let managed = vectrune_toolchains_dir().join("devkitarm");
            managed.is_dir().then_some(managed)
        });

    let mut compiler = sdk_root
        .as_ref()
        .and_then(|root| find_in_dir(&root.join("bin"), "arm-none-eabi-gcc"))
        .or_else(|| find_in_path("arm-none-eabi-gcc"));

    #[cfg(windows)]
    if compiler.is_none() {
        for base in [
            r"C:\Program Files\Arm",
            r"C:\Program Files (x86)\Arm",
            r"C:\Program Files (x86)\Arm GNU Toolchain arm-none-eabi",
            r"C:\Program Files\Arm GNU Toolchain arm-none-eabi",
            r"C:\Program Files (x86)\GNU Arm Embedded Toolchain",
            r"C:\Program Files\GNU Arm Embedded Toolchain",
            r"C:\devkitPro\devkitARM",
        ] {
            let bp = Path::new(base);
            if let Some(p) = find_in_dir(&bp.join("bin"), "arm-none-eabi-gcc") {
                compiler = Some(p);
                break;
            }
            if let Ok(entries) = fs::read_dir(bp) {
                for entry in entries.flatten() {
                    let ep = entry.path();
                    if let Some(p) = find_in_dir(&ep.join("bin"), "arm-none-eabi-gcc") {
                        compiler = Some(p);
                        break;
                    }
                    if let Ok(sub) = fs::read_dir(&ep) {
                        for s in sub.flatten() {
                            if let Some(p) = find_in_dir(&s.path().join("bin"), "arm-none-eabi-gcc") {
                                compiler = Some(p);
                                break;
                            }
                        }
                    }
                    if compiler.is_some() {
                        break;
                    }
                }
            }
            if compiler.is_some() {
                break;
            }
        }
    }

    compiler.map(|compiler_path| DetectedToolchain {
        chipset: Chipset::Gba,
        name: "arm-none-eabi-gcc (GBA)".to_string(),
        compiler_path,
        sdk_root,
    })
}

/// Clear, actionable instructions shown when a chipset toolchain is missing.
pub fn missing_instructions(chipset: Chipset) -> String {
    match chipset {
        Chipset::Nes
        | Chipset::Atari2600
        | Chipset::C64
        | Chipset::Pce
        | Chipset::Atari7800
        | Chipset::Atari800 => {
            let target_label = if chipset == Chipset::Nes {
                "NES".to_string()
            } else {
                chipset.display_name().to_string()
            };
            format!(
                "Missing {target_label} toolchain (llvm-mos).\n\n\
                 Quick install via Vectrune (with inspection & Yes/No confirmation):\n  \
                   vectrune retro toolchain install {}\n  \
                   vectrune retro toolchain install {} --latest\n  \
                   vectrune retro toolchain install {} --version <TAG> --sha256 <HASH>\n\n\
                 Note: Installing llvm-mos once unlocks NES, C64, PC Engine, Atari 7800, and Atari 800.\n\n\
                 Or install manually:\n  \
                   1. Inspect & download llvm-mos-sdk from {LLVM_MOS_RELEASES_URL}\n  \
                   2. Extract to {}\n  \
                   3. Or add its bin/ directory to PATH (or set VECTRUNE_LLVM_MOS=/path/to/llvm-mos)",
                chipset.id(),
                chipset.id(),
                chipset.id(),
                llvm_mos_install_dir().display()
            )
        }
        Chipset::ZxSpectrum => format!(
            "Missing ZX Spectrum toolchain (z88dk).\n\n\
             Install z88dk from https://github.com/z88dk/z88dk and ensure `zcc` is on PATH\n\
             (or extract it to {}).",
            vectrune_toolchains_dir().join("z88dk").display()
        ),
        Chipset::Gb | Chipset::Gbc | Chipset::Sms | Chipset::Gg => format!(
            "Missing {} toolchain (GBDK-2020).\n\n\
             Quick install via Vectrune (with inspection & Yes/No confirmation):\n  \
               vectrune retro toolchain install {}\n  \
               vectrune retro toolchain install {} --latest\n  \
               vectrune retro toolchain install {} --version <TAG> --sha256 <HASH>\n\n\
             Note: Installing GBDK-2020 once unlocks Game Boy, Game Boy Color, Master System, and Game Gear.\n\n\
             Or install manually:\n  \
               1. Inspect & download GBDK-2020 from {GBDK_RELEASES_URL}\n  \
               2. Extract to {}\n  \
               3. Or set GBDK_HOME=/path/to/gbdk and add $GBDK_HOME/bin to PATH",
            chipset.display_name(),
            chipset.id(),
            chipset.id(),
            chipset.id(),
            gbdk_install_dir().display()
        ),
        Chipset::Genesis => format!(
            "Missing Sega Genesis toolchain (SGDK + m68k-elf-gcc).\n\n\
             Install options:\n  \
               1. Inspect & install SGDK: https://github.com/Stephane-D/SGDK\n  \
               2. macOS / Linux (Marsdev): https://github.com/andwn/marsdev\n  \
               3. Set GDK=/path/to/sgdk and ensure `m68k-elf-gcc` is on PATH (or under {})",
            vectrune_toolchains_dir().join("sgdk").display()
        ),
        Chipset::Snes => format!(
            "Missing SNES toolchain (PVSnesLib + 816-tcc).\n\n\
             Install options:\n  \
               1. Inspect & download PVSnesLib: https://github.com/alekmaul/pvsneslib/releases\n  \
               2. Extract to {} and set PVSNESLIB_HOME=/path/to/pvsneslib",
            vectrune_toolchains_dir().join("pvsneslib").display()
        ),
        Chipset::Gba => format!(
            "Missing Game Boy Advance toolchain (devkitARM / arm-none-eabi-gcc).\n\n\
             Install options:\n  \
               1. macOS: `brew install --cask gcc-arm-embedded` (or devkitPro pacman: https://devkitpro.org)\n  \
               2. Linux: `sudo apt install gcc-arm-none-eabi`\n  \
               3. Set DEVKITARM=/opt/devkitpro/devkitARM or put `arm-none-eabi-gcc` on PATH"
        ),
        Chipset::Neogeo => format!(
            "Missing Neo Geo toolchain (NGDevKit / m68k-elf-gcc).\n\n\
             Install options:\n  \
               1. Inspect & install NGDevKit: https://github.com/dciabrin/ngdevkit\n  \
               2. Set NEODEV=/path/to/ngdevkit and ensure `m68k-elf-gcc` is on PATH"
        ),
        Chipset::Amiga => format!(
            "Missing Commodore Amiga toolchain (Amiga GCC / m68k-elf-gcc).\n\n\
             Install options:\n  \
               1. Inspect & install Bartman's Amiga GCC: https://github.com/BartmanAbyss/vscode-amiga-debug\n  \
               2. Or Bebbo's amiga-gcc: https://github.com/bebbo/amiga-gcc\n  \
               3. Ensure `m68k-elf-gcc` is on PATH (or set AMIGA_GCC=/path/to/amiga-gcc)"
        ),
    }
}

pub fn llvm_mos_asset_name() -> Result<&'static str> {
    match (env::consts::OS, env::consts::ARCH) {
        ("macos", _) => Ok("llvm-mos-macos.tar.xz"),
        ("linux", "x86_64") => Ok("llvm-mos-linux.tar.xz"),
        ("windows", "x86_64") => Ok("llvm-mos-windows.7z"),
        (os, arch) => bail!(
            "No prebuilt llvm-mos-sdk archive is mapped for {os}/{arch}. \
             Download or build llvm-mos from {LLVM_MOS_RELEASES_URL}"
        ),
    }
}

pub fn gbdk_asset_name() -> Result<&'static str> {
    match (env::consts::OS, env::consts::ARCH) {
        ("macos", "aarch64") => Ok("gbdk-macos-arm64.tar.gz"),
        ("macos", _) => Ok("gbdk-macos.tar.gz"),
        ("linux", "aarch64") => Ok("gbdk-linux-arm64.tar.gz"),
        ("linux", "x86_64") => Ok("gbdk-linux64.tar.gz"),
        ("windows", "x86_64") => Ok("gbdk-win64.zip"),
        (os, arch) => bail!(
            "No prebuilt GBDK-2020 archive is mapped for {os}/{arch}. \
             Download or build GBDK-2020 from {GBDK_RELEASES_URL}"
        ),
    }
}

pub fn pvsneslib_asset_name() -> Result<&'static str> {
    match (env::consts::OS, env::consts::ARCH) {
        ("windows", "x86_64") => Ok("pvsneslib_480_64b_windows_release.zip"),
        ("linux", "x86_64") => Ok("pvsneslib_480_64b_linux_release.zip"),
        ("macos", _) => Ok("pvsneslib_480_64b_darwin_release.zip"),
        (os, arch) => bail!(
            "No prebuilt PVSnesLib archive is mapped for {os}/{arch}. \
             Download PVSnesLib from {PVSNESLIB_RELEASES_URL}"
        ),
    }
}

pub fn sgdk_asset_name() -> Result<&'static str> {
    match (env::consts::OS, env::consts::ARCH) {
        ("windows", "x86_64") => Ok("sgdk211.7z"),
        (os, arch) => bail!(
            "Prebuilt SGDK archive is Windows-only ({os}/{arch}). \
             Install SGDK / m68k-elf-gcc from {SGDK_REPO_URL}"
        ),
    }
}

fn release_urls(
    releases_base: &str,
    asset_name: &str,
    opts: &InstallOptions,
) -> (String, String, String) {
    if let Some(tag) = opts.version.as_deref() {
        let release_page = format!("{releases_base}/tag/{tag}");
        let download_url = format!("{releases_base}/download/{tag}/{asset_name}");
        (tag.to_string(), release_page, download_url)
    } else {
        let release_page = format!("{releases_base}/latest");
        let download_url = format!("{releases_base}/latest/download/{asset_name}");
        ("latest".to_string(), release_page, download_url)
    }
}

/// Format a transparent, human-readable install plan before prompting the user.
pub fn format_install_plan(
    title: &str,
    repo_url: &str,
    releases_base: &str,
    asset_name: &str,
    dest: &Path,
    verify_bin: &str,
    opts: &InstallOptions,
) -> String {
    let (version_label, release_page, download_url) = release_urls(releases_base, asset_name, opts);
    let integrity_line = match opts.sha256.as_deref() {
        Some(expected) => format!("Verified against expected SHA-256: {expected}"),
        None => "No --sha256 provided; Vectrune will print the downloaded file's SHA-256 and ask you to confirm before extracting.".to_string(),
    };

    format!(
        "Vectrune Retro Toolchain Installer — {title}\n\
         ===================================================\n\
         Upstream Git repo : {repo_url}\n\
         Inspect release   : {release_page}\n\
         Release selected  : {version_label}\n\
         Archive URL       : {download_url}\n\
         Install directory : {}\n\
         Integrity check   : {integrity_line}\n\n\
         What this command will do:\n\
           1. Download `{asset_name}` into a temporary directory via `curl`.\n\
           2. Compute its SHA-256 checksum (and verify against `--sha256` if provided).\n\
           3. Inspect the archive entries to block path traversal (`..` or absolute paths).\n\
           4. Extract the toolchain into `{}`.\n\
           5. Verify `{verify_bin}` is runnable.\n\n\
         Tip: Click the repository or release link above to inspect the source and checksums first.",
        dest.display(),
        dest.display()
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

pub fn compute_sha256_hex(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path)
        .with_context(|| format!("opening {} for SHA-256 verification", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

/// Validate that every entry in a zip archive has a safe relative path (no absolute paths or `..`).
pub(crate) fn validate_zip_entries(zip_path: &Path) -> Result<()> {
    let file = fs::File::open(zip_path)
        .with_context(|| format!("opening {}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(file).context("reading zip archive")?;
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        let name = entry.name()?;
        let normalized = name.replace('\\', "/");
        let rel = Path::new(&normalized);
        ensure!(
            !rel.is_absolute(),
            "Refusing to extract zip: absolute path '{name}'"
        );
        for comp in rel.components() {
            if matches!(comp, Component::ParentDir | Component::RootDir | Component::Prefix(_)) {
                bail!("Refusing to extract zip: unsafe path '{name}'");
            }
        }
    }
    Ok(())
}

/// Safely extract a zip archive into `dest` after checking all entries for path traversal.
pub(crate) fn extract_zip_safely(zip_path: &Path, dest: &Path) -> Result<()> {
    validate_zip_entries(zip_path)?;
    let file = fs::File::open(zip_path)
        .with_context(|| format!("opening {}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(file).context("reading zip archive")?;

    fs::create_dir_all(dest).with_context(|| format!("creating {}", dest.display()))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name()?.into_owned();
        let normalized = name.replace('\\', "/");
        let out_path = dest.join(&normalized);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out_file = fs::File::create(&out_path)?;
            io::copy(&mut entry, &mut out_file)?;
            #[cfg(unix)]
            if let Some(mode) = entry.unix_mode() {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&out_path, fs::Permissions::from_mode(mode));
            }
        }
    }
    Ok(())
}

/// Reject archive entries that contain absolute paths or parent-dir (`..`) traversal.
pub fn validate_tar_entries(listing: &str) -> Result<()> {
    for raw_line in listing.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let path = Path::new(line);
        ensure!(
            !path.is_absolute(),
            "Refusing to extract archive: entry '{line}' is an absolute path"
        );
        for comp in path.components() {
            if matches!(comp, Component::ParentDir | Component::RootDir | Component::Prefix(_)) {
                bail!(
                    "Refusing to extract archive: entry '{line}' contains unsafe path traversal"
                );
            }
        }
    }
    Ok(())
}

/// Install the requested chipset toolchain (automated with Yes/No gates for `llvm-mos` and
/// `GBDK-2020`; guided instructions for Genesis, SNES, GBA, Neo Geo, and Amiga).
pub fn install(chipset: Chipset, opts: &InstallOptions) -> Result<()> {
    match chipset {
        Chipset::Nes
        | Chipset::Atari2600
        | Chipset::C64
        | Chipset::Pce
        | Chipset::Atari7800
        | Chipset::Atari800 => {
            install_archive_toolchain(
                "6502 Family (llvm-mos: NES, C64, PCE, Atari)",
                LLVM_MOS_REPO_URL,
                LLVM_MOS_RELEASES_URL,
                llvm_mos_asset_name()?,
                &llvm_mos_install_dir(),
                "mos-nes-nrom-clang",
                "llvm-mos",
                opts,
                || detect(Chipset::Nes),
            )
        }
        Chipset::Gb | Chipset::Gbc | Chipset::Sms | Chipset::Gg => install_archive_toolchain(
            "Game Boy / GBC / SMS / Game Gear (GBDK-2020)",
            GBDK_REPO_URL,
            GBDK_RELEASES_URL,
            gbdk_asset_name()?,
            &gbdk_install_dir(),
            "lcc",
            "GBDK-2020",
            opts,
            || detect(Chipset::Gb),
        ),
        Chipset::Snes => install_archive_toolchain(
            "Super Nintendo (PVSnesLib / 816-tcc)",
            PVSNESLIB_REPO_URL,
            PVSNESLIB_RELEASES_URL,
            pvsneslib_asset_name()?,
            &vectrune_toolchains_dir().join("pvsneslib"),
            "816-tcc",
            "PVSnesLib",
            opts,
            || detect(Chipset::Snes),
        ),
        Chipset::Genesis => install_archive_toolchain(
            "Sega Genesis / Mega Drive (SGDK / m68k-elf-gcc)",
            SGDK_REPO_URL,
            SGDK_RELEASES_URL,
            sgdk_asset_name()?,
            &vectrune_toolchains_dir().join("sgdk"),
            "m68k-elf-gcc",
            "SGDK",
            opts,
            || detect(Chipset::Genesis),
        ),
        _ => {
            println!("{}", missing_instructions(chipset));
            Ok(())
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn install_archive_toolchain<F>(
    title: &str,
    repo_url: &str,
    releases_base: &str,
    asset_name: &str,
    dest: &Path,
    verify_bin: &str,
    short_name: &str,
    opts: &InstallOptions,
    verify_fn: F,
) -> Result<()>
where
    F: FnOnce() -> Option<DetectedToolchain>,
{
    if let Some(ref hash) = opts.sha256 {
        ensure!(
            hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid --sha256 value '{hash}': expected a 64-character hexadecimal SHA-256 digest"
        );
    }

    let (_version_label, release_page, download_url) = release_urls(releases_base, asset_name, opts);
    println!(
        "{}\n",
        format_install_plan(title, repo_url, releases_base, asset_name, dest, verify_bin, opts)
    );

    if !opts.assume_yes {
        if !prompt_yes_no(&format!(
            "Proceed with downloading {short_name} from GitHub?"
        ))? {
            println!("Cancelled. Nothing was downloaded or modified.");
            return Ok(());
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let tmp_dir = tempfile::tempdir().context("creating temporary download directory")?;
        let archive_path = tmp_dir.path().join(asset_name);

        let status = std::process::Command::new("curl")
            .args(["-fSL", "--progress-bar", &download_url, "-o"])
            .arg(&archive_path)
            .status()
            .with_context(|| format!("running curl to download {short_name}"))?;
        if !status.success() {
            bail!(
                "Failed to download {download_url}.\n\
                 Check your internet connection or inspect releases at:\n  \
                 {release_page}"
            );
        }

        let actual_sha = compute_sha256_hex(&archive_path)?;
        println!("\nDownloaded archive SHA-256:\n  {actual_sha}");

        if let Some(ref expected) = opts.sha256 {
            ensure!(
                actual_sha.eq_ignore_ascii_case(expected),
                "SHA-256 mismatch for {asset_name}!\n  expected: {expected}\n  actual:   {actual_sha}\n\
                 Aborting extraction and discarding temporary download."
            );
            println!("SHA-256 matches expected digest.");
        } else if !opts.assume_yes {
            println!("Compare this SHA-256 against the release page: {release_page}");
            if !prompt_yes_no(&format!("Extract archive into {}?", dest.display()))? {
                println!("Cancelled before extraction. Temporary download discarded.");
                return Ok(());
            }
        }

        if asset_name.ends_with(".zip") {
            extract_zip_safely(&archive_path, dest)?;
        } else if asset_name.ends_with(".tar.xz")
            || asset_name.ends_with(".tar.gz")
            || asset_name.ends_with(".7z")
        {
            let list_flag = if asset_name.ends_with(".tar.xz") {
                "-tJf"
            } else if asset_name.ends_with(".tar.gz") {
                "-tzf"
            } else {
                "-tf"
            };
            let extract_flag = if asset_name.ends_with(".tar.xz") {
                "-xJf"
            } else if asset_name.ends_with(".tar.gz") {
                "-xzf"
            } else {
                "-xf"
            };

            let list_out = std::process::Command::new("tar")
                .arg(list_flag)
                .arg(&archive_path)
                .output()
                .with_context(|| format!("listing {short_name} archive entries"))?;
            if !list_out.status.success() {
                bail!(
                    "Failed to inspect archive {} with `tar`.\n\
                     Extract it manually into {}",
                    archive_path.display(),
                    dest.display()
                );
            }
            validate_tar_entries(&String::from_utf8_lossy(&list_out.stdout))?;

            fs::create_dir_all(dest)
                .with_context(|| format!("creating {}", dest.display()))?;

            let extract_status = std::process::Command::new("tar")
                .arg(extract_flag)
                .arg(&archive_path)
                .arg("-C")
                .arg(dest)
                .status()
                .with_context(|| format!("extracting {short_name} archive with tar"))?;
            if !extract_status.success() {
                bail!(
                    "Failed to extract {} into {}",
                    archive_path.display(),
                    dest.display()
                );
            }
        } else {
            bail!(
                "Downloaded {asset_name} (SHA-256: {actual_sha}), but automatic extraction for this archive format is not bundled. \
                 Extract it manually into {}",
                dest.display()
            );
        }

        if let Some(found) = verify_fn() {
            println!(
                "Installed {} successfully at {}",
                found.name,
                found.compiler_path.display()
            );
            Ok(())
        } else {
            bail!(
                "Extracted archive into {}, but could not find `{verify_bin}` inside bin/. \
                 Inspect {} and check your environment variables.",
                dest.display(),
                dest.display()
            )
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = verify_fn;
        bail!("Toolchain installation is not supported on wasm32 targets")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_tar_entries_blocks_traversal_and_absolute_paths() {
        assert!(validate_tar_entries("llvm-mos/bin/clang\nllvm-mos/lib/crt0.o\n").is_ok());
        assert!(validate_tar_entries("../evil.sh\n").is_err());
        assert!(validate_tar_entries("llvm-mos/../../etc/passwd\n").is_err());
        assert!(validate_tar_entries("/usr/local/bin/evil\n").is_err());
    }

    #[test]
    fn install_plan_includes_repo_and_release_links() {
        let plan = format_install_plan(
            "NES (llvm-mos)",
            LLVM_MOS_REPO_URL,
            LLVM_MOS_RELEASES_URL,
            "llvm-mos-macos.tar.xz",
            Path::new("/tmp/llvm-mos"),
            "mos-nes-nrom-clang",
            &InstallOptions {
                version: Some("v25.03.0".to_string()),
                latest: false,
                sha256: Some("a".repeat(64)),
                assume_yes: false,
            },
        );
        assert!(plan.contains(LLVM_MOS_REPO_URL));
        assert!(plan.contains("releases/tag/v25.03.0"));
        assert!(plan.contains("Verified against expected SHA-256"));
    }

    #[test]
    fn extract_zip_safely_extracts_valid_and_blocks_traversal() {
        let tmp = tempfile::tempdir().unwrap();

        // Valid zip
        let good_zip = tmp.path().join("good.zip");
        {
            let file = fs::File::create(&good_zip).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            zw.start_file("gbdk/bin/lcc.exe", zip::write::SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"stub-lcc").unwrap();
            zw.finish().unwrap();
        }
        let dest = tmp.path().join("out");
        extract_zip_safely(&good_zip, &dest).unwrap();
        assert_eq!(
            fs::read(dest.join("gbdk").join("bin").join("lcc.exe")).unwrap(),
            b"stub-lcc"
        );

        // Traversal zip
        let bad_zip = tmp.path().join("bad.zip");
        {
            let file = fs::File::create(&bad_zip).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            zw.start_file("../escape.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"nope").unwrap();
            zw.finish().unwrap();
        }
        let bad_dest = tmp.path().join("bad_out");
        assert!(extract_zip_safely(&bad_zip, &bad_dest).is_err());
    }
}
