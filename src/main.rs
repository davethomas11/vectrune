// src/main.rs
#![cfg(not(target_arch = "wasm32"))]
mod apps;
mod arithmetic;
mod background_jobs;
mod builtins;
mod cache;
mod cli;
mod core;
mod crud_web_fe;
mod environment;
mod equality;
mod execution;
mod lambda_main;
mod lan_invites;
mod memory;
#[allow(dead_code)]
mod native;
mod object_syntax;
mod packages;
mod partitions;
mod rune_ast;
mod rune_parser;
mod service_supervisor;
mod source_syntax;
mod storage;
mod util;
mod vectrune;

use crate::core::{extract_data_sources, extract_schemas, get_app_type};
use crate::rune_ast::{RuneDocument, Value};
use crate::rune_parser::{load_rune_document_from_path, load_rune_document_from_str_with_base};
use crate::util::{api_doc, json_to_xml, log, set_log_level, LogLevel};
use axum::serve;
use clap::{Arg, Command};
use std::convert::TryFrom;
use std::process;
use std::{env, fs};
use tokio::net::TcpListener;

fn main() -> anyhow::Result<()> {
    let mut args = env::args_os();
    // The internal build frontend needs neither the async runtime nor CLI startup.
    if args.nth(1).is_some_and(|arg| arg == "tiny-rune-plan") && args.next().is_none() {
        return cli::tiny_rune::run();
    }
    run_cli()
}

fn run_cli() -> anyhow::Result<()> {
    let preflight = cli_command()
        .mut_arg("port", |_| {
            Arg::new("port")
                .short('p')
                .long("port")
                .value_parser(clap::value_parser!(u16))
        })
        .mut_arg("host", |_| {
            Arg::new("host").long("host").visible_alias("bind")
        });
    if let Ok(matches) = preflight.try_get_matches() {
        environment::configure(&matches)?;
    }
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(run_cli_async(cli_command()))
}

