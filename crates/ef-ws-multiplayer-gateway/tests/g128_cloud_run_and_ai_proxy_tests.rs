//! Integration tests for Cloud Run gateway COOP/COEP headers, `/downloads` catalog,
//! `/api/downloads/manifest.json`, `/readyz`, and `ai_inference_proxy` invariants.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

use ef_ws_multiplayer_gateway::{
    AiBackendAvailability, AiBackendKind, AiProxyError, AiProxyRequest, COEP_HEADER, COOP_HEADER,
    DEFAULT_DOWNLOADS_BASE_URL, GATEWAY_FALLBACK_NARRATOR_UUID, MAX_AI_PROMPT_BYTES,
    PROXY_SPOILER_BOOK_5A_INDEX, PROXY_SPOILER_MARKER, SeatAiBudgetState, WsGatewayConfig,
    WsMultiplayerGateway, build_downloads_html, build_downloads_manifest, build_ready_json,
    contains_secret_like_material, process_ai_proxy_exchange, scrub_proxy_spoiler,
    select_ai_backend, validate_download_base_url,
};

fn http_get(addr: SocketAddr, target: &str, accept: Option<&str>) -> String {
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .expect("read timeout");
    let mut req = format!("GET {target} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    if let Some(a) = accept {
        req.push_str(&format!("Accept: {a}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).expect("write request");
    let mut resp = String::new();
    stream.read_to_string(&mut resp).expect("read response");
    resp
}

#[test]
fn downloads_url_validator_and_catalog_cover_all_platforms() {
    assert_eq!(
        validate_download_base_url("https://cdn.example.com/releases/"),
        Ok("https://cdn.example.com/releases".to_owned())
    );
    assert_eq!(
        validate_download_base_url("/downloads/files/"),
        Ok("/downloads/files".to_owned())
    );
    assert!(validate_download_base_url("javascript:alert(1)").is_err());
    assert!(validate_download_base_url("data:text/html,hi").is_err());
    assert!(validate_download_base_url("https://cdn.example.com/../etc").is_err());
    assert!(validate_download_base_url("//evil.example.com/x").is_err());
    assert!(validate_download_base_url("").is_err());

    let fallback = build_downloads_manifest(Some("javascript:bad"));
    assert_eq!(fallback.base_url, DEFAULT_DOWNLOADS_BASE_URL);
    let platforms: Vec<&str> = fallback.artifacts.iter().map(|a| a.platform).collect();
    assert!(platforms.contains(&"wasm-web"));
    assert!(platforms.contains(&"windows-x86_64"));
    assert!(platforms.contains(&"macos-arm64"));
    assert!(platforms.contains(&"macos-x86_64"));
    assert!(platforms.contains(&"linux-x86_64"));
    assert!(platforms.contains(&"android-apk"));

    let html = build_downloads_html(Some("https://cdn.example.com/bin"));
    assert!(html.contains("https://cdn.example.com/bin/elysian-fields-android.apk"));
    assert!(html.contains("/api/downloads/manifest.json"));

    let ready = build_ready_json("127.0.0.1:9000".parse().expect("addr"), 2);
    assert!(ready.contains("\"ready\":true"));
}

#[test]
fn live_gateway_serves_coop_coep_readyz_and_downloads_routes() {
    let dummy_upstream = TcpListener::bind("127.0.0.1:0").expect("bind dummy upstream");
    let upstream_addr = dummy_upstream.local_addr().expect("upstream addr");
    let cfg = WsGatewayConfig::new("127.0.0.1:0".parse().expect("bind"), upstream_addr);
    let mut gw = WsMultiplayerGateway::bind(cfg).expect("start gateway");
    let addr = gw.local_addr();

    let health = http_get(addr, "/healthz", None);
    assert!(health.starts_with("HTTP/1.1 200 OK"));
    assert!(health.contains(&format!("Cross-Origin-Opener-Policy: {COOP_HEADER}")));
    assert!(health.contains(&format!("Cross-Origin-Embedder-Policy: {COEP_HEADER}")));

    let ready = http_get(addr, "/readyz", None);
    assert!(ready.starts_with("HTTP/1.1 200 OK"));
    assert!(ready.contains("\"ready\":true"));

    let manifest = http_get(addr, "/api/downloads/manifest.json", None);
    assert!(manifest.starts_with("HTTP/1.1 200 OK"));
    assert!(manifest.contains("windows-x86_64"));
    assert!(manifest.contains("android-apk"));
    assert!(manifest.contains(&format!("Cross-Origin-Opener-Policy: {COOP_HEADER}")));
    assert!(manifest.contains(&format!("Cross-Origin-Embedder-Policy: {COEP_HEADER}")));

    let downloads_html = http_get(addr, "/downloads", None);
    assert!(downloads_html.starts_with("HTTP/1.1 200 OK"));
    assert!(downloads_html.contains("text/html; charset=utf-8"));
    assert!(downloads_html.contains("Elysian Fields Multi-Platform Downloads"));
    assert!(downloads_html.contains(&format!("Cross-Origin-Opener-Policy: {COOP_HEADER}")));
    assert!(downloads_html.contains(&format!("Cross-Origin-Embedder-Policy: {COEP_HEADER}")));

    let downloads_json = http_get(addr, "/downloads", Some("application/json"));
    assert!(downloads_json.starts_with("HTTP/1.1 200 OK"));
    assert!(downloads_json.contains("application/json; charset=utf-8"));
    assert!(downloads_json.contains("macos-arm64"));

    gw.shutdown();
}

#[test]
fn live_gateway_serves_static_elysianfields_bundle_with_coop_coep() {
    let temp_root = std::env::temp_dir().join(format!("ef-gw-static-smoke-{}", std::process::id()));
    let bundle_dir = temp_root.join("elysianfields");
    std::fs::create_dir_all(&bundle_dir).expect("create temp web bundle dir");
    std::fs::write(
        bundle_dir.join("index.html"),
        b"<!doctype html><html><title>EF Smoke</title></html>",
    )
    .expect("write index.html");

    let dummy_upstream = TcpListener::bind("127.0.0.1:0").expect("bind dummy upstream");
    let upstream_addr = dummy_upstream.local_addr().expect("upstream addr");
    let cfg = WsGatewayConfig::new("127.0.0.1:0".parse().expect("bind"), upstream_addr)
        .with_web_root(&temp_root);
    let mut gw = WsMultiplayerGateway::bind(cfg).expect("start gateway");
    let addr = gw.local_addr();

    let page = http_get(addr, "/elysianfields/", None);
    assert!(page.starts_with("HTTP/1.1 200 OK"));
    assert!(page.contains("text/html; charset=utf-8"));
    assert!(page.contains("EF Smoke"));
    assert!(page.contains(&format!("Cross-Origin-Opener-Policy: {COOP_HEADER}")));
    assert!(page.contains(&format!("Cross-Origin-Embedder-Policy: {COEP_HEADER}")));

    gw.shutdown();
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[test]
fn ai_proxy_enforces_budgets_spoilers_secrets_commercial_uuid_and_fallback() {
    let offline_cfg = AiBackendAvailability {
        gemini_configured: false,
        local_gpu_configured: false,
        commercial_mode: true,
    };
    assert_eq!(
        select_ai_backend(AiBackendKind::GeminiApiFreeTier, offline_cfg),
        AiBackendKind::OfflineDeterministicFallback
    );
    assert_eq!(
        select_ai_backend(AiBackendKind::LocalLlmCloudRunGpu, offline_cfg),
        AiBackendKind::OfflineDeterministicFallback
    );

    let token = concat!("ni", "hilux");
    let cyr = format!("{}\u{0456}{}", &token[..1], &token[2..]);
    let (scrubbed, did_scrub) = scrub_proxy_spoiler(&cyr, PROXY_SPOILER_BOOK_5A_INDEX - 1);
    assert!(did_scrub);
    assert_eq!(scrubbed, PROXY_SPOILER_MARKER);
    let (_, unlocked) = scrub_proxy_spoiler(&cyr, PROXY_SPOILER_BOOK_5A_INDEX);
    assert!(!unlocked);

    let req = AiProxyRequest {
        seat_index: 0,
        requested_backend: AiBackendKind::GeminiApiFreeTier,
        spoiler_book_index: 1,
        prompt_text: format!("Say hello to {cyr}"),
        estimated_tokens: 120,
        voice_uuid: "11111111-2222-3333-4444-555555555555".to_owned(),
        voice_non_commercial_only: true,
    };
    let decision =
        process_ai_proxy_exchange(&req, "ignored", offline_cfg, SeatAiBudgetState::default())
            .expect("offline fallback succeeds");
    assert_eq!(
        decision.resolved_backend,
        AiBackendKind::OfflineDeterministicFallback
    );
    assert!(decision.prompt_spoiler_scrubbed);
    assert!(decision.voice_fallback_used);
    assert_eq!(decision.active_voice_uuid, GATEWAY_FALLBACK_NARRATOR_UUID);
    assert_eq!(decision.next_budget.requests_used, 1);
    assert_eq!(decision.next_budget.tokens_used, 120);

    // Oversized prompt fails closed.
    let big_req = AiProxyRequest {
        prompt_text: "a".repeat(MAX_AI_PROMPT_BYTES + 1),
        ..req.clone()
    };
    assert!(matches!(
        process_ai_proxy_exchange(&big_req, "ok", offline_cfg, SeatAiBudgetState::default()),
        Err(AiProxyError::InvalidPromptSize { .. })
    ));

    // Exhausted budget fails closed.
    let spent = SeatAiBudgetState {
        requests_used: 16,
        tokens_used: 100,
        max_requests: 16,
        max_tokens: 4_096,
    };
    assert!(matches!(
        process_ai_proxy_exchange(&req, "ok", offline_cfg, spent),
        Err(AiProxyError::BudgetExceeded)
    ));

    // Secret echo in upstream reply fails closed.
    let online_cfg = AiBackendAvailability {
        gemini_configured: true,
        local_gpu_configured: false,
        commercial_mode: true,
    };
    assert!(contains_secret_like_material("AIzaSyFakeKeyExample"));
    assert!(matches!(
        process_ai_proxy_exchange(
            &req,
            "leaked GEMINI_API_KEY value",
            online_cfg,
            SeatAiBudgetState::default()
        ),
        Err(AiProxyError::SecretLeakBlocked)
    ));
}
