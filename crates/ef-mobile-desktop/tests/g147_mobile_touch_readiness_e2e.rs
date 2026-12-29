#![forbid(unsafe_code)]

use ef_mobile_desktop::{FormParseError, MobileDesktopConfig, parse_email, parse_server_addr};

#[test]
fn mobile_desktop_forms_and_config_reject_invisible_bidi_and_controls() {
    assert_eq!(
        parse_email("user@example.org").expect("valid email"),
        "user@example.org"
    );
    for bad in [
        "user\u{202e}@example.org",
        "user\u{200b}@example.org",
        "user\u{00ad}@example.org",
        "user\u{feff}@example.org",
        "user\u{0085}@example.org",
        "user\x07@example.org",
        "user\n@example.org",
    ] {
        assert_eq!(
            parse_email(bad),
            Err(FormParseError::InvalidEmail),
            "parse_email must reject {bad:?}"
        );
    }

    assert!(parse_server_addr("http://127.0.0.1:8089").is_ok());
    assert!(parse_server_addr("http://127.0.0.1:8089\u{202e}").is_err());
    assert!(parse_server_addr("https://127.0.0.1:8089").is_err());

    let cfg_a = MobileDesktopConfig::parse_args(["--demo"]).expect("demo config");
    let cfg_b = MobileDesktopConfig::parse_args(["--demo"]).expect("demo config repeat");
    assert_eq!(cfg_a, cfg_b);
}