fn cli_command() -> Command {
    Command::new("vectrune")
        .version(env!("CARGO_PKG_VERSION"))
        .author("David Thomas")
        .about("Vectrune: Structured data in motion.")
        .subcommands(cli::developer::commands())
        .subcommands(cli::storage::commands())
        .subcommand(cli::ascii::command())
        .subcommand(cli::audio::command())
        .subcommand(cli::deps::command())
        .subcommand(cli::mcp::command())
        .subcommand(cli::native::command())
        .subcommand(cli::package_command::command())
        .subcommand(cli::tvos::command())
        .subcommand(cli::tiny_rune::command())
        .subcommand(cli::vectormetal::command())
        .subcommand(cli::guppie::command())
        .subcommand(cli::retro::command())
        .subcommand(cli::record::command())
        .subcommand(cli::media::command())
        .subcommand(cli::build::command())
        .subcommand(Command::new("tiny-rune-plan").hide(true))
        .arg(
            Arg::new("env-file")
                .long("env-file")
                .global(true)
                .value_name("PATH")
                .help("Load environment variables from a file, overriding environment profiles"),
        )
        .arg(
            Arg::new("env")
                .long("env")
                .global(true)
                .value_name("PROFILE")
                .help("Select an @Environment profile"),
        )
        .arg(
            Arg::new("SCRIPT")
                .help("Path to the .rune, .vect, or .vectrune script, directory, or '-' to read from STDIN")
                .num_args(1..)
                .action(clap::ArgAction::Append)
                .conflicts_with("ai"),
        )
        .arg(
            Arg::new("secondary-app")
                .long("secondary-app")
                .value_name("RUNE_PATH")
                .action(clap::ArgAction::Append)
                .num_args(1)
                .requires("SCRIPT")
                .conflicts_with_all(["input", "output", "calculate", "transform", "merge-with", "target", "ai", "filter", "chunks-dir"])
                .help("Run another independent HTTP app on its configured host/port; repeat for more apps. Ctrl-C stops the group"),
        )
        .arg(
            Arg::new("input")
                .short('i')
                .long("input")
                .help("Input data type")
                .value_name("input_format")
                .value_parser(["json", "rune", "xml", "yaml"]),
        )
        .arg(
            Arg::new("output")
                .short('o')
                .long("output")
                .help("Output format; web starts a local preview server")
                .value_name("output_format")
                .value_parser(["text", "json", "rune", "xml", "yaml", "curl", "html", "web"]),
        )
        .arg(Arg::new("show-web-fallback").long("show-web-fallback")
            .action(clap::ArgAction::SetTrue).requires("output")
            .help("Show the declared Guppie Canvas 2D switch in browser output"))
        .arg(Arg::new("show-alternate-renders").long("show-alternate-renders")
            .action(clap::ArgAction::SetTrue).requires("output")
            .help("Show declared Guppie alternate renderers in browser output"))
        .arg(Arg::new("target").long("target").conflicts_with("output").value_parser(["web", "desktop"]).help("Pixel presentation host (default: web)"))
        .arg(Arg::new("desktop").long("desktop").requires("SCRIPT").conflicts_with_all(["target", "output", "watch", "secondary-app"]).action(clap::ArgAction::SetTrue).help("Render an ASCII Animator app with original GIF sprites in a window"))
        .arg(Arg::new("pixel-frames").long("pixel-frames").hide(true).value_parser(clap::value_parser!(u64).range(1..)).requires("target"))
        .arg(Arg::new("fullscreen").long("fullscreen").action(clap::ArgAction::SetTrue).requires("target").help("Start the desktop pixel window in fullscreen"))
        .arg(
            Arg::new("build")
                .long("build")
                .value_parser(["android", "ios"])
                .requires("SCRIPT")
                .conflicts_with_all(["output", "input", "calculate", "transform", "merge-with", "filter", "watch", "chunks-dir", "ai", "secondary-app", "target", "desktop"])
                .help("Build a rune-mobile-web app: Android debug APK or unsigned iOS Simulator app"),
        )
        .arg(
            Arg::new("export")
                .long("export")
                .value_parser(["android", "ios"])
                .requires("SCRIPT")
                .conflicts_with_all(["build", "prepare-only", "output", "input", "calculate", "transform", "merge-with", "filter", "watch", "chunks-dir", "ai", "secondary-app", "target", "desktop"])
                .help("Export a Gradle or Xcode project for IDE signing and distribution; no SDKs required"),
        )
        .group(clap::ArgGroup::new("mobile-target").args(["build", "export"]))
        .arg(
            Arg::new("build-dir")
                .long("build-dir")
                .value_name("DIRECTORY")
                .requires("mobile-target")
                .help("Generated mobile project directory (default: <source>/.vectrune/rune-mobile-web)"),
        )
        .arg(
            Arg::new("prepare-only")
                .long("prepare-only")
                .action(clap::ArgAction::SetTrue)
                .requires("build")
                .help("Export the mobile project without installing dependencies or invoking native build tools"),
        )
        .arg(
            Arg::new("path")
                .long("path")
                .help("Path to render when using -o html (default: /)")
                .value_name("ROUTE_PATH")
                .num_args(1)
                .default_value("/"),
        )
        .arg(
            Arg::new("chunks-dir")
                .long("chunks-dir")
                .help("Directory to export dynamic XHR chunks for @Optimizer (e.g. _site/assets/routes)")
                .value_name("CHUNKS_DIR")
                .num_args(1),
        )
        .arg(
            Arg::new("partials-dir")
                .long("partials-dir")
                .help("Directory to export compiled @Partition partial JSON files (e.g. _site/partials)")
                .value_name("PARTIALS_DIR")
                .num_args(1),
        )
        .arg(
            Arg::new("runtime-dir")
                .long("runtime-dir")
                .value_name("DIRECTORY")
                .value_parser(clap::value_parser!(std::path::PathBuf))
                .requires_all(["SCRIPT", "output", "runtime-url"])
                .conflicts_with("calculate")
                .help("Write shared browser runtimes for Rune-Web, game and ASCII Animator HTML exports"),
        )
        .arg(
            Arg::new("game-bundles")
                .long("game-bundles")
                .action(clap::ArgAction::SetTrue)
                .requires("runtime-dir")
                .help("Share Pixel 3D game data and logic alongside the browser runtime"),
        )
        .arg(
            Arg::new("runtime-url")
                .long("runtime-url")
                .value_name("URL_PATH")
                .requires("runtime-dir")
                .help("Browser URL directory for the shared runtimes"),
        )
        .arg(
            Arg::new("preview-map")
                .long("preview-map")
                .value_name("JSON_FILE")
                .value_parser(clap::value_parser!(std::path::PathBuf))
                .requires_all(["SCRIPT", "output"])
                .conflicts_with("calculate")
                .help("Use prebuilt Rune-Web previews from a JSON source-to-URL map"),
        )
        .arg(
            Arg::new("filter")
                .long("filter")
                .help("Filter output to only include sections matching a path, e.g. '@Memory' or '@Page'")
                .value_name("FILTER_PATH"),
        )
        .arg(
            Arg::new("calculate")
                .long("calculate")
                .num_args(1)
                .value_name("EXPR")
                .help("Perform a calculation over data, e.g. 'avg Section.field'"),
        )
        .arg(
            Arg::new("transform")
                .long("transform")
                .num_args(1)
                .value_name("SPEC")
                .help("Transform data into a new document, e.g. '@Target key:[@Section.field]'"),
        )
        .arg(
            Arg::new("merge-with")
                .long("merge-with")
                .num_args(1)
                .value_name("MERGE_SPEC")
                .help("Merge with another document: base_file@selector"),
        )
        .arg(
            Arg::new("log-level")
                .short('l')
                .long("log-level")
                .help("Set log level (debug, info, warn, error)")
                .value_name("LEVEL")
                .value_parser(["debug", "info", "warn", "error"]),
        )
        .arg(
            Arg::new("ai")
                .long("ai")
                .num_args(1)
                .value_name("PROMPT")
                .help("Send a CLI-assistant prompt to the local Ollama instance"),
        )
        .arg(
            Arg::new("ml")
                .long("model")
                .help("Set AI model for --ai prompt (default: phi4)")
                .num_args(1)
                .value_name("MODEL")
                .default_value("phi4"),
        )
        .arg(
            Arg::new("port")
                .short('p')
                .long("port")
                .env("VECTRUNE_PORT")
                .value_name("PORT")
                .help("Override the application HTTP server port")
                .value_parser(clap::value_parser!(u16)),
        )
        .arg(
            Arg::new("host")
                .long("host")
                .visible_alias("bind")
                .env("VECTRUNE_HOST")
                .help("Override the application HTTP server host (default: 127.0.0.1)")
                .value_name("HOST")
                .num_args(1)
                .default_value("127.0.0.1"),
        )
        .arg(
            Arg::new("lan-invites")
                .long("lan-invites")
                .value_name("IPV4")
                .num_args(0..=1)
                .require_equals(true)
                .default_missing_value("auto")
                .requires("SCRIPT")
                .conflicts_with_all(["secondary-app", "output", "input", "build", "export", "desktop", "target", "calculate", "transform", "merge-with", "filter"])
                .help("Advertise a LAN URL for StaticMesh invitations with --bind 0.0.0.0; optionally choose an IPv4 address"),
        )
        .arg(
            Arg::new("transport")
                .long("transport")
                .value_name("TRANSPORT")
                .value_parser(["stdio", "http"])
                .help("Override transport for @App type = MCP (stdio or http)"),
        )
        .arg(
            Arg::new("mute")
                .long("mute")
                .requires("SCRIPT")
                .help("Disable synthesized tones for a directly launched ASCII Animator app")
                .action(clap::ArgAction::SetTrue),
        )
        .arg(
            Arg::new("watch")
                .short('w')
                .long("watch")
                .help("Watch for file changes and automatically restart the server")
                .action(clap::ArgAction::SetTrue),
        )
        .arg(
            Arg::new("params")
                .long("params")
                .value_name("PARAMS")
                .num_args(1)
                .help("Pass initial parameters into @Logic state.params (JSON object or comma-separated key=value pairs, e.g. --params dev=true)"),
        )
        .subcommand(
            Command::new("lambda")
                .about("AWS Lambda tooling for VectRune")
                .subcommand_required(true)
                .subcommand(
                    Command::new("launch")
                        .about("Launch the Lambda runtime for handling AWS lambda Events")
                )
                .subcommand(
                    Command::new("package")
                        .about(
                            "Bundle the runtime, Rune sources, and config into a Lambda artifact",
                        )
                        .arg(
                            Arg::new("rune")
                                .long("rune")
                                .short('r')
                                .num_args(1)
                                .value_name("PATH")
                                .help("Rune file or directory to include (default: app.rune)"),
                        )
                        .arg(
                            Arg::new("config")
                                .long("config")
                                .num_args(1)
                                .value_name("PATH")
                                .help("Optional config file or directory to include"),
                        )
                        .arg(
                            Arg::new("binary")
                                .long("binary")
                                .num_args(1)
                                .value_name("PATH")
                                .help("Path to the Lambda-compatible VectRune binary"),
                        )
                        .arg(
                            Arg::new("mode")
                                .long("mode")
                                .num_args(1)
                                .value_name("MODE")
                                .value_parser(["zip", "container"])
                                .default_value("zip")
                                .help("Select packaging mode"),
                        )
                        .arg(
                            Arg::new("output")
                                .long("output")
                                .short('o')
                                .num_args(1)
                                .value_name("FILE")
                                .help("Output artifact path"),
                        )
                        .arg(
                            Arg::new("image-name")
                                .long("image-name")
                                .num_args(1)
                                .value_name("NAME")
                                .help("Optional container image tag metadata"),
                        ),
                ),
        )
        .subcommand(
            Command::new("sam")
                .about("AWS SAM tooling for VectRune")
                .subcommand_required(true)
                .subcommand(
                    Command::new("generate")
                        .about("Generate a SAM YAML file for a Lambda ZIP bundle")
                        .arg(
                            Arg::new("bundle")
                                .long("bundle")
                                .short('b')
                                .num_args(1)
                                .value_name("PATH")
                                .help("Lambda ZIP bundle to deploy (containing bootstrap and rune files)"),
                        )
                        .arg(
                            Arg::new("output")
                                .long("output")
                                .short('o')
                                .num_args(1)
                                .value_name("FILE")
                                .help("Output SAM YAML file"),
                        ),
                )
                .subcommand(
                    Command::new("local")
                        .about("Run local SAM testing for a Lambda ZIP bundle")
                        .arg(
                            Arg::new("bundle")
                                .long("bundle")
                                .short('b')
                                .num_args(1)
                                .value_name("PATH")
                                .help("Lambda ZIP bundle to test locally (containing bootstrap and rune files)"),
                        )
                        .arg(
                            Arg::new("sam")
                                .long("sam")
                                .short('s')
                                .num_args(1)
                                .value_name("FILE")
                                .help("SAM YAML file to use"),
                        ),
                ),
        )
        .subcommand(
            Command::new("repl")
                .about("Start the Vectrune REPL shell")
                .arg(
                    Arg::new("log-level")
                        .short('l')
                        .long("log-level")
                        .help("Set log level (debug, info, warn, error)")
                        .value_name("LEVEL")
                        .value_parser(["debug", "info", "warn", "error"]),
                )
        )
        .subcommand(
            Command::new("knowledge")
                .about("Knowledge-source tooling for docs and AI exports")
                .subcommand_required(true)
                .subcommand(
                    Command::new("export")
                        .about("Regenerate docs and AI export artifacts from knowledge/")
                        .arg(
                            Arg::new("root")
                                .long("root")
                                .num_args(1)
                                .value_name("PATH")
                                .help("Workspace root containing knowledge/, language/docs/, and documents/ai/"),
                        ),
                ),
        )
}

