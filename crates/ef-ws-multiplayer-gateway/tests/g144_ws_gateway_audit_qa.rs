#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_ws_multiplayer_gateway::{
    HttpRequest, MAX_CONTROL_PAYLOAD_BYTES, MAX_WS_FRAME_BYTES, PROXY_SPOILER_BOOK_5A_INDEX,
    WsFrameError, WsOriginPolicy, scrub_proxy_spoiler, try_pop_ws_frame,
    validate_download_base_url,
};

fn upgrade_req_with_host(origin: &str, host: &str) -> HttpRequest {
    let mut headers = BTreeMap::new();
    headers.insert("origin".to_owned(), origin.to_owned());
    headers.insert("host".to_owned(), host.to_owned());
    HttpRequest {
        method: "GET".to_owned(),
        target: "/ws".to_owned(),
        version: "HTTP/1.1".to_owned(),
        headers,
    }
}

#[test]
fn validate_download_base_url_blocks_encoded_traversal_and_bad_authority() {
    assert!(validate_download_base_url("https://cdn.example.com/releases").is_ok());
    assert!(validate_download_base_url("/downloads/releases").is_ok());

    for bad in [
        "https://cdn.example.com/%2e%2e/etc/passwd",
        "https://cdn.example.com/%2E%2E/secret",
        "https://cdn.example.com/a%2fb",
        "https://cdn.example.com/a%5cb",
        "https://cdn.example.com/a%00b",
        "https://cdn.example.com/%252e%252e/secret",
        "https://user:pass@cdn.example.com/files",
        "https://evil.example.com?@cdn.example.com/files",
        "https://evil.example.com#cdn.example.com",
        "https:///missing-host",
    ] {
        assert!(
            validate_download_base_url(bad).is_err(),
            "expected rejection for {bad}"
        );
    }
}

#[test]
fn origin_policy_rejects_hash_and_backslash_in_host_header() {
    let policy = WsOriginPolicy {
        allowed_origins: Vec::new(),
        allow_missing_origin: false,
    };

    let valid = upgrade_req_with_host("https://play.example.com", "play.example.com:443");
    assert!(policy.check_request(&valid).is_ok());

    for bad_host in [
        "play.example.com#evil.example",
        "play.example.com\\evil.example",
        "play.example.com@evil.example",
        "play.example.com?x=1",
    ] {
        let req = upgrade_req_with_host("https://play.example.com", bad_host);
        assert!(
            policy.check_request(&req).is_err(),
            "expected Host rejection for {bad_host}"
        );
    }
}

#[test]
fn scrub_proxy_spoiler_folds_extended_invisible_and_rtl_mark_obfuscation() {
    let word = concat!("ni", "hilux");
    let invisible = "ni\u{180E}hi\u{2061}\u{2062}\u{2063}\u{2064}\u{2065}lux";
    let (_, hit_inv) = scrub_proxy_spoiler(invisible, PROXY_SPOILER_BOOK_5A_INDEX - 1);
    assert!(hit_inv);

    let rev: String = word.chars().rev().collect();
    for bidi in ['\u{200F}', '\u{061C}', '\u{202E}', '\u{2067}'] {
        let sample = format!("{bidi}{rev}");
        let (_, hit) = scrub_proxy_spoiler(&sample, PROXY_SPOILER_BOOK_5A_INDEX - 1);
        assert!(hit, "expected bidi scrub for U+{:04X}", bidi as u32);
    }

    let (_, unlocked) = scrub_proxy_spoiler(invisible, PROXY_SPOILER_BOOK_5A_INDEX);
    assert!(!unlocked);
}

#[test]
fn ws_frame_parser_fails_closed_on_oversized_payload_and_control_frames() {
    let mut oversized_ctrl = vec![0x89u8, 0x80u8 | (MAX_CONTROL_PAYLOAD_BYTES as u8 + 1)];
    assert!(matches!(
        try_pop_ws_frame(&mut oversized_ctrl, true, MAX_WS_FRAME_BYTES),
        Err(WsFrameError::ControlPayloadTooLarge { .. })
    ));

    let too_big = (MAX_WS_FRAME_BYTES as u64) + 1;
    let mut header = Vec::with_capacity(10);
    header.push(0x82); // FIN + binary
    header.push(0x80 | 127); // masked + 64-bit length
    header.extend_from_slice(&too_big.to_be_bytes());
    assert!(matches!(
        try_pop_ws_frame(&mut header, true, MAX_WS_FRAME_BYTES),
        Err(WsFrameError::PayloadTooLarge { .. })
    ));
}
