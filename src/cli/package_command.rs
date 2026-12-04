use super::deps::{global_arg, project, project_arg};
use crate::packages::{self, command as approvals, CommandArgument};
#[cfg(unix)]
use anyhow::Context;
use anyhow::{ensure, Result};
use clap::{Arg, ArgMatches, Command};
use std::{
    collections::BTreeSet,
    ffi::OsString,
    io::{self, IsTerminal, Write},
    path::PathBuf,
};

pub fn command() -> Command {
    let alias = || Arg::new("alias").value_name("ALIAS").required(true);
    let executable = || {
        Arg::new("executable")
            .value_parser(clap::value_parser!(PathBuf))
            .value_name("EXECUTABLE")
            .required(true)
    };
    Command::new("command")
        .about("Inspect and approve executables for add-on commands")
        .subcommand_required(true)
        .subcommand(
            Command::new("inspect")
                .about("Print an executable's path and SHA-256")
                .arg(executable()),
        )
        .subcommand(
            Command::new("approve")
                .about("Approve an executable and the installed command declaration")
                .arg(alias())
                .arg(executable())
                .arg(super::native::digest_arg())
                .arg(project_arg())
                .arg(global_arg()),
        )
        .subcommand(
            Command::new("status")
                .about("Verify a command approval")
                .arg(alias())
                .arg(project_arg())
                .arg(global_arg()),
        )
        .subcommand(
            Command::new("revoke")
                .about("Revoke a command approval")
                .arg(alias())
                .arg(project_arg())
                .arg(global_arg()),
        )
}

pub fn run(args: &ArgMatches) -> Result<()> {
    let (name, args) = args.subcommand().expect("command subcommand");
    if name == "inspect" {
        let (path, digest) = approvals::inspect(args.get_one::<PathBuf>("executable").unwrap())?;
        println!("{}\nsha256: {digest}", path.display());
        return Ok(());
    }
    let root = project(args, false)?;
    let alias = args.get_one::<String>("alias").unwrap();
    if name == "revoke" {
        approvals::revoke(&root, alias)?;
        println!("Revoked command approval for `{alias}`.");
        return Ok(());
    }
    let command = packages::project_command(&root, alias)?;
    ensure!(
        command.project == root.canonicalize()?,
        "The selected project does not declare dependency `{alias}`"
    );
    let approval = if name == "approve" {
        let executable = args.get_one::<PathBuf>("executable").unwrap();
        if let Some(digest) = args.get_one::<String>("sha256") {
            command.approve(executable, digest)?
        } else {
            let input = io::stdin();
            let mut output = io::stderr();
            ensure!(
                input.is_terminal() && output.is_terminal(),
                "Pass --sha256 to approve a command non-interactively"
            );
            let (path, digest) = approvals::inspect(executable)?;
            writeln!(
                output,
                "Command: {alias} ({})\nProject: {}\nExecutable: {}\nSHA-256: {digest}",
                command.spec.program,
                command.project.display(),
                path.display()
            )?;
            writeln!(output, "Arguments: {:?}", command.spec.args)?;
            writeln!(
                output,
                "Timeout: {} ms\nCombined output: {} bytes",
                command.spec.timeout_ms, command.spec.max_output_bytes
            )?;
            write!(
                output,
                "The executable will run with your permissions. Approve? [y/N] "
            )?;
            output.flush()?;
            let mut answer = String::new();
            input.read_line(&mut answer)?;
            if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                println!("Approval declined.");
                return Ok(());
            }
            command.approve(&path, &digest)?
        }
    } else {
        command.approval()?
    };
    println!(
        "Approved {} ({}) for `{alias}`.",
        approval.executable.display(),
        approval.sha256
    );
    Ok(())
}

