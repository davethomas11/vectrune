use std::{ffi::OsString, path::PathBuf};

use anyhow::{bail, Context, Result};
use clap::{value_parser, Arg, ArgAction, ArgMatches, Command};

pub fn command() -> Command {
    Command::new("build")
        .about("Build a native executable, selecting the compiler from @App type")
        .arg(
            Arg::new("source")
                .required(true)
                .value_parser(value_parser!(PathBuf)),
        )
        .arg(
            Arg::new("output")
                .short('o')
                .long("output")
                .value_parser(value_parser!(PathBuf))
                .help("Executable path (default: source path without its extension, or .exe on Windows)"),
        )
        .arg(
            Arg::new("force")
                .short('f')
                .long("force")
                .action(ArgAction::SetTrue)
                .help("Replace existing output after a successful build"),
        )
        .arg(
            Arg::new("target")
                .long("target")
                .value_parser(["linux", "macos", "windows"])
                .help("Target operating system (default: current host)"),
        )
        .arg(
            Arg::new("arch")
                .long("arch")
                .value_parser(["x86_64", "arm64"])
                .help("Target CPU architecture (default: current host)"),
        )
        .arg(
            Arg::new("cc")
                .long("cc")
                .value_parser(value_parser!(PathBuf))
                .help("C compiler for VectorMetal console programs"),
        )
}

pub fn run(args: &ArgMatches) -> Result<()> {
    let source = args.get_one::<PathBuf>("source").expect("source required");
    let doc = crate::rune_parser::load_rune_document_from_path(source)
        .with_context(|| format!("reading {}", source.display()))?;
    let kind = crate::core::get_app_type(&doc).context("build requires @App type")?;
    if !kind.eq_ignore_ascii_case("vectormetal") && !kind.eq_ignore_ascii_case("guppie") {
        bail!("native build is not implemented for @App type = {kind}");
    }

    let target = match args.get_one::<String>("target") {
        Some(target) => target.as_str(),
        None => match std::env::consts::OS {
            "macos" => "macos",
            "linux" => "linux",
            "windows" => "windows",
            host => bail!("native builds are not supported on {host}; choose --target"),
        },
    };
    let arch = match args.get_one::<String>("arch") {
        Some(arch) => arch.as_str(),
        None => match std::env::consts::ARCH {
            "aarch64" => "arm64",
            "x86_64" => "x86_64",
            host => bail!("unsupported host architecture {host}; choose --arch"),
        },
    };
    let default_output = if target == "windows" {
        source.with_extension("exe")
    } else {
        source.with_extension("")
    };
    let output = args.get_one::<PathBuf>("output").unwrap_or(&default_output);
    let mut forwarded = vec![
        OsString::from("vectormetal"),
        OsString::from("build"),
        source.as_os_str().to_owned(),
        OsString::from("--target"),
        target.into(),
        OsString::from("--arch"),
        arch.into(),
        OsString::from("--output"),
        output.as_os_str().to_owned(),
    ];
    if let Some(cc) = args.get_one::<PathBuf>("cc") {
        forwarded.push("--cc".into());
        forwarded.push(cc.as_os_str().to_owned());
    }
    if args.get_flag("force") {
        forwarded.push("--force".into());
    }
    let matches = super::vectormetal::command().try_get_matches_from(forwarded)?;
    if kind.eq_ignore_ascii_case("guppie") {
        return super::guppie::build(
            &doc,
            source,
            matches.subcommand_matches("build").expect("build matches"),
        );
    }
    super::vectormetal::run(&matches)
}
