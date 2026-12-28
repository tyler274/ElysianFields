#![forbid(unsafe_code)]
//! G144.92 QA suite for `m1-web-delivery`.
//!
//! Covers COOP/COEP/CORP isolation header enforcement, CSP validation,
//! invisible/bidi and double-encoded traversal rejection in `SubpathMount`,
//! and bundle budget/TTL clamping.

use m1_web_delivery::csp::{CspSurface, parse_and_verify_csp};
use m1_web_delivery::subpath::{NormalizedOrigin, SubpathError, SubpathMount};
use m1_web_delivery::{
    COEP_HEADER_NAME, COEP_REQUIRE_CORP, COOP_HEADER_NAME, MAX_CACHE_TTL_SECONDS,
    MAX_WASM_BUNDLE_BYTES, build_isolation_headers, clamp_cache_ttl_seconds_pure,
    compute_bundle_chunk_count_checked_pure, verify_isolation_headers,
};

#[test]
fn isolation_headers_csp_and_bundle_bounds_fail_closed() {
    let headers = build_isolation_headers(true);
    assert!(verify_isolation_headers(&headers, true).is_ok());
    assert!(
        verify_isolation_headers(
            &[
                (COOP_HEADER_NAME, "same-origin\r\nX-Evil: 1"),
                (COEP_HEADER_NAME, COEP_REQUIRE_CORP),
            ],
            false
        )
        .is_err()
    );
    assert!(
        parse_and_verify_csp(CspSurface::WebApp.canonical_header(), CspSurface::WebApp).is_ok()
    );
    assert!(parse_and_verify_csp("default-src 'unsafe-inline'", CspSurface::WebApp).is_err());

    assert_eq!(
        clamp_cache_ttl_seconds_pure(u32::MAX),
        MAX_CACHE_TTL_SECONDS
    );
    assert!(compute_bundle_chunk_count_checked_pure(MAX_WASM_BUNDLE_BYTES + 1, 65_536).is_err());
}

#[test]
fn subpath_and_origin_reject_bidi_invisible_nul_and_double_encoding() {
    assert!(matches!(
        NormalizedOrigin::parse("https://dabney.moe\u{200B}"),
        Err(SubpathError::OriginContainsPathOrQuery)
    ));
    assert!(matches!(
        NormalizedOrigin::parse(r"https://dabney.moe\evil.example"),
        Err(SubpathError::OriginContainsPathOrQuery)
    ));

    let mount = SubpathMount::from_origin("https://dabney.moe").expect("valid origin");
    assert_eq!(
        mount
            .resolve_asset_url("cards/001.png")
            .expect("valid asset"),
        "https://dabney.moe/elysianfields/assets/cards/001.png"
    );

    for bad_path in [
        "cards/\u{200B}001.png",
        "cards/\u{202E}001.png",
        "cards/\u{FEFF}001.png",
        r"cards\001.png",
    ] {
        assert_eq!(
            mount.resolve_asset_url(bad_path),
            Err(SubpathError::InvalidPathCharacter),
            "expected invalid char reject for {bad_path:?}"
        );
    }

    for bad_enc in [
        "cards/001%00.png",
        "cards/%252e%252e/secret.png",
        "cards/%2e%2e/secret.png",
        "cards/a%2fb.png",
        "cards/a%5cb.png",
    ] {
        assert_eq!(
            mount.resolve_asset_url(bad_enc),
            Err(SubpathError::PathTraversalDetected),
            "expected traversal reject for {bad_enc:?}"
        );
    }
}