pub(super) async fn invoke(
    command: approvals::InstalledCommand,
    args: impl IntoIterator<Item = OsString>,
) -> Result<()> {
    let options: BTreeSet<_> = command
        .spec
        .args
        .iter()
        .filter_map(|argument| match argument {
            CommandArgument::Option(option) => Some(&option.option),
            CommandArgument::Literal(_) => None,
        })
        .collect();
    let mut cli = Command::new(command.alias.clone())
        .bin_name(format!("vectrune {}", command.alias))
        .about(command.spec.description.clone());
    for option in options {
        cli = cli.arg(Arg::new(option.clone()).long(option.clone()).required(true));
    }
    let matches = cli.get_matches_from(std::iter::once(command.alias.clone().into()).chain(args));
    let argv = command
        .spec
        .args
        .iter()
        .map(|argument| match argument {
            CommandArgument::Literal(value) => Ok(value.as_str()),
            CommandArgument::Option(option) => {
                let value = matches
                    .get_one::<String>(&option.option)
                    .expect("required option");
                ensure!(
                    !value.starts_with('-') && value.len() <= 16_384,
                    "Option --{} needs a value under 16 KiB that does not start with a dash",
                    option.option
                );
                Ok(value.as_str())
            }
        })
        .collect::<Result<Vec<_>>>()?;
    let approved = command.approval()?;
    let (status, stdout, stderr) = execute(&approved.executable, &argv, &command.spec).await?;
    io::stdout().write_all(&stdout)?;
    io::stderr().write_all(&stderr)?;
    io::stdout().flush()?;
    io::stderr().flush()?;
    if !status.success() {
        std::process::exit(status.code().unwrap_or(1));
    }
    Ok(())
}

#[cfg(unix)]
async fn execute(
    executable: &std::path::Path,
    argv: &[&str],
    spec: &crate::packages::command::CommandSpec,
) -> Result<(std::process::ExitStatus, Vec<u8>, Vec<u8>)> {
    use std::{process::Stdio, time::Duration};
    let mut child = tokio::process::Command::new(executable)
        .args(argv)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .process_group(0)
        .spawn()
        .context("Cannot launch the approved executable")?;
    let pid = child.id().expect("new process has a PID");
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let run = async {
        // Drain both pipes before reaping the leader, which keeps the process group
        // ID reserved while a timeout or output error can still trigger cleanup.
        let (stdout, stderr) = collect(stdout, stderr, spec.max_output_bytes).await?;
        Ok((child.wait().await?, stdout, stderr))
    };
    let result = tokio::select! {
        result = tokio::time::timeout(Duration::from_millis(spec.timeout_ms), run) => {
            result.unwrap_or_else(|_| Err(anyhow::anyhow!("Package command timed out after {} ms", spec.timeout_ms)))
        }
        signal = tokio::signal::ctrl_c() => {
            signal.context("Cannot wait for interrupt").and_then(|_| Err(anyhow::anyhow!("Package command interrupted")))
        }
    };
    if result.is_err() {
        unsafe extern "C" {
            fn kill(pid: i32, signal: i32) -> i32;
        }
        const SIGKILL: i32 = 9;
        // A negative PID addresses the process group created by process_group(0).
        unsafe { kill(-(pid as i32), SIGKILL) };
        let _ = child.start_kill();
        let _ = child.wait().await;
    }
    result
}

#[cfg(unix)]
async fn collect(
    mut stdout: tokio::process::ChildStdout,
    mut stderr: tokio::process::ChildStderr,
    limit: usize,
) -> Result<(Vec<u8>, Vec<u8>)> {
    use tokio::io::AsyncReadExt;
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let (mut read_out, mut read_err) = (true, true);
    let (mut out, mut err) = ([0; 8192], [0; 8192]);
    while read_out || read_err {
        let (bytes, target, open) = tokio::select! {
            count = stdout.read(&mut out), if read_out => (&out[..count?], &mut output, &mut read_out),
            count = stderr.read(&mut err), if read_err => (&err[..count?], &mut errors, &mut read_err),
        };
        *open = !bytes.is_empty();
        target.extend_from_slice(bytes);
        ensure!(
            output.len() + errors.len() <= limit,
            "Package command exceeded its {limit}-byte combined output limit"
        );
    }
    Ok((output, errors))
}

#[cfg(not(unix))]
async fn execute(
    _executable: &std::path::Path,
    _argv: &[&str],
    _spec: &crate::packages::command::CommandSpec,
) -> Result<(std::process::ExitStatus, Vec<u8>, Vec<u8>)> {
    anyhow::bail!("Package commands currently run on macOS and Linux")
}
