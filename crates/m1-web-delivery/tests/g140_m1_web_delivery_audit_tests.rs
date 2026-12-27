#![forbid(unsafe_code)]

use m1_web_delivery::csp::{CspSurface, WEB_APP_CSP, parse_and_verify_csp};
use m1_web_delivery::subpath::{SubpathError, SubpathMount};

#[test]
fn csp_rejects_crlf_control_chars_and_dangerous_schemes() {
    let crlf = format!("{WEB_APP_CSP}\r\nX-Injected: 1");
    assert!(parse_and_verify_csp(&crlf, CspSurface::WebApp).is_err());

    let nul = format!("{WEB_APP_CSP}\0");
    assert!(parse_and_verify_csp(&nul, CspSurface::WebApp).is_err());

    let js_connect = format!("{WEB_APP_CSP}; connect-src javascript:alert(1)");
    assert!(parse_and_verify_csp(&js_connect, CspSurface::WebApp).is_err());

    let blob_worker = format!("{WEB_APP_CSP}; worker-src blob:");
    assert!(parse_and_verify_csp(&blob_worker, CspSurface::WebApp).is_err());

    let ws_connect = format!("{WEB_APP_CSP}; connect-src wss://evil.example/ws");
    assert!(parse_and_verify_csp(&ws_connect, CspSurface::WebApp).is_err());

    assert!(parse_and_verify_csp(WEB_APP_CSP, CspSurface::WebApp).is_ok());
}

#[test]
fn subpath_rejects_userinfo_origin_mixed_traversal_and_inline_schemes() {
    assert_eq!(
        SubpathMount::from_origin("https://trusted.example@evil.example"),
        Err(SubpathError::OriginContainsPathOrQuery)
    );

    let mount = SubpathMount::from_origin("https://clinic.example.org").expect("valid origin");
    for bad_path in ["fonts/%2e./secret", "fonts/.%2E/secret"] {
        assert_eq!(
            mount.resolve_asset_url(bad_path),
            Err(SubpathError::PathTraversalDetected)
        );
    }
    for bad_scheme in [
        "javascript:alert(1)",
        "DATA:text/html,<h1>x</h1>",
        "vbscript:msgbox(1)",
        "blob:https://clinic.example.org/id",
    ] {
        assert_eq!(
            mount.resolve_app_url(bad_scheme),
            Err(SubpathError::ExternalUrlNotAllowed)
        );
    }
}
