#![forbid(unsafe_code)]
//! G142.8 regression tests verifying `ef-mobile-desktop::parse_server_addr`
//! fails closed on `https://` rather than silently downgrading to plain TCP.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use ef_mobile_desktop::{ConfigError, MobileDesktopConfig, parse_server_addr};

#[test]
fn parse_server_addr_rejects_https_scheme_case_insensitively() {
    for raw in [
        "https://127.0.0.1:8089",
        "HTTPS://127.0.0.1:8443",
        "Https://127.0.0.1:8443/api?x=1#frag",
        "  https://[::1]:8443  ",
    ] {
        let err = parse_server_addr(raw).expect_err("https:// must fail closed");
        match err {
            ConfigError::InvalidServerAddress { value, detail } => {
                assert_eq!(value, raw);
                assert!(
                    detail.contains("https://") && detail.contains("TLS"),
                    "expected clear TLS error detail, got: {detail}"
                );
            }
            other => panic!("unexpected error variant for {raw}: {other:?}"),
        }
    }
}

#[test]
fn parse_server_addr_preserves_http_and_bare_host_port() {
    let expected_v4 = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 8089);
    let expected_v6 = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 8089);

    assert_eq!(parse_server_addr("127.0.0.1:8089").unwrap(), expected_v4);
    assert_eq!(
        parse_server_addr("http://127.0.0.1:8089").unwrap(),
        expected_v4
    );
    assert_eq!(
        parse_server_addr("HTTP://127.0.0.1:8089/ws?x=1#top").unwrap(),
        expected_v4
    );
    assert_eq!(parse_server_addr("[::1]:8089").unwrap(), expected_v6);
    assert_eq!(parse_server_addr("http://[::1]:8089").unwrap(), expected_v6);
}

#[test]
fn cli_server_flag_rejects_https_without_downgrade() {
    let err_split = MobileDesktopConfig::parse_args(["--server", "https://127.0.0.1:8443"])
        .expect_err("--server https:// must fail closed");
    assert!(matches!(
        err_split,
        ConfigError::InvalidServerAddress { .. }
    ));

    let err_eq = MobileDesktopConfig::parse_args(["--server=HTTPS://127.0.0.1:8443"])
        .expect_err("--server=HTTPS:// must fail closed");
    assert!(matches!(err_eq, ConfigError::InvalidServerAddress { .. }));
}
