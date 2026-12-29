#![forbid(unsafe_code)]

use ef_wasm_web_client::{
    DEFAULT_DEVICE_PIXEL_RATIO, MAX_DESKTOP_DEVICE_PIXEL_RATIO, MAX_MOBILE_DEVICE_PIXEL_RATIO,
    clamp_device_pixel_ratio, evaluate_isolation_status, normalize_subpath_base,
    normalize_ws_gateway_url,
};

#[test]
fn coop_coep_isolation_and_dpr_clamping_hold() {
    let ready = evaluate_isolation_status(true, true);
    assert!(ready.threads_ready);
    assert_eq!(ready.badge_label, "COOP/COEP READY");

    let missing = evaluate_isolation_status(false, false);
    assert!(!missing.threads_ready);
    assert!(missing.diagnostic.contains("Cross-Origin-Opener-Policy"));
    assert!(missing.diagnostic.contains("Cross-Origin-Embedder-Policy"));

    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -2.0] {
        assert_eq!(
            clamp_device_pixel_ratio(bad, true),
            DEFAULT_DEVICE_PIXEL_RATIO
        );
        assert_eq!(
            clamp_device_pixel_ratio(bad, false),
            DEFAULT_DEVICE_PIXEL_RATIO
        );
    }
    assert_eq!(
        clamp_device_pixel_ratio(99.0, true),
        MAX_MOBILE_DEVICE_PIXEL_RATIO
    );
    assert_eq!(
        clamp_device_pixel_ratio(99.0, false),
        MAX_DESKTOP_DEVICE_PIXEL_RATIO
    );
}

#[test]
fn subpath_and_ws_gateway_reject_encoded_traversal_and_controls() {
    assert_eq!(
        normalize_subpath_base("/elysianfields"),
        Some("/elysianfields/".to_owned())
    );
    assert_eq!(
        normalize_subpath_base("/elysianfields/index.html?x=1"),
        Some("/elysianfields/".to_owned())
    );
    for bad in [
        "/elysianfields/../secret",
        "/elysianfields/%2e%2e/secret",
        "/elysianfields/%252e%252e/secret",
        "/elysianfields/%2f/evil",
        "/elysianfields/%5c/evil",
        "/elysianfields/%00",
        "/elysianfields\\evil",
        "/elysianfields\u{0000}",
    ] {
        assert_eq!(
            normalize_subpath_base(bad),
            None,
            "expected None for {bad:?}"
        );
    }

    assert!(normalize_ws_gateway_url("wss://example.com/elysianfields/ws").is_ok());
    assert!(normalize_ws_gateway_url("http://example.com/ws").is_err());
    assert!(normalize_ws_gateway_url("wss://example.com/../ws").is_err());
    assert!(normalize_ws_gateway_url("wss://example.com/ws\r\n").is_err());
}
