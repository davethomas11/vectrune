mod ai;
pub mod ascii;
pub mod audio;
pub mod build;
pub mod calculate;
pub mod deps;
pub mod developer;
pub mod diagnostics;
pub mod formatting;
pub mod guppie;
#[allow(dead_code)]
pub mod hooks_commands;
pub mod knowledge;
pub mod lambda;
pub mod logic_testing;
pub mod mcp;
pub mod media;
pub mod merge;
pub mod mobile_web;
pub mod native;
pub mod package_command;
pub mod package_tool;
pub mod record;
pub mod repl;
pub mod retro;
pub mod serve;
pub mod spinner;
pub mod storage;
pub mod test_watch;
pub mod testing;
pub mod tiny_rune;
pub mod transform;
pub mod tvos;
mod tvos_config;
mod tvos_icon;
mod tvos_tools;
pub mod vect;
pub mod vectormetal;
pub mod vectrune;
pub mod watch;
pub mod web;

pub use ai::handle_ai;
pub use calculate::handle_calculate;
#[allow(unused_imports)]
pub use hooks_commands::cmd_hooks;
pub use knowledge::handle_knowledge;
pub use lambda::handle_lambda;
pub use merge::handle_merge;
pub use repl::handle_repl;
pub use transform::handle_transform;
pub use vect::handle_vect_file;
pub use vectrune::handle_vectrune_file;
pub use watch::start_file_watcher;

pub fn handle_sam_generate(bundle_path: &str, output_path: &str) -> anyhow::Result<()> {
    // Generate a basic SAM YAML file for the Lambda ZIP bundle
    use std::fs;
    let sam_yaml = format!(
        r#"AWSTemplateFormatVersion: '2010-09-09'
Transform: AWS::Serverless-2016-10-31
Resources:
  RuneFunction:
    Type: AWS::Serverless::Function
    Properties:
      Handler: bootstrap
      Runtime: provided.al2
      CodeUri: {}
      Events:
        Api:
          Type: Api
          Properties:
            Path: "/{{proxy}}+
            Method: ANY
"#,
        bundle_path
    );
    fs::write(output_path, sam_yaml)?;
    println!("SAM YAML generated at {}", output_path);
    Ok(())
}

pub fn handle_sam_local(bundle_path: &str, sam_path: &str) -> anyhow::Result<()> {
    // Run local SAM testing using AWS SAM CLI
    use std::process::Command;
    println!(
        "Running local SAM testing for bundle {} using {}",
        bundle_path, sam_path
    );
    let status = Command::new("sam")
        .arg("local")
        .arg("start-api")
        .arg("--template")
        .arg(sam_path)
        .status()?;
    if !status.success() {
        eprintln!("SAM local testing failed.");
        std::process::exit(1);
    }
    Ok(())
}