async fn run_cli_async(command: Command) -> anyhow::Result<()> {
    if is_lambda_env() {
        log(
            LogLevel::Info,
            "Running in AWS Lambda environment, launching Lambda runtime...",
        );
        launch_lambda().await?;
        return Ok(());
    }
    if cli::package_tool::try_run(&command).await? {
        return Ok(());
    }
    let matches = command.get_matches();

    if matches.subcommand_name() == Some("tiny-rune-plan") {
        return cli::tiny_rune::run();
    }

    if let Some(("tiny", args)) = matches.subcommand() {
        let status = cli::tiny_rune::run_command(args)?;
        if status != 0 {
            process::exit(status);
        }
        return Ok(());
    }

    if let Some(("vectormetal", args)) = matches.subcommand() {
        return cli::vectormetal::run(args);
    }

    if let Some(("guppie", args)) = matches.subcommand() {
        return cli::guppie::run(args);
    }

    if let Some(("retro", args)) = matches.subcommand() {
        return cli::retro::run(args);
    }

    if let Some(("record", args)) = matches.subcommand() {
        set_log_level(LogLevel::Error, true);
        crate::util::set_log_stderr();
        return cli::record::run(args);
    }

    if let Some(("media", args)) = matches.subcommand() {
        set_log_level(LogLevel::Error, true);
        crate::util::set_log_stderr();
        return cli::media::run(args);
    }

    if let Some(("build", args)) = matches.subcommand() {
        return cli::build::run(args);
    }

    if let Some(("ascii", args)) = matches.subcommand() {
        set_log_level(LogLevel::Error, true);
        crate::util::set_log_stderr();
        return cli::ascii::run(args);
    }

    if let Some(("audio", args)) = matches.subcommand() {
        set_log_level(LogLevel::Error, true);
        crate::util::set_log_stderr();
        return cli::audio::run(args);
    }

    if let Some(("deps", args)) = matches.subcommand() {
        return cli::deps::run(args).await;
    }

    if let Some(("mcp", args)) = matches.subcommand() {
        // MCP over stdio requires stdout to contain only JSON-RPC messages.
        set_log_level(LogLevel::Error, true);
        crate::util::set_log_stderr();
        return cli::mcp::run(args).await;
    }

    if let Some(("native", args)) = matches.subcommand() {
        return cli::native::run(args);
    }

    if let Some(("command", args)) = matches.subcommand() {
        return cli::package_command::run(args);
    }

    if let Some(("tvos", args)) = matches.subcommand() {
        set_log_level(LogLevel::Error, true);
        crate::util::set_log_stderr();
        return cli::tvos::run(args);
    }

    if let Some((name @ ("db" | "events"), args)) = matches.subcommand() {
        set_log_level(LogLevel::Error, true);
        return cli::storage::run(name, args).await;
    }

    if let Some((name @ ("doctor" | "check" | "test" | "fmt"), args)) = matches.subcommand() {
        // Runtime logs must not corrupt machine-readable command output.
        set_log_level(LogLevel::Error, true);
        crate::util::set_log_stderr();
        let success = cli::developer::run(name, args).await?;
        if !success {
            process::exit(1);
        }
        return Ok(());
    }

    let log_level = matches
        .get_one::<String>("log-level")
        .map(|s| s.as_str())
        .or_else(|| {
            if let Some(("repl", repl_matches)) = matches.subcommand() {
                repl_matches
                    .get_one::<String>("log-level")
                    .map(|s| s.as_str())
            } else {
                None
            }
        });

    match log_level {
        Some("debug") => set_log_level(LogLevel::Debug, false),
        Some("info") => set_log_level(LogLevel::Info, false),
        Some("warn") => set_log_level(LogLevel::Warn, false),
        Some("error") => set_log_level(LogLevel::Error, false),
        _ => set_log_level(LogLevel::Info, true),
    }

    if let Some(("lambda", lambda_matches)) = matches.subcommand() {
        match lambda_matches.subcommand() {
            Some(("package", _)) => {
                cli::handle_lambda(lambda_matches)?;
                return Ok(());
            }
            Some(("launch", _)) => launch_lambda().await?,
            _ => {
                cli::handle_lambda(lambda_matches)?;
                return Ok(());
            }
        }
    }

    if let Some(("sam", sam_matches)) = matches.subcommand() {
        match sam_matches.subcommand() {
            Some(("generate", generate_matches)) => {
                let bundle_path = generate_matches
                    .get_one::<String>("bundle")
                    .map(|s| s.as_str())
                    .unwrap_or("dist/vectrune-lambda.zip");
                let output_path = generate_matches
                    .get_one::<String>("output")
                    .map(|s| s.as_str())
                    .unwrap_or("sam.yaml");
                cli::handle_sam_generate(bundle_path, output_path)?;
                return Ok(());
            }
            Some(("local", local_matches)) => {
                let bundle_path = local_matches
                    .get_one::<String>("bundle")
                    .map(|s| s.as_str())
                    .unwrap_or("dist/vectrune-lambda.zip");
                let sam_path = local_matches
                    .get_one::<String>("sam")
                    .map(|s| s.as_str())
                    .unwrap_or("sam.yaml");
                cli::handle_sam_local(bundle_path, sam_path)?;
                return Ok(());
            }
            _ => {}
        }
    }

    if let Some(("repl", _)) = matches.subcommand() {
        crate::cli::handle_repl().await?;
        return Ok(());
    }

    if let Some(("knowledge", knowledge_matches)) = matches.subcommand() {
        cli::handle_knowledge(knowledge_matches)?;
        return Ok(());
    }

    // Use gemini-1.5-flash for free google access, but allow override for users with local models or Ollama Pro
    // Requires Google AI key set as environment variable GEMINI_API_KEY
    let model = matches.get_one::<String>("ml").map(|s| s.as_str());
    let output_format = matches.get_one::<String>("output").map(|s| s.as_str());
    let shared_runtime = matches
        .get_one::<std::path::PathBuf>("runtime-dir")
        .zip(matches.get_one::<String>("runtime-url"))
        .map(|(directory, url)| (directory.as_path(), url.as_str()));
    let preview_map = matches.get_one::<std::path::PathBuf>("preview-map");
    anyhow::ensure!(
        (shared_runtime.is_none() && preview_map.is_none()) || output_format == Some("html"),
        "--runtime-dir, --runtime-url, and --preview-map require -o html"
    );
    let input_format = matches.get_one::<String>("input").map(|s| s.as_str());
    let calc_expr = matches.get_one::<String>("calculate").map(|s| s.as_str());
    let transform_spec = matches.get_one::<String>("transform").map(|s| s.as_str());
    let merge_spec = matches.get_one::<String>("merge-with").map(|s| s.as_str());
    let ai_prompt = matches.get_one::<String>("ai").map(|s| s.as_str());
    let port_override = matches.get_one::<u16>("port").copied();
    let host_override = matches.get_one::<String>("host").map(|s| s.as_str());
    let lan_invites = matches.get_one::<String>("lan-invites").map(String::as_str);
    let watch_files = matches.get_flag("watch");
    let filter_path = matches.get_one::<String>("filter").map(|s| s.as_str());
    let render_path = matches
        .get_one::<String>("path")
        .map(|s| s.as_str())
        .unwrap_or("/");
    if output_format == Some("web") {
        anyhow::ensure!(
            calc_expr.is_none() && transform_spec.is_none() && merge_spec.is_none()
                && filter_path.is_none()
                && matches.get_one::<String>("chunks-dir").is_none()
                && matches.get_one::<String>("partials-dir").is_none(),
            "-o web cannot be combined with calculation, transformation, filtering, or export directories"
        );
    }

    if let Some(prompt) = ai_prompt {
        cli::handle_ai(prompt, model).await?;
        return Ok(());
    }

    let script_paths: Vec<&str> = match matches.get_many::<String>("SCRIPT") {
        Some(paths) => paths.map(|s| s.as_str()).collect(),
        None => {
            log(
                LogLevel::Error,
                "No Vectrune script provided. Pass a .rune file, .vect file, .vectrune file, directory, or '-' for STDIN.",
            );
            process::exit(1);
        }
    };

    if let Some(secondary) = matches.get_many::<String>("secondary-app") {
        anyhow::ensure!(
            script_paths.len() == 1 && script_paths[0] != "-",
            "--secondary-app requires exactly one primary Rune app path"
        );
        let paths: Vec<_> = std::iter::once(script_paths[0])
            .chain(secondary.map(String::as_str))
            .map(std::path::PathBuf::from)
            .collect();
        return cli::serve::run(&paths, port_override, host_override, watch_files).await;
    }
    if let Some(target) = matches
        .get_one::<String>("build")
        .or_else(|| matches.get_one::<String>("export"))
    {
        anyhow::ensure!(
            script_paths.len() == 1 && script_paths[0] != "-",
            "--build/--export requires exactly one Rune file or directory"
        );
        let mode = if matches.contains_id("export") {
            cli::mobile_web::Mode::Export
        } else if matches.get_flag("prepare-only") {
            cli::mobile_web::Mode::Prepare
        } else {
            cli::mobile_web::Mode::Build
        };
        cli::mobile_web::build(
            std::path::Path::new(script_paths[0]),
            target,
            matches
                .get_one::<String>("build-dir")
                .map(std::path::Path::new),
            mode,
        )
        .await?;
        return Ok(());
    }

    if input_format.is_none()
        && calc_expr.is_none()
        && transform_spec.is_none()
        && merge_spec.is_none()
        && output_format.is_none()
        && script_paths.len() == 1
        && script_paths[0] != "-"
    {
        let script_path = std::path::Path::new(script_paths[0]);
        match script_path.extension().and_then(|s| s.to_str()) {
            Some("vect") => {
                cli::handle_vect_file(script_path)?;
                return Ok(());
            }
            Some("vectrune") => {
                cli::handle_vectrune_file(script_path)?;
                return Ok(());
            }
            _ => {}
        }
    }

    if input_format.is_none()
        && script_paths.iter().any(|path| {
            *path != "-"
                && std::path::Path::new(path)
                    .extension()
                    .and_then(|s| s.to_str())
                    == Some("vect")
        })
    {
        return Err(anyhow::anyhow!(
            ".vect prototype execution currently supports a single .vect file with no --input, --output, --calculate, --transform, or --merge-with flags"
        ));
    }

    if input_format.is_none()
        && script_paths.iter().any(|path| {
            *path != "-"
                && std::path::Path::new(path)
                    .extension()
                    .and_then(|s| s.to_str())
                    == Some("vectrune")
        })
    {
        return Err(anyhow::anyhow!(
            ".vectrune prototype execution currently supports a single .vectrune file with no --input, --output, --calculate, --transform, or --merge-with flags"
        ));
    }

    let watch_rx = if watch_files {
        log(
            LogLevel::Info,
            "Watch mode enabled (-w). Changes will trigger server restart.",
        );
        let watcher_paths: Vec<&str> = script_paths.iter().map(|s| s.as_ref()).collect();
        Some(cli::start_file_watcher(watcher_paths)?)
    } else {
        None
    };

    loop {
        let mut doc: Option<RuneDocument> = None;
        let mut web_source: Option<String> = None;

        for path_str in &script_paths {
            if *path_str == "-" {
                use std::io::Read;
                let mut buf = String::new();
                std::io::stdin()
                    .read_to_string(&mut buf)
                    .unwrap_or_else(|err| {
                        log(
                            LogLevel::Error,
                            &format!("Error reading script from STDIN: {}", err),
                        );
                        process::exit(1);
                    });
                if output_format == Some("web") && script_paths.len() == 1 {
                    web_source = Some(buf.clone());
                }
                let stdin_doc = parse_content("-", &buf, input_format)?;
                if let Some(ref mut d) = doc {
                    d.merge(stdin_doc);
                } else {
                    doc = Some(stdin_doc);
                }
            } else {
                let path = std::path::Path::new(path_str);
                if matches!(input_format, None | Some("rune"))
                    && (path.is_dir() || path.extension().and_then(|s| s.to_str()) == Some("rune"))
                {
                    if output_format == Some("web") && script_paths.len() == 1 && path.is_file() {
                        web_source = Some(fs::read_to_string(path)?);
                    }
                    let file_doc =
                        load_rune_document_from_path(path).map_err(|e| anyhow::anyhow!(e))?;
                    if let Some(ref mut d) = doc {
                        d.merge(file_doc);
                    } else {
                        doc = Some(file_doc);
                    }
                } else {
                    let content = fs::read_to_string(path).unwrap_or_else(|err| {
                        log(
                            LogLevel::Error,
                            &format!("Error reading script {}: {}", path_str, err),
                        );
                        process::exit(1);
                    });
                    if output_format == Some("web") && script_paths.len() == 1 {
                        web_source = Some(content.clone());
                    }
                    let file_doc = parse_content(path_str, &content, input_format)?;
                    if let Some(ref mut d) = doc {
                        d.merge(file_doc);
                    } else {
                        doc = Some(file_doc);
                    }
                }
            }
        }

        let mut doc = doc.ok_or_else(|| anyhow::anyhow!("No documents loaded."))?;

        // Calculation mode
        if let Some(expr) = calc_expr {
            if let Err(e) = crate::cli::handle_calculate(&doc, expr) {
                log(LogLevel::Error, &format!("{}", e));
                process::exit(1);
            }
            process::exit(0);
        }

        // Transform mode
        if let Some(spec) = transform_spec {
            match crate::cli::handle_transform(&doc, spec) {
                Ok(new_doc) => {
                    doc.update_from(&new_doc);
                }
                Err(e) => {
                    log(LogLevel::Error, &format!("Transform error: {}", e));
                    process::exit(1);
                }
            }
        }

        // Merge mode
        if let Some(spec) = merge_spec {
            match crate::cli::handle_merge(&doc, spec) {
                Ok(merged_doc) => {
                    doc = merged_doc;
                }
                Err(e) => {
                    log(LogLevel::Error, &format!("Merge error: {}", e));
                    process::exit(1);
                }
            }
        }

        if let Some(raw_params) = matches.get_one::<String>("params") {
            let parsed = parse_cli_params(raw_params)?;
            apply_cli_params(&mut doc, &parsed);
        }

        let app_type = get_app_type(&doc);
        if matches!(output_format, Some("web" | "html"))
            && app_type
                .as_deref()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("guppie"))
        {
            anyhow::ensure!(
                script_paths.len() == 1 && script_paths[0] != "-" && !matches.get_flag("watch"),
                "Guppie browser output requires one source file and does not support --watch"
            );
            anyhow::ensure!(
                preview_map.is_none() && matches.get_one::<String>("params").is_none()
                    && matches.get_one::<String>("target").is_none()
                    && matches.get_one::<String>("transport").is_none()
                    && !matches.get_flag("desktop") && !matches.get_flag("mute")
                    && lan_invites.is_none()
                    && matches.value_source("path") != Some(clap::parser::ValueSource::CommandLine),
                "Guppie browser output does not support preview map, target, transport, mute, params, or path options"
            );
            anyhow::ensure!(
                output_format != Some("html")
                    || (calc_expr.is_none() && transform_spec.is_none() && merge_spec.is_none()
                        && filter_path.is_none() && matches.get_one::<String>("chunks-dir").is_none()
                        && matches.get_one::<String>("partials-dir").is_none()
                        && matches.value_source("host") != Some(clap::parser::ValueSource::CommandLine)
                        && matches.value_source("port") != Some(clap::parser::ValueSource::CommandLine)),
                "Guppie HTML export does not support calculation, transformation, filtering, export directories, host, or port options"
            );
            let html = cli::guppie::web_html(
                &doc,
                std::path::Path::new(script_paths[0]),
                matches.get_flag("show-web-fallback"),
                matches.get_flag("show-alternate-renders"),
                shared_runtime,
                output_format == Some("web"),
            )?;
            if output_format == Some("html") {
                crate::util::set_log_stderr();
                println!("{html}");
            } else {
                cli::web::serve(doc, None, Some(html), host_override, port_override, None).await?;
            }
            break;
        }
        if matches!(output_format, Some("web" | "html"))
            && app_type
                .as_deref()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("retro"))
        {
            anyhow::ensure!(
                script_paths.len() == 1 && script_paths[0] != "-" && !matches.get_flag("watch"),
                "Retro web preview requires one source file and does not support --watch"
            );
            let html = crate::apps::retro::web_preview::compile_retro_web_html(&doc, None)?;
            if output_format == Some("html") {
                crate::util::set_log_stderr();
                println!("{html}");
            } else {
                cli::web::serve(doc, None, Some(html), host_override, port_override, None).await?;
            }
            break;
        }
        anyhow::ensure!(
            !matches.get_flag("show-web-fallback") && !matches.get_flag("show-alternate-renders"),
            "--show-web-fallback and --show-alternate-renders require Guppie -o web or -o html"
        );
        if output_format.is_none()
            && app_type
                .as_deref()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("guppie"))
        {
            anyhow::ensure!(
                script_paths.len() == 1 && script_paths[0] != "-" && !matches.get_flag("watch"),
                "Guppie preview requires one source file and does not support --watch"
            );
            anyhow::ensure!(
                matches.get_one::<String>("target").is_none()
                    && matches.get_one::<String>("transport").is_none()
                    && !matches.get_flag("desktop")
                    && !matches.get_flag("mute")
                    && shared_runtime.is_none()
                    && preview_map.is_none(),
                "Guppie preview does not support --target, --transport, --desktop, --mute, or web runtime options"
            );
            #[cfg(feature = "guppie-preview")]
            {
                cli::guppie::preview(&doc, std::path::Path::new(script_paths[0]))?;
                break;
            }
            #[cfg(not(feature = "guppie-preview"))]
            anyhow::bail!("Guppie preview is unavailable in this build; use vectrune build");
        }
        let is_rune_web = matches!(
            get_frontend_type(&doc),
            Some("rune-web" | "rune-mobile-web")
        );
        if output_format == Some("web") && !is_rune_web {
            anyhow::ensure!(
                matches.get_one::<String>("params").is_none() && lan_invites.is_none()
                    && matches.value_source("path") != Some(clap::parser::ValueSource::CommandLine),
                "Document and VectorMetal web previews do not support --params, --lan-invites, or --path"
            );
            let module = if app_type
                .as_deref()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("vectormetal"))
            {
                anyhow::ensure!(
                    matches!(input_format, None | Some("rune")),
                    "VectorMetal web preview requires Rune source"
                );
                let source = web_source.as_deref().ok_or_else(|| {
                    anyhow::anyhow!("VectorMetal web preview requires one source file or stdin")
                })?;
                Some(cli::vectormetal::compile_web_module(source)?)
            } else {
                None
            };
            if cli::web::serve(
                doc,
                module,
                None,
                host_override,
                port_override,
                watch_rx.as_ref(),
            )
            .await?
            {
                log(LogLevel::Info, "File change detected. Restarting server...");
                if let Some(rx) = &watch_rx {
                    while rx.try_recv().is_ok() {}
                }
                continue;
            }
            break;
        }
        let output_format = if output_format == Some("web") && is_rune_web {
            None
        } else {
            output_format
        };
        let game_bundles = matches.get_flag("game-bundles");
        anyhow::ensure!(
            !game_bundles
                || app_type
                    .as_deref()
                    .is_some_and(|t| t.eq_ignore_ascii_case("pixel-3d")),
            "--game-bundles requires a Pixel 3D HTML export"
        );
        if shared_runtime.is_some() || preview_map.is_some() {
            let web_frontend = matches!(
                get_frontend_type(&doc),
                Some("rune-web" | "rune-mobile-web")
            );
            let game = app_type.as_deref().is_some_and(|kind| {
                ["pixel", "pixel-3d", "sprite2d", "ascii-animator"]
                    .iter()
                    .any(|game| kind.eq_ignore_ascii_case(game))
            });
            anyhow::ensure!(
                shared_runtime.is_none() || web_frontend || game,
                "--runtime-dir and --runtime-url require a Rune-Web, Sprite2D, Pixel, Pixel 3D, or ASCII Animator HTML export"
            );
            anyhow::ensure!(
                preview_map.is_none() || (web_frontend && !game),
                "--preview-map requires a Rune-Web HTML export"
            );
        }
        if output_format.is_none()
            && app_type
                .as_deref()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("vectormetal"))
        {
            anyhow::bail!(
                "VectorMetal programs must be compiled with `vectrune vectormetal build`"
            );
        }
        if output_format.is_none()
            && app_type
                .as_deref()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("retro"))
        {
            anyhow::bail!(
                "Retro games must be checked or compiled with `vectrune retro check` or `vectrune retro build --chipset <nes|genesis|snes>`"
            );
        }
        if output_format.is_none() && !doc.native_imports.is_empty() {
            anyhow::ensure!(
                app_type
                    .as_deref()
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("REST"))
                    && !script_paths.contains(&"-"),
                "Native packages require a file-backed REST application"
            );
        }
        if output_format.is_none()
            && doc
                .sections
                .iter()
                .any(|section| section.path.first().is_some_and(|p| p == "BackgroundJob"))
        {
            anyhow::ensure!(
                app_type
                    .as_deref()
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("REST")
                        || kind.eq_ignore_ascii_case("GRAPHQL")
                        || kind.eq_ignore_ascii_case("MCP")),
                "@BackgroundJob requires a REST, GraphQL, or MCP app"
            );
        }

        if matches.get_one::<String>("transport").is_some() {
            anyhow::ensure!(
                app_type
                    .as_deref()
                    .is_some_and(|t| t.eq_ignore_ascii_case("MCP")),
                "--transport is only supported for @App type = MCP"
            );
        }

        anyhow::ensure!(
            !matches.get_flag("mute")
                || app_type
                    .as_deref()
                    .is_some_and(|t| t.eq_ignore_ascii_case("ascii-animator")),
            "--mute is only supported for ASCII Animator apps"
        );
        anyhow::ensure!(
            !matches.get_flag("desktop")
                || app_type
                    .as_deref()
                    .is_some_and(|t| t.eq_ignore_ascii_case("ascii-animator")),
            "--desktop is only supported for ASCII Animator apps"
        );

        if app_type
            .as_deref()
            .is_some_and(|t| t.eq_ignore_ascii_case("ascii-animator"))
            && output_format.is_none()
        {
            anyhow::ensure!(
                !matches.get_flag("watch") && matches.get_one::<String>("target").is_none(),
                "ASCII Animator does not support --watch or --target"
            );
            if matches.get_flag("desktop") {
                #[cfg(feature = "pixel-desktop")]
                apps::ascii_animator::desktop::run(
                    apps::ascii_animator::compile(&doc)?,
                    matches.get_flag("mute"),
                    None,
                )?;
                #[cfg(not(feature = "pixel-desktop"))]
                anyhow::bail!("ASCII desktop requires cargo run --features pixel-desktop -- <file.rune> --desktop");
            } else {
                apps::ascii_animator::run(
                    apps::ascii_animator::compile(&doc)?,
                    None,
                    false,
                    &[],
                    matches.get_flag("mute"),
                    &[],
                )?;
            }
            break;
        }

        if matches.get_one::<String>("target").is_some() {
            anyhow::ensure!(
                app_type
                    .as_deref()
                    .is_some_and(|t| t.eq_ignore_ascii_case("pixel")
                        || t.eq_ignore_ascii_case("pixel-3d")
                        || t.eq_ignore_ascii_case("sprite2d")),
                "--target is only supported for @App type = pixel, pixel-3d, or sprite2d"
            );
        }
        if matches.get_flag("fullscreen") || matches.get_one::<u64>("pixel-frames").is_some() {
            anyhow::ensure!(
                matches
                    .get_one::<String>("target")
                    .is_some_and(|t| t == "desktop"),
                "--fullscreen and --pixel-frames require --target desktop"
            );
        }
        if app_type
            .as_deref()
            .is_some_and(|t| t.eq_ignore_ascii_case("pixel"))
        {
            if output_format == Some("html") {
                crate::util::set_log_stderr();
                println!("{}", apps::pixel::export_html(&doc, shared_runtime).await?);
                break;
            }
            if matches
                .get_one::<String>("target")
                .is_some_and(|s| s == "desktop")
            {
                #[cfg(feature = "pixel-desktop")]
                {
                    apps::pixel::desktop::run(
                        &apps::pixel::compile(&doc)?,
                        matches.get_flag("fullscreen"),
                        matches.get_one::<u64>("pixel-frames").copied(),
                    )?;
                    break;
                }
                #[cfg(not(feature = "pixel-desktop"))]
                anyhow::bail!("Desktop pixel host requires cargo run --features pixel-desktop -- <game.rune> --target desktop; web and HTML export work in all builds");
            }
        }
        if app_type
            .as_deref()
            .is_some_and(|t| t.eq_ignore_ascii_case("pixel-3d"))
        {
            if output_format == Some("html") {
                crate::util::set_log_stderr();
                println!(
                    "{}",
                    if game_bundles {
                        let (directory, prefix) = shared_runtime
                            .ok_or_else(|| anyhow::anyhow!("Missing shared runtime"))?;
                        apps::pixel3d::export_bundled_html(&doc, directory, prefix).await?
                    } else {
                        apps::pixel3d::export_html(&doc, shared_runtime).await?
                    }
                );
                break;
            }
            if matches
                .get_one::<String>("target")
                .is_some_and(|s| s == "desktop")
            {
                #[cfg(feature = "pixel-desktop")]
                {
                    apps::pixel3d::desktop::run(
                        &apps::pixel3d::compile(&doc)?,
                        matches.get_flag("fullscreen"),
                        matches.get_one::<u64>("pixel-frames").copied(),
                    )?;
                    break;
                }
                #[cfg(not(feature = "pixel-desktop"))]
                anyhow::bail!("Desktop pixel host requires cargo run --features pixel-desktop -- <game.rune> --target desktop; web and HTML export work in all builds");
            }
        }
        if app_type
            .as_deref()
            .is_some_and(|t| t.eq_ignore_ascii_case("sprite2d"))
        {
            if output_format == Some("html") {
                crate::util::set_log_stderr();
                if let Some(dir) = matches
                    .get_one::<String>("partials-dir")
                    .or_else(|| matches.get_one::<String>("chunks-dir"))
                {
                    crate::partitions::export_partials(&doc, std::path::Path::new(dir), None)?;
                }
                println!(
                    "{}",
                    apps::sprite2d::export_html(&doc, shared_runtime).await?
                );
                break;
            }
            if matches
                .get_one::<String>("target")
                .is_some_and(|s| s == "desktop")
            {
                anyhow::bail!("Desktop sprite2d GPU host is planned for the next milestone; web server and --output html work today");
            }
        }

        if output_format == Some("html") {
            if app_type
                .as_deref()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("ascii-animator"))
            {
                crate::util::set_log_stderr();
                println!(
                    "{}",
                    apps::ascii_animator::export_html(&doc, shared_runtime)?
                );
                break;
            }
            let chunks_dir = matches.get_one::<String>("chunks-dir").map(|s| s.as_str());
            let partials_dir = matches
                .get_one::<String>("partials-dir")
                .map(|s| s.as_str());
            match get_frontend_type(&doc) {
                Some("rune-web" | "rune-mobile-web") => {
                    let preview_urls = preview_map
                        .map(|path| apps::rune_web::load_preview_urls(path))
                        .transpose()?;
                    if let Some(dir) = chunks_dir {
                        let page_name = doc
                            .sections
                            .iter()
                            .find(|s| s.path.first().map(|p| p.as_str()) == Some("Frontend"))
                            .and_then(|s| s.kv.get("page"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("index");
                        apps::rune_web::export_optimizer_chunks(
                            &doc,
                            page_name,
                            std::path::Path::new(dir),
                            preview_urls.as_ref(),
                        )?;
                    }
                    if let Some(dir) = partials_dir {
                        crate::partitions::export_partials(&doc, std::path::Path::new(dir), None)?;
                    }
                    let html = apps::rune_web::export_static_html(
                        &doc,
                        render_path,
                        shared_runtime,
                        preview_urls.as_ref(),
                    )
                    .await?;
                    println!("{}", html);
                    break;
                }
                Some("static") => {
                    let html = render_static_html_for_path(&doc, &script_paths, render_path)?;
                    println!("{}", html);
                    break;
                }
                _ => {
                    return Err(anyhow::anyhow!(
                        "-o html requires @Frontend type = rune-web, rune-mobile-web or static"
                    ));
                }
            }
        }

        if app_type
            .as_deref()
            .is_some_and(|t| t.eq_ignore_ascii_case("MCP"))
            && output_format.is_none()
        {
            let cli_transport = matches.get_one::<String>("transport").map(String::as_str);
            let cli_host_or_port = port_override.is_some()
                || matches.value_source("host") == Some(clap::parser::ValueSource::CommandLine);
            let transport = apps::mcp::resolve_transport(&doc, cli_transport, cli_host_or_port)?;
            if transport == apps::mcp::McpTransport::Stdio {
                let rune_dir = if script_paths.contains(&"-") {
                    env::current_dir()?
                } else {
                    let p = std::path::Path::new(script_paths[0]);
                    if p.is_dir() {
                        p.to_path_buf()
                    } else {
                        p.parent()
                            .filter(|p| !p.as_os_str().is_empty())
                            .map(|p| p.to_path_buf())
                            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
                    }
                };
                let state = crate::core::AppState {
                    doc: std::sync::Arc::new(doc.clone()),
                    schemas: std::sync::Arc::new(extract_schemas(&doc)),
                    data_sources: std::sync::Arc::new(extract_data_sources(&doc)),
                    path: rune_dir,
                };
                apps::mcp::run_stdio(state).await?;
                break;
            }
        }

        if app_type
            .as_ref()
            .map(|t| crate::apps::app_type_supported(t))
            .unwrap_or(false)
            && output_format == None
        {
            let doc_host = doc
                .get_section("App")
                .and_then(|sec| sec.kv.get("host"))
                .and_then(|val| val.as_str());
            let effective_host = host_override.or(doc_host).unwrap_or("127.0.0.1");
            let lan_page_path = lan_invites
                .map(|_| lan_invites::frontend_path(&doc, effective_host))
                .transpose()?;
            let doc_port = doc
                .get_section("App")
                .and_then(|sec| sec.kv.get("port"))
                .and_then(|val| val.as_u64())
                .and_then(|v| u16::try_from(v).ok());
            let effective_port = port_override.unwrap_or(doc_port.unwrap_or(3000));

            log(
                LogLevel::Info,
                &format!(
                    "Starting Vectrune {} application...",
                    app_type.as_deref().unwrap_or("REST")
                ),
            );
            log(LogLevel::Info, "Press Ctrl+C to stop the server.");
            log(LogLevel::Debug, &format!("Config: \n{}", api_doc(&doc)));

            let rune_dir = if script_paths.contains(&"-") {
                env::current_dir()?
            } else {
                let p = std::path::Path::new(script_paths[0]);
                if p.is_dir() {
                    p.to_path_buf()
                } else {
                    p.parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .map(|p| p.to_path_buf())
                        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
                }
            };

            let schemas = std::sync::Arc::new(extract_schemas(&doc));
            let data_sources = std::sync::Arc::new(extract_data_sources(&doc));
            let job_state = crate::core::AppState {
                doc: std::sync::Arc::new(doc.clone()),
                schemas: schemas.clone(),
                data_sources: data_sources.clone(),
                path: rune_dir.clone(),
            };
            let (runtime, jobs) = background_jobs::runtime::Runtime::compile(&job_state)?;
            if !jobs.is_empty() || !runtime.is_empty() {
                let host_address = format!("{}:{}", effective_host, effective_port);
                let listener = TcpListener::bind(&host_address).await?;
                let prepared = background_jobs::Prepared {
                    label: script_paths[0].to_string(),
                    listener,
                    state: job_state,
                    jobs,
                    runtime,
                };
                let restart = background_jobs::run_with_router(
                    vec![prepared],
                    watch_rx.as_ref(),
                    |listener, router| {
                        lan_invites::configure(listener, router, lan_invites.zip(lan_page_path))
                    },
                )
                .await?;
                if restart {
                    log(LogLevel::Info, "File change detected. Restarting server...");
                    if let Some(rx) = &watch_rx {
                        while rx.try_recv().is_ok() {}
                    }
                    continue;
                }
                break;
            }
            if app_type.as_deref().is_some_and(|v| {
                v.eq_ignore_ascii_case("rune-db") || v.eq_ignore_ascii_case("vect-event")
            }) {
                storage::server::validate(
                    &crate::core::AppState {
                        doc: std::sync::Arc::new(doc.clone()),
                        schemas: schemas.clone(),
                        data_sources: data_sources.clone(),
                        path: rune_dir.clone(),
                    },
                    effective_host,
                )?;
            }
            let app = apps::build_vectrune_router(
                std::sync::Arc::new(doc.clone()),
                schemas.clone(),
                data_sources.clone(),
                rune_dir.clone(),
            )
            .await;
            let host_address = format!("{}:{}", effective_host, effective_port);
            let listener = TcpListener::bind(host_address.clone()).await?;
            log(
                LogLevel::Info,
                &format!("Vectrune runtime listening on http://{}", host_address),
            );
            let app = lan_invites::configure(&listener, app, lan_invites.zip(lan_page_path))?;

            if let Some(ref rx) = watch_rx {
                let (close_tx, close_rx) = tokio::sync::oneshot::channel::<()>();
                let server = serve(listener, app).with_graceful_shutdown(async {
                    let _ = close_rx.await;
                });

                tokio::select! {
                    _ = server => {
                        log(LogLevel::Info, "Server stopped.");
                        break;
                    }
                    _ = async {
                        // Wait for a change
                        while rx.try_recv().is_ok() {} // Clear any pending
                        loop {
                            if rx.try_recv().is_ok() {
                                break;
                            }
                            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                        }
                    } => {
                        log(LogLevel::Info, "File change detected. Restarting server...");
                        let _ = close_tx.send(());
                        // Give it a moment to release the port
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                        continue;
                    }
                }
            } else {
                serve(listener, app).await?;
                break;
            }
        } else {
            // Non-server mode: curl generation or document output
            if app_type == Some("REST".to_string()) && output_format == Some("curl") {
                let doc_port = doc
                    .get_section("App")
                    .and_then(|sec| sec.kv.get("port"))
                    .and_then(|val| val.as_u64())
                    .unwrap_or(3000);
                let doc_host = doc
                    .get_section("App")
                    .and_then(|sec| sec.kv.get("host"))
                    .and_then(|val| val.as_str())
                    .unwrap_or("localhost");
                let host_port = format!("{}:{}", doc_host, doc_port);
                let routes = doc.get_sections("Route");
                for route in routes {
                    if let Some(path) = route.path.join("/").strip_prefix("Route/").and_then(|p| {
                        p.strip_prefix(&format!(
                            "{}/",
                            route.path.get(1).map(|s| s.as_str()).unwrap_or("GET")
                        ))
                    }) {
                        let method = route.path.get(1).map(|s| s.as_str()).unwrap_or("GET");
                        if method == "CRUD" {
                            let collection_path = path;
                            let mut obj_body = String::from("{");
                            if let Some(Value::String(schema_name)) = route.kv.get("schema") {
                                if let Some(schema_section) = doc.sections.iter().find(|sec| {
                                    sec.path.len() == 2
                                        && sec.path[0] == "Schema"
                                        && sec.path[1] == *schema_name
                                }) {
                                    let mut first = true;
                                    for (field, typ) in &schema_section.kv {
                                        if !first {
                                            obj_body.push_str(",\n");
                                        } else {
                                            first = false;
                                        }
                                        let example = match typ.as_str().unwrap_or("") {
                                            "string" => format!("  \"{}\": \"example\"", field),
                                            "number" => format!("  \"{}\": 123", field),
                                            "bool" => format!("  \"{}\": true", field),
                                            _ => format!("  \"{}\": null", field),
                                        };
                                        obj_body.push_str(&example);
                                    }
                                }
                            }
                            obj_body.push_str("\n}");
                            println!("curl -X GET    http://{}/{}", host_port, collection_path);
                            println!("curl -X POST   http://{}/{} \\", host_port, collection_path);
                            println!("     -H 'Content-Type: application/json' \\");
                            println!("     -d '{}'", obj_body.replace('\'', "\\'"));
                            println!(
                                "curl -X GET    http://{}/{}/123",
                                host_port, collection_path
                            );
                            println!(
                                "curl -X PUT    http://{}/{}/123 \\",
                                host_port, collection_path
                            );
                            println!("     -H 'Content-Type: application/json' \\");
                            println!("     -d '{}'", obj_body.replace('\'', "\\'"));
                            println!(
                                "curl -X DELETE http://{}/{}/123",
                                host_port, collection_path
                            );
                            continue;
                        }
                        let mut curl_cmd =
                            format!("curl -X {} http://{}/{}", method, host_port, path);
                        if let Some(Value::String(desc)) = route.kv.get("description") {
                            curl_cmd.push_str(&format!("  # {}", desc));
                        }
                        println!("{}", curl_cmd);
                    }
                }
                break;
            }

            // Document output (json, xml, yaml, text, rune, or default)
            log(LogLevel::Debug, "Parsed Vectrune script:");

            // Apply filter if specified
            if let Some(filter) = filter_path {
                doc = apply_filter(&doc, filter);
            }

            match output_format {
                Some("json") => {
                    let json_output =
                        serde_json::to_string_pretty(&doc.to_json()).unwrap_or_else(|err| {
                            log(
                                LogLevel::Error,
                                &format!("Error converting to JSON: {}", err),
                            );
                            process::exit(1);
                        });
                    println!("{}", json_output);
                }
                Some("text") => {
                    println!("{}", doc);
                }
                Some("rune") => {
                    println!("{}", doc);
                }
                Some("xml") => {
                    let xml_output = json_to_xml(&doc.to_json(), "root");
                    println!("{}", xml_output);
                }
                Some("yaml") => {
                    let yaml_output =
                        crate::util::yaml::to_string(&doc.to_json()).unwrap_or_else(|err| {
                            eprintln!("Error converting to YAML: {}", err);
                            process::exit(1);
                        });
                    println!("{}", yaml_output);
                }
                _ => {
                    println!("{}", doc);
                }
            }
            break;
        }
    }
    Ok(())
}

