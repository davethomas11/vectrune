use super::deps::{global_arg, project, project_arg};
use crate::{native::approval, packages};
use anyhow::{ensure, Context, Result};
use clap::{Arg, ArgMatches, Command};
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};

pub(super) fn digest_arg() -> Arg {
    Arg::new("sha256")
        .long("sha256")
        .help("Match this SHA-256 without prompting (required for non-interactive approval)")
}

pub(super) fn confirm_library(
    owner: &str,
    project: &Path,
    library: &Path,
    expected: Option<&String>,
) -> Result<Option<(PathBuf, String)>> {
    if let Some(digest) = expected {
        return Ok(Some((library.to_path_buf(), digest.clone())));
    }
    let input = io::stdin();
    let mut output = io::stderr();
    ensure!(
        input.is_terminal() && output.is_terminal(),
        "Pass --sha256 to approve a library non-interactively"
    );
    let (path, digest) = approval::inspect(library)?;
    writeln!(
        output,
        "Native package: {owner}\nProject: {project:?}\nLibrary: {path:?}\nSHA-256: {digest}"
    )?;
    writeln!(output, "This library will run with your permissions.")?;
    write!(output, "Approve this library? [y/N] ")?;
    output.flush()?;
    let mut answer = String::new();
    input.read_line(&mut answer)?;
    if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        println!("Approval declined.");
        return Ok(None);
    }
    Ok(Some((path, digest)))
}

pub fn command() -> Command {
    let owner = || {
        Arg::new("package")
            .long("package")
            .value_name("OWNER")
            .help("Specify the native owner directly instead of a dependency alias")
    };
    let dependency = || {
        Arg::new("dependency")
            .value_name("DEPENDENCY")
            .required_unless_present("package")
            .conflicts_with("package")
            .help("Installed dependency alias")
    };
    Command::new("native")
        .about("Inspect and approve experimental native libraries")
        .subcommand_required(true)
        .subcommand(
            Command::new("inspect")
                .about("Print a library path and SHA-256 without loading it")
                .arg(Arg::new("library").required(true)),
        )
        .subcommand(
            Command::new("approve")
                .about("Approve a package library for one project without loading it")
                .arg(
                    Arg::new("alias-or-library")
                        .value_name("DEPENDENCY_OR_LIBRARY")
                        .required(true),
                )
                .arg(
                    Arg::new("library")
                        .value_name("LIBRARY")
                        .required_unless_present("package")
                        .conflicts_with("package"),
                )
                .arg(digest_arg())
                .arg(project_arg())
                .arg(global_arg())
                .arg(owner()),
        )
        .subcommand(
            Command::new("status")
                .about("Check a package approval and current library digest")
                .arg(dependency())
                .arg(project_arg())
                .arg(global_arg())
                .arg(owner()),
        )
        .subcommand(
            Command::new("revoke")
                .about("Revoke a package approval")
                .arg(dependency())
                .arg(project_arg())
                .arg(global_arg())
                .arg(owner()),
        )
}

pub fn run(args: &ArgMatches) -> Result<()> {
    let (name, args) = args.subcommand().expect("subcommand required");
    if name == "inspect" {
        let (path, sha256) =
            approval::inspect(Path::new(args.get_one::<String>("library").unwrap()))?;
        println!("{}\nsha256: {sha256}", path.display());
        return Ok(());
    }
    let home =
        packages::user_home().context("A home directory is required for native approvals")?;
    let project = project(args, false)?
        .canonicalize()
        .context("cannot resolve project directory")?;
    let import = match args.get_one::<String>("package") {
        Some(_) => None,
        None => {
            let id = if name == "approve" {
                "alias-or-library"
            } else {
                "dependency"
            };
            let alias = args.get_one::<String>(id).unwrap();
            let import = packages::resolve_native_import(&project, alias)?;
            ensure!(
                import.project == project,
                "The selected project does not declare dependency `{alias}`"
            );
            Some(import)
        }
    };
    let owner = import
        .as_ref()
        .map(|import| &import.syntax.owner)
        .or_else(|| args.get_one::<String>("package"))
        .expect("native owner");
    let local = import.as_ref().filter(|import| import.local.is_some());
    let project = project.as_path();
    match name {
        "approve" => {
            let library = Path::new(
                args.get_one::<String>("library")
                    .or_else(|| args.get_one::<String>("alias-or-library"))
                    .unwrap(),
            );
            let Some((library, expected)) =
                confirm_library(owner, project, library, args.get_one::<String>("sha256"))?
            else {
                return Ok(());
            };
            let approval = if let Some(import) = local {
                import.set_local_approval(Some((&library, &expected)))?;
                import.approved_library(&home)?
            } else {
                approval::approve(&home, project, owner, &library, &expected)?
            };
            println!(
                "Approved {} ({}) for package {owner} in this project.",
                approval.library.display(),
                approval.sha256
            );
            eprintln!("Native code and its dynamic dependencies are unsandboxed; path changes after verification are not prevented.");
        }
        "status" => {
            let approval = if let Some(import) = import.as_ref() {
                import.approved_library(&home)?
            } else {
                approval::resolve(&home, project, owner)?
            };
            println!(
                "Approved {} ({})",
                approval.library.display(),
                approval.sha256
            );
        }
        "revoke" => {
            if let Some(import) = local {
                import.set_local_approval(None)?;
            } else {
                approval::revoke(&home, project, owner)?;
            }
            println!("Approval for {owner} revoked.");
        }
        _ => unreachable!(),
    }
    Ok(())
}
