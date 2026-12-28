#![forbid(unsafe_code)]

use ef_mobile_desktop::{MobileDesktopConfig, parse_server_addr};

#[test]
fn mobile_desktop_server_addr_rejects_tls_control_and_whitespace() {
    assert!(parse_server_addr("http://127.0.0.1:8089").is_ok());
    assert!(parse_server_addr("127.0.0.1:8089").is_ok());
    assert!(parse_server_addr("https://127.0.0.1:8089").is_err());
    assert!(parse_server_addr("http://127.0.0.1:8089\r\n").is_err());
    assert!(parse_server_addr("http://127.0.0.1:8089\u{0000}").is_err());
    assert!(parse_server_addr("http://127.0.0.1:8089\u{0085}").is_err());
    assert!(parse_server_addr("http://127.0.0.1:8089 evil").is_err());
    assert!(parse_server_addr("").is_err());

    assert!(MobileDesktopConfig::parse_args(["--demo", "--server=127.0.0.1:8089"]).is_err());
    assert!(MobileDesktopConfig::parse_args(["--demo"]).is_ok());
}
