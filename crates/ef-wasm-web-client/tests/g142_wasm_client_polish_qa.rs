//! G142.31 regression suite for `ef-wasm-web-client` browser runtime polish.
//!
//! Covers COOP/COEP isolation checks, `/elysianfields` subpath URL
//! normalization, mobile/desktop DPR clamping, WebGPU-to-WebGL2 fallback
//! selection, hardened WebSocket URL routing, and static web asset hygiene.

#![forbid(unsafe_code)]

use ef_wasm_web_client::{
    DEFAULT_DEVICE_PIXEL_RATIO, GraphicsBackendChoice, MAX_DESKTOP_DEVICE_PIXEL_RATIO,
    MAX_MOBILE_DEVICE_PIXEL_RATIO, MultiplayerStatus, WasmArenaController, WasmCommand,
    clamp_device_pixel_ratio, evaluate_isolation_status, normalize_subpath_base,
    normalize_ws_gateway_url, select_graphics_backend,
};

const BEVY_APP_HTML: &str = include_str!("../web/bevy_app.html");
const APP_JS: &str = include_str!("../web/app.js");
const INDEX_HTML: &str = include_str!("../web/index.html");

#[test]
fn coop_coep_isolation_and_backend_fallback_diagnostics() {
    let ready = evaluate_isolation_status(true, true);
    assert!(ready.threads_ready);
    assert!(ready.cross_origin_isolated);
    assert!(ready.has_shared_array_buffer);
    assert!(ready.badge_label.is_ascii());
    assert!(ready.diagnostic.is_ascii());

    let no_sab = evaluate_isolation_status(true, false);
    assert!(!no_sab.threads_ready);
    assert!(no_sab.diagnostic.contains("SharedArrayBuffer"));

    let missing = evaluate_isolation_status(false, false);
    assert!(!missing.threads_ready);
    assert!(missing.diagnostic.contains("Cross-Origin-Opener-Policy"));
    assert!(missing.diagnostic.contains("Cross-Origin-Embedder-Policy"));

    assert_eq!(
        select_graphics_backend(true, true, true),
        GraphicsBackendChoice::WebGpu
    );
    assert_eq!(
        select_graphics_backend(true, false, true),
        GraphicsBackendChoice::WebGl2FallbackFromWebGpu
    );
    assert_eq!(
        select_graphics_backend(false, false, true),
        GraphicsBackendChoice::WebGl2Only
    );
    assert_eq!(
        select_graphics_backend(true, false, false),
        GraphicsBackendChoice::Unavailable
    );
    assert!(GraphicsBackendChoice::WebGl2FallbackFromWebGpu.is_usable());
    assert!(!GraphicsBackendChoice::Unavailable.is_usable());
    assert!(
        GraphicsBackendChoice::WebGl2FallbackFromWebGpu
            .diagnostic_message()
            .contains("falling back")
    );
}

#[test]
fn dpr_clamping_and_elysianfields_subpath_normalization() {
    // Non-finite and non-positive values fail safe to 1.0.
    for bad in [0.0_f32, -2.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            clamp_device_pixel_ratio(bad, false),
            DEFAULT_DEVICE_PIXEL_RATIO
        );
        assert_eq!(
            clamp_device_pixel_ratio(bad, true),
            DEFAULT_DEVICE_PIXEL_RATIO
        );
    }

    assert_eq!(clamp_device_pixel_ratio(0.75, true), 1.0);
    assert_eq!(clamp_device_pixel_ratio(1.5, true), 1.5);
    assert_eq!(
        clamp_device_pixel_ratio(4.0, true),
        MAX_MOBILE_DEVICE_PIXEL_RATIO
    );
    assert_eq!(clamp_device_pixel_ratio(2.25, false), 2.25);
    assert_eq!(
        clamp_device_pixel_ratio(4.0, false),
        MAX_DESKTOP_DEVICE_PIXEL_RATIO
    );

    // Subpath normalization handles trailing/duplicate slashes and file suffixes.
    assert_eq!(normalize_subpath_base("").as_deref(), Some("/"));
    assert_eq!(normalize_subpath_base("/").as_deref(), Some("/"));
    assert_eq!(
        normalize_subpath_base("/elysianfields").as_deref(),
        Some("/elysianfields/")
    );
    assert_eq!(
        normalize_subpath_base("//elysianfields//").as_deref(),
        Some("/elysianfields/")
    );
    assert_eq!(
        normalize_subpath_base("/elysianfields/bevy_app.html").as_deref(),
        Some("/elysianfields/")
    );
    assert_eq!(
        normalize_subpath_base("/elysianfields/index.html?lang=en#top").as_deref(),
        Some("/elysianfields/")
    );

    // Reject traversal, backslashes, control bytes, and non-ASCII.
    for bad in [
        "/elysianfields/../secret",
        "/elysianfields\\pkg",
        "/elysianfields/\n",
        "/elysianfields/\u{2014}",
    ] {
        assert!(
            normalize_subpath_base(bad).is_none(),
            "expected None for {bad:?}"
        );
    }
}