fn parse_content(
    path: &str,
    content: &str,
    input_format: Option<&str>,
) -> anyhow::Result<crate::rune_ast::RuneDocument> {
    match input_format {
        Some("json") => {
            let json_value: serde_json::Value = serde_json::from_str(content)?;
            Ok(crate::rune_ast::RuneDocument::from_json(&json_value))
        }
        Some("xml") => {
            crate::rune_ast::RuneDocument::from_xml(content).map_err(|e| anyhow::anyhow!(e))
        }
        Some("yaml") => {
            crate::rune_ast::RuneDocument::from_yaml(content).map_err(|e| anyhow::anyhow!(e))
        }
        _ => {
            let base_dir = std::env::current_dir()?;
            load_rune_document_from_str_with_base(content, &base_dir, path)
                .map_err(|e| anyhow::anyhow!(e))
        }
    }
}

async fn launch_lambda() -> std::io::Result<()> {
    match lambda_main::launch().await {
        Ok(_) => Ok(()),
        Err(e) => {
            log(
                LogLevel::Error,
                &format!("Error launching Lambda runtime: {}", e),
            );
            Err(std::io::Error::new(std::io::ErrorKind::Other, e))
        }
    }
}

fn apply_filter(doc: &RuneDocument, filter: &str) -> RuneDocument {
    // Parse filter path - supports formats like "@Memory", "@Memory/Details", or "Memory"
    let filter_normalized = if filter.starts_with('@') {
        &filter[1..]
    } else {
        filter
    };

    let filter_parts: Vec<&str> = filter_normalized.split('/').collect();

    // Filter sections: keep only those that match the filter path
    let filtered_sections: Vec<_> = doc
        .sections
        .iter()
        .filter(|section| {
            // Check if the section path starts with the filter parts
            if section.path.len() >= filter_parts.len() {
                filter_parts
                    .iter()
                    .enumerate()
                    .all(|(i, &part)| section.path[i] == part)
            } else {
                false
            }
        })
        .cloned()
        .collect();

    RuneDocument::new(filtered_sections)
}

