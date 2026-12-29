#![forbid(unsafe_code)]

use ef_ws_multiplayer_gateway::{normalize_origin, validate_download_base_url};

#[test]
fn gateway_origin_and_download_url_reject_trailing_controls_and_double_encoding() {
    assert_eq!(
        normalize_origin("https://example.com:443"),
        Some("https://example.com".to_owned())
    );
    assert_eq!(
        normalize_origin("http://127.0.0.1:80"),
        Some("http://127.0.0.1".to_owned())
    );
    for bad in [
        "https://example.com\u{0085}",
        "https://example.com\r\n",
        "https://example.com\t",
        "https://example.com\u{202E}",
        "null",
        "*",
        "https://user@example.com",
        "javascript://example.com",
    ] {
        assert_eq!(normalize_origin(bad), None, "expected None for {bad:?}");
    }

    assert_eq!(
        validate_download_base_url("https://cdn.example.invalid/rel/"),
        Ok("https://cdn.example.invalid/rel".to_owned())
    );
    for bad in [
        "https://cdn.example.invalid/rel\u{0085}",
        "https://cdn.example.invalid/rel\r\n",
        "https://cdn.example.invalid/%252e%252e/rel",
        "https://cdn.example.invalid/%2e%2e/rel",
        "http://cdn.example.invalid/rel",
    ] {
        assert!(
            validate_download_base_url(bad).is_err(),
            "expected Err for {bad:?}"
        );
    }
}