#[test]
fn websocket_url_normalization_and_controller_rejection_hardening() {
    assert_eq!(
        normalize_ws_gateway_url("  wss://example.invalid//elysianfields//ws?room=alpha  ")
            .as_deref(),
        Ok("wss://example.invalid/elysianfields/ws?room=alpha")
    );
    assert_eq!(
        normalize_ws_gateway_url("ws://localhost:8443/elysianfields/ws/").as_deref(),
        Ok("ws://localhost:8443/elysianfields/ws/")
    );
    assert_eq!(
        normalize_ws_gateway_url("ws://[::1]:8080/ws").as_deref(),
        Ok("ws://[::1]:8080/ws")
    );

    for bad in [
        "",
        "ws://",
        "ws://a",
        "wss://",
        "wss://a",
        "wss:///elysianfields/ws",
        "wss://example.invalid/elysianfields/../admin",
        "wss://example.invalid/ws bad",
        "wss://example.invalid/ws\r\nX-Inject: 1",
        "wss://example.invalid/ws\\\n",
        "wss://example.invalid/\u{2014}",
        "https://example.invalid/elysianfields/ws",
    ] {
        assert!(
            normalize_ws_gateway_url(bad).is_err(),
            "expected error for {bad:?}"
        );
    }

    let mut ctrl = WasmArenaController::new();
    let ok_snap = ctrl.handle_command(WasmCommand::ConnectWebSocket {
        url: "  wss://pod.example.invalid//elysianfields//ws?room=beta  ".to_owned(),
    });
    assert_eq!(ok_snap.multiplayer.status, MultiplayerStatus::Ready);
    assert_eq!(
        ok_snap.multiplayer.url.as_deref(),
        Some("wss://pod.example.invalid/elysianfields/ws?room=beta")
    );

    let err_snap = ctrl.handle_command(WasmCommand::ConnectWebSocket {
        url: "wss:///elysianfields/ws".to_owned(),
    });
    assert!(err_snap.last_status.starts_with("error:"));
}

#[test]
fn web_assets_guarantee_no_console_errors_and_runtime_guards() {
    for (name, content) in [
        ("bevy_app.html", BEVY_APP_HTML),
        ("app.js", APP_JS),
        ("index.html", INDEX_HTML),
    ] {
        assert!(
            !content.contains("console.error("),
            "{name} must not emit console.error()"
        );
        assert!(
            !content.contains("console.warn("),
            "{name} must not emit console.warn()"
        );
    }

    assert!(BEVY_APP_HTML.contains("function normalizeSubpathBase("));
    assert!(BEVY_APP_HTML.contains("function checkCrossOriginIsolation("));
    assert!(BEVY_APP_HTML.contains("function computeClampedDpr("));
    assert!(BEVY_APP_HTML.contains("requestAdapter()"));
    assert!(BEVY_APP_HTML.contains("webglcontextlost"));
    assert!(BEVY_APP_HTML.contains("unhandledrejection"));
    assert!(APP_JS.contains("function resolveClientSubpathBase("));
    assert!(APP_JS.contains("if (!response.ok)"));
    assert!(APP_JS.contains("window.crossOriginIsolated"));
}