fn get_frontend_type(doc: &RuneDocument) -> Option<&str> {
    doc.get_section("Frontend")
        .and_then(|section| section.kv.get("type"))
        .and_then(|value| value.as_str())
}

fn render_static_html_for_path(
    doc: &RuneDocument,
    script_paths: &[&str],
    request_path: &str,
) -> anyhow::Result<String> {
    let frontend = doc
        .get_section("Frontend")
        .ok_or_else(|| anyhow::anyhow!("-o html requires an @Frontend section"))?;

    let frontend_type = frontend
        .kv
        .get("type")
        .and_then(|value| value.as_str())
        .ok_or_else(|| anyhow::anyhow!("@Frontend type is required for -o html"))?;

    if frontend_type != "static" {
        return Err(anyhow::anyhow!(
            "-o html expected @Frontend type = static but found '{}'",
            frontend_type
        ));
    }

    let mount_path = normalize_frontend_mount_path(
        frontend
            .kv
            .get("path")
            .and_then(|value| value.as_str())
            .unwrap_or("/"),
    );

    let relative_request = strip_mount_prefix(request_path, mount_path).ok_or_else(|| {
        anyhow::anyhow!(
            "Requested path '{}' is not mounted by @Frontend path '{}'",
            normalize_cli_path(request_path),
            mount_path
        )
    })?;

    let static_root = resolve_rune_base_dir(script_paths)?.join(
        frontend
            .kv
            .get("src")
            .and_then(|value| value.as_str())
            .unwrap_or("."),
    );

    let candidate =
        resolve_static_html_candidate(&static_root, &relative_request).ok_or_else(|| {
            anyhow::anyhow!(
                "No static HTML file found for path '{}' under '{}'",
                normalize_cli_path(request_path),
                static_root.display()
            )
        })?;

    let extension = candidate
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase());
    if !matches!(extension.as_deref(), Some("html") | Some("htm")) {
        return Err(anyhow::anyhow!(
            "Resolved path '{}' is not an HTML file",
            normalize_cli_path(request_path)
        ));
    }

    fs::read_to_string(&candidate).map_err(|err| {
        anyhow::anyhow!(
            "Failed to read static HTML file '{}': {}",
            candidate.display(),
            err
        )
    })
}

