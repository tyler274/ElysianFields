#![forbid(unsafe_code)]
//! G146.39 end-to-end QA suite for `m1-web-delivery`:
//! - COOP/COEP isolation headers, CSP verification, and subpath rejection of `%3a`, `%40`,
//!   double-encoding, control, and invisible/bidi chars

use m1_web_delivery::csp::{CspSurface, parse_and_verify_csp};
use m1_web_delivery::subpath::{SubpathError, SubpathMount};
use m1_web_delivery::{build_isolation_headers, verify_isolation_headers};

#[test]
fn web_delivery_headers_csp_and_subpath_traversal_guards_hold() {
    let headers = build_isolation_headers(true);
    assert!(verify_isolation_headers(&headers, true).is_ok());
    assert!(
        parse_and_verify_csp(CspSurface::WebApp.canonical_header(), CspSurface::WebApp).is_ok()
    );

    let mount = SubpathMount::from_origin("https://dabney.moe").expect("valid origin");
    for bad in [
        "cards/a%3ab.png",
        "cards/a%40b.png",
        "cards/%252e%252e/x.png",
        "cards/%2e%2e/x.png",
    ] {
        assert_eq!(
            mount.resolve_asset_url(bad),
            Err(SubpathError::PathTraversalDetected),
            "expected traversal reject for {bad}"
        );
    }
    assert_eq!(
        mount.resolve_asset_url("cards/\u{202E}bad.png"),
        Err(SubpathError::InvalidPathCharacter)
    );
}
