use crate::apps::rune_web::StaticMeshInviteOrigin;
use crate::rune_ast::{RuneDocument, Value};
use crate::util::{log, LogLevel};
use anyhow::{anyhow, ensure, Context, Result};
use axum::{Extension, Router};
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use tokio::net::TcpListener;

pub(crate) fn frontend_path<'a>(doc: &'a RuneDocument, bind_host: &str) -> Result<&'a str> {
    ensure!(
        bind_host == "0.0.0.0",
        "--lan-invites requires --bind 0.0.0.0"
    );
    let frontend = doc
        .get_section("Frontend")
        .filter(|section| {
            matches!(
                section.kv.get("type").and_then(Value::as_str),
                Some("rune-web" | "rune-mobile-web")
            )
        })
        .ok_or_else(|| anyhow!("--lan-invites requires a Rune-Web frontend"))?;
    Ok(match frontend.kv.get("path").and_then(Value::as_str) {
        None | Some("%ROOT%") => "/",
        Some(path) => path,
    })
}

pub(crate) fn configure(
    listener: &TcpListener,
    router: Router,
    config: Option<(&str, &str)>,
) -> Result<Router> {
    let Some((selection, path)) = config else {
        return Ok(router);
    };
    let ip = if selection == "auto" {
        detect().ok_or_else(|| {
            anyhow!("No LAN IPv4 address detected. Use --lan-invites=<IPV4> to choose one.")
        })?
    } else {
        selection
            .parse::<Ipv4Addr>()
            .context("--lan-invites expects an IPv4 address")?
    };
    ensure!(
        !(ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() || ip.is_broadcast()),
        "--lan-invites expects a reachable LAN IPv4 address"
    );
    let origin = format!("http://{ip}:{}", listener.local_addr()?.port());
    let path = path.trim_start_matches('/');
    log(
        LogLevel::Info,
        &format!("Vectrune LAN URL: {origin}/{path}"),
    );
    Ok(router.layer(Extension(StaticMeshInviteOrigin(origin))))
}

fn routed_ipv4() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // Ask the OS for its preferred source address. No packet is sent.
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()? {
        SocketAddr::V4(address) => Some(*address.ip()),
        SocketAddr::V6(_) => None,
    }
}

#[cfg(unix)]
fn detect() -> Option<Ipv4Addr> {
    use nix::ifaddrs::getifaddrs;
    use nix::net::if_::InterfaceFlags;

    let flags =
        InterfaceFlags::IFF_UP | InterfaceFlags::IFF_RUNNING | InterfaceFlags::IFF_BROADCAST;
    let mut addresses: Vec<_> = getifaddrs()
        .ok()?
        .filter(|interface| interface.flags.contains(flags))
        .filter_map(|interface| {
            let address = interface.address?;
            Some(address.as_sockaddr_in()?.ip())
        })
        .filter(|ip| ip.is_private() || ip.is_link_local())
        .collect();
    addresses.sort_unstable_by_key(|ip| (ip.is_link_local(), *ip));
    routed_ipv4()
        .filter(|ip| addresses.contains(ip))
        .or_else(|| addresses.first().copied())
}

#[cfg(not(unix))]
fn detect() -> Option<Ipv4Addr> {
    routed_ipv4().filter(|ip| ip.is_private() || ip.is_link_local())
}