fn resolve_rune_base_dir(script_paths: &[&str]) -> anyhow::Result<std::path::PathBuf> {
    if script_paths.contains(&"-") {
        return Ok(env::current_dir()?);
    }

    let first_path = script_paths
        .first()
        .ok_or_else(|| anyhow::anyhow!("No script path provided"))?;
    let path = std::path::Path::new(first_path);
    Ok(if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
    })
}

fn normalize_frontend_mount_path(path: &str) -> &str {
    if path == "%ROOT%" {
        "/"
    } else {
        path
    }
}

fn normalize_cli_path(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        "/".to_string()
    } else if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{}", trimmed)
    }
}

fn canonicalize_cli_path(path: &str) -> String {
    let normalized = normalize_cli_path(path);
    if normalized.len() > 1 {
        normalized.trim_end_matches('/').to_string()
    } else {
        normalized
    }
}

fn strip_mount_prefix(request_path: &str, mount_path: &str) -> Option<String> {
    let request = normalize_cli_path(request_path);
    let mount = canonicalize_cli_path(mount_path);

    if mount == "/" {
        return Some(request);
    }

    let canonical_request = canonicalize_cli_path(&request);
    if canonical_request == mount {
        return Some("/".to_string());
    }

    request
        .strip_prefix(&(mount.clone() + "/"))
        .map(|suffix| format!("/{}", suffix))
}

