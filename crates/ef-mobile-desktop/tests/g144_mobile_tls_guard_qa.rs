#![forbid(unsafe_code)]
//! G144.6 QA suite for `ef-mobile-desktop`: fail-closed HTTPS/TLS rejection
//! (no plain-TCP downgrade), CLI validation, and safe default demo mode.

use ef_mobile_desktop::{ConfigError, LaunchMode, MobileDesktopConfig, parse_server_addr};

#[test]
fn https_and_control_char_server_urls_fail_closed_without_downgrade() {
    for rejected in [
        "https://127.0.0.1:8089",
        "HTTPS://example.invalid:443",
        "HtTpS://127.0.0.1:8443/api",
        "wss://127.0.0.1:8089",
        "http://127.0.0.1:8089\n",
        "http://127.0.0.1:8089\0",
        "  https://127.0.0.1:8089  ",
        "",
        "   ",
        "http://",
        "http://127.0.0.1:8089 foo",
    ] {
        let err = parse_server_addr(rejected).expect_err("must reject unsafe or invalid URL");
        assert!(
            matches!(err, ConfigError::InvalidServerAddress { .. }),
            "unexpected error for {rejected:?}: {err:?}"
        );
    }

    let ok = parse_server_addr("http://127.0.0.1:8089/health").expect("valid loopback http");
    assert_eq!(ok.port(), 8089);
}

#[test]
fn cli_server_flag_and_equals_syntax_reject_https_and_conflicting_modes() {
    assert!(matches!(
        MobileDesktopConfig::parse_args(["--server", "https://127.0.0.1:8443"]),
        Err(ConfigError::InvalidServerAddress { .. })
    ));
    assert!(matches!(
        MobileDesktopConfig::parse_args(["--server=HTTPS://127.0.0.1:8443"]),
        Err(ConfigError::InvalidServerAddress { .. })
    ));
    assert!(matches!(
        MobileDesktopConfig::parse_args(["--demo", "--server", "http://127.0.0.1:8089"]),
        Err(ConfigError::ConflictingLaunchModes)
    ));
    assert!(matches!(
        MobileDesktopConfig::parse_args(["--owed-demo", "--signed-in-demo"]),
        Err(ConfigError::ConflictingDemoPreviews)
    ));

    let live = MobileDesktopConfig::parse_args(["--server=http://127.0.0.1:8089"])
        .expect("valid loopback live config");
    assert!(matches!(live.mode, LaunchMode::LiveServer { .. }));
}

#[test]
fn default_config_uses_isolated_demo_mode_without_network() {
    let cfg = MobileDesktopConfig::default();
    assert_eq!(cfg.mode, LaunchMode::Demo);
    assert!(MobileDesktopConfig::usage().is_ascii());
}
