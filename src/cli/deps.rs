use super::native::{confirm_library, digest_arg};
use crate::packages::{self, registry, scaffold, Dependency, LocalInstall};
use anyhow::{ensure, Context, Result};
use clap::{Arg, ArgAction, ArgMatches, Command};
use std::path::{Path, PathBuf};

pub(super) fn project_arg() -> Arg {
    Arg::new("project")
        .long("project")
        .help("Project directory (defaults to the nearest project or current directory)")
}

pub(super) fn global_arg() -> Arg {
    Arg::new("global")
        .long("global")
        .short('g')
        .conflicts_with("project")
        .action(ArgAction::SetTrue)
        .help("Use the user-wide package project")
}

pub(super) fn project(args: &ArgMatches, create_global: bool) -> Result<PathBuf> {
    if args.get_flag("global") {
        let home = packages::user_home().context("Cannot determine the user home directory")?;
        return packages::global_project(&home, create_global);
    }
    if let Some(project) = args.get_one::<String>("project") {
        return Ok(PathBuf::from(project));
    }
    let cwd = std::env::current_dir()?;
    Ok(packages::project_root(&cwd).unwrap_or(cwd))
}

pub fn command() -> Command {
    let repository = || {
        Arg::new("repository")
            .long("repository")
            .value_name("INDEX_URL")
            .help("Use this catalog instead of vectrune.com")
    };
    let require_signed = || {
        Arg::new("require-signed")
            .long("require-signed")
            .action(ArgAction::SetTrue)
            .help("Require verified signatures for all direct and transitive dependencies")
    };
    let trusted_signer = || {
        Arg::new("trusted-signer")
            .long("trusted-signer")
            .value_name("PRIMARY_FINGERPRINT")
            .action(ArgAction::Append)
            .help("Allow this primary signer for dependencies; repeat to allow multiple signers")
    };
    let remove = || {
        Command::new("remove")
            .about("Remove an installed or declared dependency by alias")
            .arg(Arg::new("alias").value_name("ALIAS").required(true))
    };
    let local_path = |id: &'static str| Arg::new(id).value_parser(clap::value_parser!(PathBuf));
    Command::new("deps")
        .about("Manage local, Git, and catalog dependencies")
        .subcommand_required(true)
        .subcommand(
            Command::new("add")
                .about("Install a catalog package or declare a Git dependency")
                .arg(
                    Arg::new("source")
                        .value_name("PACKAGE_OR_GIT_URL")
                        .required(true),
                )
                .arg(repository().conflicts_with_all(["tag", "rev"]))
                .arg(
                    Arg::new("version")
                        .long("version")
                        .value_name("VERSION")
                        .conflicts_with_all(["tag", "rev"])
                        .help("Select an exact catalog release"),
                )
                .arg(
                    Arg::new("name")
                        .long("name")
                        .help("Override the default dependency alias"),
                )
                .arg(
                    Arg::new("tag")
                        .long("tag")
                        .conflicts_with("rev")
                        .help("Git tag for a direct Git URL"),
                )
                .arg(
                    Arg::new("rev")
                        .long("rev")
                        .conflicts_with("tag")
                        .help("Full Git commit for a direct Git URL"),
                )
                .arg(
                    Arg::new("signer")
                        .long("signer")
                        .value_name("FINGERPRINT")
                        .help("Require an OpenPGP signature from this primary key fingerprint"),
                )
                .arg(project_arg())
                .arg(global_arg()),
        )
        .subcommand(
            Command::new("init")
                .about("Create a starter Rune library in a new directory")
                .arg(Arg::new("name").required(true))
                .arg(
                    Arg::new("project")
                        .long("project")
                        .value_name("DIR")
                        .help("New library directory (defaults to the package name)"),
                )
                .arg(
                    Arg::new("mit-license")
                        .long("mit-license")
                        .value_name("COPYRIGHT_HOLDER")
                        .help("Add the MIT license for the named copyright holder"),
                ),
        )
        .subcommand(
            Command::new("install")
                .about("Install project dependencies or link a local add-on")
                .arg(
                    local_path("path")
                        .value_name("PATH")
                        .help("Link a package directory or a shared library with --manifest")
                        .conflicts_with_all(["locked", "require-signed", "trusted-signer"]),
                )
                .arg(
                    local_path("library")
                        .long("library")
                        .value_name("PATH")
                        .requires("path")
                        .help("Shared library for a native package directory"),
                )
                .arg(
                    local_path("manifest")
                        .long("manifest")
                        .value_name("PATH")
                        .requires("path")
                        .conflicts_with("library")
                        .help("Package manifest for a direct shared library install"),
                )
                .arg(
                    Arg::new("name")
                        .long("name")
                        .value_name("ALIAS")
                        .requires("path")
                        .help("Override the default local dependency alias"),
                )
                .arg(
                    Arg::new("override")
                        .long("override")
                        .action(ArgAction::SetTrue)
                        .requires("path")
                        .help("Use this checkout in place of an existing dependency alias"),
                )
                .arg(digest_arg().requires("path"))
                .arg(
                    Arg::new("locked")
                        .long("locked")
                        .action(ArgAction::SetTrue)
                        .help("Install only dependencies pinned in an existing lockfile"),
                )
                .arg(require_signed())
                .arg(trusted_signer())
                .arg(project_arg())
                .arg(global_arg()),
        )
        .subcommand(
            Command::new("update")
                .about("Resolve dependencies and update the lockfile")
                .arg(require_signed())
                .arg(trusted_signer())
                .arg(project_arg())
                .arg(global_arg()),
        )
        .subcommand(
            Command::new("list")
                .about("List available catalog versions and mark the default")
                .arg(Arg::new("package").value_name("PACKAGE").required(true))
                .arg(repository()),
        )
        .subcommand(
            Command::new("info")
                .about("Show an installed dependency's declared metadata as JSON")
                .arg(
                    Arg::new("name")
                        .required(true)
                        .help("Dependency alias path, e.g. outer/inner"),
                )
                .arg(project_arg())
                .arg(global_arg()),
        )
        .subcommand(remove().arg(project_arg()).arg(global_arg()))
        .subcommand(
            Command::new("global")
                .about("List or remove user-wide dependency installations")
                .subcommand_required(true)
                .subcommand(Command::new("list").about("List user-wide dependencies"))
                .subcommand(remove()),
        )
}