fn resolve_static_html_candidate(
    static_root: &std::path::Path,
    relative_request: &str,
) -> Option<std::path::PathBuf> {
    let relative = relative_request.trim_start_matches('/');

    if relative.is_empty() {
        let index = static_root.join("index.html");
        return index.exists().then_some(index);
    }

    if relative_request.ends_with('/') {
        let nested_index = static_root.join(relative).join("index.html");
        return nested_index.exists().then_some(nested_index);
    }

    let direct = static_root.join(relative);
    if direct.is_dir() {
        let nested_index = direct.join("index.html");
        return nested_index.exists().then_some(nested_index);
    }

    if direct.exists() {
        return Some(direct);
    }

    let nested_index = static_root.join(relative).join("index.html");
    nested_index.exists().then_some(nested_index)
}

fn is_lambda_env() -> bool {
    // Check 1: Is there a function name?
    let has_name = env::var("AWS_LAMBDA_FUNCTION_NAME").is_ok();

    // Check 2: Is the Runtime API endpoint defined?
    // (Crucial for custom runtimes like Rust)
    let has_api = env::var("AWS_LAMBDA_RUNTIME_API").is_ok();

    has_name && has_api
}

fn parse_cli_params(raw: &str) -> anyhow::Result<serde_json::Map<String, serde_json::Value>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(serde_json::Map::new());
    }
    if trimmed.starts_with('{') {
        let parsed: serde_json::Value = serde_json::from_str(trimmed)
            .map_err(|e| anyhow::anyhow!("Invalid JSON for --params: {e}"))?;
        let obj = parsed
            .as_object()
            .ok_or_else(|| anyhow::anyhow!("--params JSON must be an object"))?;
        return Ok(obj.clone());
    }
    let mut map = serde_json::Map::new();
    for pair in trimmed.split(',') {
        let entry = pair.trim();
        if entry.is_empty() {
            continue;
        }
        let (key, val_str) = match entry.split_once('=') {
            Some((k, v)) => (k.trim(), Some(v.trim())),
            None => (entry, None),
        };
        if key.is_empty() {
            anyhow::bail!("Empty parameter key in --params: {entry}");
        }
        let val = match val_str {
            None => serde_json::Value::Bool(true),
            Some("true") => serde_json::Value::Bool(true),
            Some("false") => serde_json::Value::Bool(false),
            Some("null") => serde_json::Value::Null,
            Some(v) => {
                if let Ok(n) = v.parse::<i64>() {
                    serde_json::Value::Number(n.into())
                } else if let Ok(f) = v.parse::<f64>() {
                    serde_json::Number::from_f64(f)
                        .map(serde_json::Value::Number)
                        .unwrap_or_else(|| serde_json::Value::String(v.to_string()))
                } else {
                    serde_json::Value::String(v.to_string())
                }
            }
        };
        map.insert(key.to_string(), val);
    }
    Ok(map)
}

