//! G144.10 SSRF and authority-hardening QA suite for `ef-vrm-stage`.
//!
//! Verifies `VoiceboxEndpoint::parse_loopback` rejects userinfo (`@`),
//! percent-encoded host spoofing, backslashes, whitespace/control characters,
//! unslashed `?`/`#` authority suffixes, invalid/non-`u16` ports, trailing junk
//! after `[::1]`, and non-plain-HTTP schemes (`https`, `ws`, `wss`, `file`).

#![forbid(unsafe_code)]

use ef_vrm_stage::{StageTheaterError, VoiceboxEndpoint};

#[test]
fn voicebox_endpoint_rejects_ssrf_userinfo_query_backslash_and_non_http() {
    for good in [
        "http://127.0.0.1",
        "http://127.0.0.1:8080/synth?format=wav",
        "http://localhost:17493/api",
        "http://[::1]:17493/api?mode=fast",
        "http://[::1]/health",
    ] {
        let ep = VoiceboxEndpoint::parse_loopback(good).expect("valid loopback endpoint");
        assert_eq!(ep.as_str(), good);
    }

    for bad in [
        "http://127.0.0.1?host=evil",
        "http://127.0.0.1#frag",
        "http://localhost?redirect=evil.example",
        "http://localhost#frag",
        "http://[::1]?host=evil",
        "http://[::1]#frag",
        "http://127.0.0.1:8080@evil.example/api",
        "http://localhost:80@evil.example/api",
        "http://[::1]:8080@evil.example/api",
        "http://user:pass@127.0.0.1:8080/api",
        "http://127.0.0.1%40evil.example/api",
        "http://127.0.0.1%2fevil.example/api",
        r"http://127.0.0.1\evil.example/api",
        r"http://[::1]\evil.example/api",
        "http://127.0.0.1:8080\n/api",
        "http://127.0.0.1:8080\r/api",
        " http://127.0.0.1:8080/api",
        "http://127.0.0.1:8080/api ",
        "http://127.0.0.1:0/api",
        "http://127.0.0.1:65536/api",
        "http://127.0.0.1:99999/api",
        "http://127.0.0.1:abc/api",
        "http://[::1]suffix/api",
        "http://[::1]:abc/api",
        "https://127.0.0.1:8080/api",
        "ws://127.0.0.1:8080/api",
        "wss://127.0.0.1:8080/api",
        "file:///etc/passwd",
        "http://127.0.0.1.evil.example/api",
        "http://0.0.0.0:8080/api",
        "http://169.254.169.254/latest/meta-data/",
    ] {
        let err = VoiceboxEndpoint::parse_loopback(bad)
            .expect_err(&format!("expected rejection for `{bad}`"));
        assert!(matches!(
            err,
            StageTheaterError::NonLoopbackVoiceboxEndpoint(_)
        ));
        assert!(err.to_string().is_ascii() || bad.chars().any(|c| c.is_control()));
    }
}