pub async fn run(args: &ArgMatches) -> Result<()> {
    let (name, args) = args.subcommand().expect("subcommand required");
    if name == "init" {
        let name = args.get_one::<String>("name").unwrap();
        let directory = args.get_one::<String>("project").unwrap_or(name);
        let copyright_holder = args.get_one::<String>("mit-license").map(String::as_str);
        scaffold::create(Path::new(directory), name, copyright_holder)?;
        println!("Created Rune library in {directory}");
        return Ok(());
    }
    if name == "list" {
        let package = args.get_one::<String>("package").unwrap();
        let repository = args
            .get_one::<String>("repository")
            .map_or(registry::OFFICIAL, String::as_str);
        let (default, versions) = registry::versions(repository, package).await?;
        for version in versions {
            let version = version.to_string();
            if version == default {
                println!("{version} (default)");
            } else {
                println!("{version}");
            }
        }
        return Ok(());
    }
    if name == "global" {
        let (command, args) = args.subcommand().expect("global subcommand required");
        let home = packages::user_home().context("Cannot determine the user home directory")?;
        if command == "list" && !home.join(".vectrune/global").exists() {
            println!("No global dependencies.");
            return Ok(());
        }
        let root = packages::global_project(&home, false)?;
        if command == "list" {
            let rows = packages::installed(&root)?;
            if rows.is_empty() {
                println!("No global dependencies.");
            } else {
                for row in rows {
                    println!("{row}");
                }
            }
            return Ok(());
        }
        return remove_from(&root, args);
    }
    let local_path = (name == "install")
        .then(|| args.get_one::<PathBuf>("path"))
        .flatten();
    let root = project(args, name == "add" || local_path.is_some())?;
    let root = root.as_path();
    match name {
        "add" => {
            let input = args.get_one::<String>("source").unwrap();
            let repository = args.get_one::<String>("repository").map(String::as_str);
            let version = args.get_one::<String>("version").map(String::as_str);
            let signer = args.get_one::<String>("signer").cloned();
            if !input.contains("://") {
                ensure!(
                    !args.contains_id("tag") && !args.contains_id("rev"),
                    "Use --version to select a catalog release"
                );
                let alias = args
                    .get_one::<String>("name")
                    .map_or(input.as_str(), String::as_str);
                let (source, version) = registry::resolve(
                    repository.unwrap_or(registry::OFFICIAL),
                    input,
                    version,
                    signer,
                )
                .await?;
                packages::add_installed(root, alias, source)?;
                println!("Installed {input} {version} as `{alias}`.");
                return Ok(());
            }
            ensure!(
                repository.is_none() && version.is_none(),
                "--repository and --version apply to catalog package names"
            );
            let source = Dependency {
                git: input.clone(),
                tag: args.get_one::<String>("tag").cloned(),
                rev: args.get_one::<String>("rev").cloned(),
                signer,
            };
            let alias = match args.get_one::<String>("name") {
                Some(name) => name.clone(),
                None => packages::dependency_name(&source)?,
            };
            packages::add(root, &alias, source)?;
            let scope = if args.get_flag("global") {
                " --global"
            } else {
                ""
            };
            println!("Dependency `{alias}` added. Run `vectrune deps update{scope}` to resolve and install it.");
        }
        "install" | "update" => {
            if let Some(path) = local_path {
                return install_local(root, path, args);
            }
            let update = name == "update";
            let locked = name == "install" && args.get_flag("locked");
            if let Some(signers) = args.get_many::<String>("trusted-signer") {
                let signers = signers.cloned().collect::<Vec<_>>();
                packages::install_with_trusted_signers(
                    root,
                    update,
                    locked,
                    args.get_flag("require-signed"),
                    &signers,
                )?;
            } else if args.get_flag("require-signed") {
                packages::install_with_policy(root, update, locked, true)?;
            } else {
                packages::install(root, update, locked)?;
            }
            println!("Dependencies installed.");
        }
        "info" => {
            let info = packages::info(root, args.get_one::<String>("name").unwrap())?;
            println!("{}", serde_json::to_string_pretty(&info)?);
        }
        "remove" => remove_from(root, args)?,
        _ => unreachable!(),
    }
    Ok(())
}

fn remove_from(root: &Path, args: &ArgMatches) -> Result<()> {
    let alias = args.get_one::<String>("alias").expect("dependency alias");
    packages::remove(root, alias)?;
    println!("Removed dependency `{alias}`.");
    Ok(())
}

fn install_local(root: &Path, path: &Path, args: &ArgMatches) -> Result<()> {
    let mut install = LocalInstall::prepare(
        root,
        path,
        args.get_one::<PathBuf>("manifest").map(PathBuf::as_path),
        args.get_one::<PathBuf>("library").map(PathBuf::as_path),
        args.get_one::<String>("name").map(String::as_str),
    )?;
    let expected = args.get_one::<String>("sha256");
    let digest = if let (Some(owner), Some(library)) = (&install.owner, &install.library) {
        let Some((library, digest)) = confirm_library(owner, root, library, expected)? else {
            return Ok(());
        };
        install.library = Some(library);
        Some(digest)
    } else {
        ensure!(expected.is_none(), "--sha256 requires a native library");
        None
    };
    let alias = install.save(digest.as_deref(), args.get_flag("override"))?;
    println!("Installed local dependency `{alias}`.");
    Ok(())
}