fn apply_cli_params(doc: &mut RuneDocument, params: &serde_json::Map<String, serde_json::Value>) {
    if params.is_empty() {
        return;
    }
    let json = serde_json::Value::Object(params.clone()).to_string();
    for section in &mut doc.sections {
        if section.path.first().is_some_and(|p| p == "Logic") {
            section
                .series
                .entry("state".to_string())
                .or_default()
                .push(Value::String(format!("params = {json}")));
        }
    }
}

#[cfg(test)]
mod cli_params_tests {
    use super::*;
    use crate::rune_ast::Section;
    use std::collections::HashMap;

    #[test]
    fn parses_kv_and_json_params() {
        let kv = parse_cli_params("dev=true,level=3,mode=glen,fast").unwrap();
        assert_eq!(kv.get("dev"), Some(&serde_json::json!(true)));
        assert_eq!(kv.get("level"), Some(&serde_json::json!(3)));
        assert_eq!(kv.get("mode"), Some(&serde_json::json!("glen")));
        assert_eq!(kv.get("fast"), Some(&serde_json::json!(true)));

        let js = parse_cli_params(r#"{"dev":true,"slot":2}"#).unwrap();
        assert_eq!(js.get("dev"), Some(&serde_json::json!(true)));
        assert_eq!(js.get("slot"), Some(&serde_json::json!(2)));
    }

    #[test]
    fn injects_params_into_logic_state() {
        let mut doc = RuneDocument::new(vec![Section {
            path: vec!["Logic".to_string(), "demo".to_string()],
            kv: HashMap::new(),
            series: HashMap::new(),
            records: Vec::new(),
            mapper_config: None,
            source_file: None,
        }]);
        let params = parse_cli_params("dev=true").unwrap();
        apply_cli_params(&mut doc, &params);
        let state = doc.sections[0].series.get("state").unwrap();
        assert!(matches!(state.last(), Some(Value::String(s)) if s == r#"params = {"dev":true}"#));
    }
}
