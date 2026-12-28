//! G146.4 E2E QA suite for `ef-mobile-desktop`:
//! - Server address parsing rejects control, invisible/bidi, HTTPS, and whitespace inputs
//! - CLI argument validation fails closed on conflicting modes

#![forbid(unsafe_code)]

use ef_mobile_desktop::{ConfigError, MobileDesktopConfig, parse_server_addr};

#[test]
fn parse_server_addr_rejects_invisible_bidi_controls_and_https() {
    assert!(parse_server_addr("http://127.0.0.1:8089").is_ok());
    assert!(parse_server_addr("127.0.0.1:8089").is_ok());
    assert!(parse_server_addr("[::1]:8089").is_ok());

    for bad in [
        "",
        "https://127.0.0.1:8089",
        "http://127.0.0.1:8089\r\n",
        "http://127.0.0.1:8089\u{0000}",
        "http://127.0.0.1:8089\u{0085}",
        "http://127.0.0.1:8089\u{00ad}",
        "http://127.0.0.1:8089\u{061c}",
        "http://127.0.0.1:8089\u{180e}",
        "http://127.0.0.1:8089\u{200b}",
        "http://\u{202e}127.0.0.1:8089",
        "http://127.0.0.1:8089\u{2066}",
        "http://127.0.0.1:8089\u{feff}",
    ] {
        assert!(
            parse_server_addr(bad).is_err(),
            "parse_server_addr must reject {bad:?}"
        );
    }

    let conflict = MobileDesktopConfig::parse_args(["--demo", "--server", "http://127.0.0.1:8089"]);
    assert_eq!(conflict, Err(ConfigError::ConflictingLaunchModes));
}
