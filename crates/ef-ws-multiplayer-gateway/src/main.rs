#![forbid(unsafe_code)]
//! Cloud Run and standalone binary entrypoint for the Elysian Fields WebSocket
//! multiplayer gateway and hardened static WASM web server.

use std::env;
use std::error::Error;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use ef_commander_dedicated_server::DedicatedCommanderServer;
use ef_ws_multiplayer_gateway::{
    DEFAULT_DOWNLOADS_BASE_URL, WsGatewayConfig, WsMultiplayerGateway, WsOriginPolicy,
    validate_download_base_url,
};

const DEFAULT_BIND_HOST: &str = "0.0.0.0";
const DEFAULT_PORT: u16 = 8080;
const DEFAULT_CONTAINER_WEB_ROOT: &str = "/app/web";
const DEFAULT_AI_BACKEND: &str = "offline";
const WAIT_POLL_INTERVAL: Duration = Duration::from_secs(1);

fn resolve_port() -> Result<u16, Box<dyn Error>> {
    match env::var("PORT") {
        Ok(raw) if !raw.trim().is_empty() => {
            let port: u16 = raw.trim().parse()?;
            if port == 0 {
                return Err("PORT must be in 1..=65535".into());
            }
            Ok(port)
        }
        _ => Ok(DEFAULT_PORT),
    }
}

fn resolve_bind_addr(port: u16) -> Result<SocketAddr, Box<dyn Error>> {
    let host = env::var("EF_BIND_HOST")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_BIND_HOST.to_owned());
    let addr: SocketAddr = format!("{host}:{port}").parse()?;
    Ok(addr)
}

fn resolve_web_root() -> Option<PathBuf> {
    if let Ok(raw) = env::var("EF_WEB_ROOT") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    let container_default = PathBuf::from(DEFAULT_CONTAINER_WEB_ROOT);
    if container_default.is_dir() {
        Some(container_default)
    } else {
        None
    }
}

fn resolve_upstream() -> Result<(SocketAddr, Option<DedicatedCommanderServer>), Box<dyn Error>> {
    if let Ok(raw) = env::var("EF_UPSTREAM_TCP_ADDR") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let addr: SocketAddr = trimmed.parse()?;
            return Ok((addr, None));
        }
    }
    let loopback: SocketAddr = "127.0.0.1:0".parse()?;
    let server = DedicatedCommanderServer::bind(loopback)?;
    let addr = server.local_addr();
    Ok((addr, Some(server)))
}

fn main() -> Result<(), Box<dyn Error>> {
    let port = resolve_port()?;
    let bind_addr = resolve_bind_addr(port)?;
    let web_root = resolve_web_root();
    let (upstream_addr, _embedded_server) = resolve_upstream()?;

    let downloads_base = match env::var("EF_DOWNLOADS_BASE_URL") {
        Ok(raw) if !raw.trim().is_empty() => match validate_download_base_url(&raw) {
            Ok(valid) => valid,
            Err(reason) => {
                eprintln!(
                    "warn: invalid EF_DOWNLOADS_BASE_URL ({reason}); falling back to {DEFAULT_DOWNLOADS_BASE_URL}"
                );
                DEFAULT_DOWNLOADS_BASE_URL.to_owned()
            }
        },
        _ => DEFAULT_DOWNLOADS_BASE_URL.to_owned(),
    };

    let ai_backend = env::var("EF_AI_BACKEND")
        .ok()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_AI_BACKEND.to_owned());

    let mut cfg = WsGatewayConfig::new(bind_addr, upstream_addr);
    if let Some(root) = web_root.as_ref() {
        cfg = cfg.with_web_root(root.clone());
    }
    let mut origin_policy = match env::var("EF_ALLOWED_ORIGINS") {
        Ok(raw) if !raw.trim().is_empty() => WsOriginPolicy::from_csv(&raw),
        _ => WsOriginPolicy::default(),
    };
    if let Ok(raw) = env::var("EF_ALLOW_MISSING_ORIGIN") {
        match raw.trim().to_ascii_lowercase().as_str() {
            "0" | "false" | "no" => origin_policy.allow_missing_origin = false,
            "1" | "true" | "yes" => origin_policy.allow_missing_origin = true,
            "" => {}
            other => {
                return Err(format!(
                    "EF_ALLOW_MISSING_ORIGIN must be true/false/1/0, got {other:?}"
                )
                .into());
            }
        }
    }
    cfg = cfg.with_origin_policy(origin_policy);

    let gateway = WsMultiplayerGateway::bind(cfg)?;
    let web_label = if web_root.is_some() {
        "enabled"
    } else {
        "disabled"
    };
    let upstream_mode = if _embedded_server.is_some() {
        "embedded-loopback"
    } else {
        "external"
    };
    println!(
        "ef-ws-multiplayer-gateway listening on {} (upstream={} [{}], web_root={}, ai_backend={}, downloads_base={})",
        gateway.local_addr(),
        upstream_addr,
        upstream_mode,
        web_label,
        ai_backend,
        downloads_base
    );

    while gateway.is_running() {
        thread::sleep(WAIT_POLL_INTERVAL);
    }

    Ok(())
}
