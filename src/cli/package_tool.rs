//! Discover installed commands and run native package tools on loopback.

use crate::{
    background_jobs::{self, runtime::Runtime, Prepared},
    core::{extract_data_sources, extract_schemas, AppState},
    packages::{self, PackageTool},
    rune_ast::Value,
    rune_parser::load_rune_package_tool,
};
use anyhow::{anyhow, Result};
use axum::{
    extract::Request,
    http::{header, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use clap::{Arg, ArgAction, Command};
use std::{env, net::Ipv4Addr, sync::Arc};
use tokio::net::TcpListener;

pub async fn try_run(core: &Command) -> Result<bool> {
    let mut args = env::args_os().skip(1);
    let Some(alias) = args.next().and_then(|arg| arg.into_string().ok()) else {
        return Ok(false);
    };
    if alias.starts_with('-')
        || alias == "help"
        || core
            .get_subcommands()
            .any(|cmd| cmd.get_name() == alias || cmd.get_all_aliases().any(|name| name == alias))
    {
        return Ok(false);
    }
    let import = match packages::find_tool(&env::current_dir()?, &alias)? {
        None => return Ok(false),
        Some(PackageTool::Native(import)) => import,
        Some(PackageTool::Command(command)) => {
            super::package_command::invoke(command, args).await?;
            return Ok(true);
        }
    };
    let tool = import
        .syntax
        .tool
        .as_ref()
        .expect("selected a package tool");
    let mut command = Command::new(alias.clone())
        .bin_name(format!("vectrune {alias}"))
        .about(tool.description.clone())
        .arg(
            Arg::new("no-browser")
                .long("no-browser")
                .action(ArgAction::SetTrue)
                .help("Print the local URL without opening a browser"),
        );
    for name in tool.options.keys() {
        command = command.arg(Arg::new(name.clone()).long(name.clone()).required(true));
    }
    let matches = command.get_matches_from(std::iter::once(alias.into()).chain(args));
    crate::util::set_log_level(crate::util::LogLevel::Info, true);

    let mut doc = load_rune_package_tool(&import, &import.package.join(&tool.entrypoint))?;
    let path: Vec<_> = tool.section.split('/').collect();
    let section = doc
        .sections
        .iter_mut()
        .find(|section| section.path == path)
        .ok_or_else(|| anyhow!("Tool entry point must declare @{}", tool.section))?;
    for (option, setting) in &tool.options {
        let option = matches.get_one::<String>(option).expect("required option");
        section
            .kv
            .insert(setting.clone(), Value::String(option.clone()));
    }
    if !doc.native_imports.contains(&import) {
        doc.native_imports.push(import.clone());
    }

    let state = AppState {
        schemas: Arc::new(extract_schemas(&doc)),
        data_sources: Arc::new(extract_data_sources(&doc)),
        doc: Arc::new(doc),
        path: import.project,
    };
    let (runtime, jobs) = Runtime::compile(&state)?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let prepared = Prepared {
        label: "Package tool".into(),
        listener,
        state,
        jobs,
        runtime,
    };
    background_jobs::run_with_router(vec![prepared], None, |listener, router| {
        let authority = Arc::new(listener.local_addr()?.to_string());
        let url = format!("http://{authority}");
        let origin = Arc::new(url.clone());
        let router = router.layer(middleware::from_fn(move |request, next| {
            only_local_host(Arc::clone(&authority), Arc::clone(&origin), request, next)
        }));
        println!("Open {url}");
        if !matches.get_flag("no-browser") {
            open_browser(&url);
        }
        Ok(router)
    })
    .await?;
    Ok(true)
}

async fn only_local_host(
    authority: Arc<String>,
    origin: Arc<String>,
    request: Request,
    next: Next,
) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|host| host.to_str().ok());
    let cross_site = request
        .headers()
        .get("sec-fetch-site")
        .is_some_and(|site| site == "cross-site");
    let foreign_origin = request
        .headers()
        .get(header::ORIGIN)
        .is_some_and(|value| value.to_str().ok() != Some(origin.as_str()));
    if host != Some(authority.as_str()) || cross_site || foreign_origin {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response
}

fn open_browser(url: &str) {
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let result = std::process::Command::new("xdg-open").arg(url).spawn();
    match result {
        Ok(mut process) => {
            std::thread::spawn(move || process.wait());
        }
        Err(error) => eprintln!("Could not open the browser automatically: {error}"),
    }
}
