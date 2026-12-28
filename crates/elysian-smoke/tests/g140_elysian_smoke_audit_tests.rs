#![forbid(unsafe_code)]
//! Regression tests for the elysian-smoke security, bounds, and clean-room audit.

use elysian_smoke::{SubpathError, WEB_SUBPATH, strip_web_subpath};

#[test]
fn strip_web_subpath_rejects_backslash_and_encoded_traversal() {
    let traversal_cases = [
        "/elysianfields/a\\..\\secret",
        "/elysianfields/assets\\app.wasm",
        "/elysianfields/%2e%2e/secret",
        "/elysianfields/%2E%2e/secret",
        "/elysianfields/.%2E/secret",
        "/elysianfields/%2e./secret",
        "/elysianfields/assets%2f..%2fsecret",
        "/elysianfields/assets%2Fapp.wasm",
        "/elysianfields/assets%5csecret",
        "/elysianfields/assets%5Csecret",
        "/elysianfields/assets/app.wasm?next=..",
        "/elysianfields/..#frag",
    ];
    for case in traversal_cases {
        assert_eq!(
            strip_web_subpath(case),
            Err(SubpathError::ParentTraversal),
            "expected traversal rejection for {case}"
        );
    }
}

#[test]
fn strip_web_subpath_rejects_controls_and_whitespace_and_keeps_valid_routes() {
    for bad in [
        "/elysianfields/app\r\n.wasm",
        "/elysianfields/app\0.wasm",
        "/elysianfields/app .wasm",
        " /elysianfields/app.wasm",
        "/elysianfields/app.wasm\t",
    ] {
        assert_eq!(
            strip_web_subpath(bad),
            Err(SubpathError::OutsideMountPrefix),
            "expected prefix/hygiene rejection for {bad:?}"
        );
    }

    assert_eq!(strip_web_subpath(WEB_SUBPATH), Ok(""));
    assert_eq!(
        strip_web_subpath("/elysianfields/assets/app.v1.wasm?cache=ok"),
        Ok("/assets/app.v1.wasm?cache=ok")
    );
}
