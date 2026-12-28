#![forbid(unsafe_code)]

use ef_commander_tcp_net::validate_display_text;

#[test]
fn tcp_display_text_rejects_leading_trailing_c1_and_invisible_controls() {
    assert_eq!(
        validate_display_text("  Stelle_01  ", "name", 64),
        Ok("Stelle_01")
    );
    for bad in [
        "Stelle\u{0085}",
        "\u{0085}Stelle",
        "Stelle\u{00AD}",
        "Stelle\u{061C}",
        "Stelle\u{180E}",
        "Stelle\u{2060}",
        "Stelle\u{202E}",
        "Stelle\u{FEFF}",
        "Stelle\r\n",
        "Stelle\u{0000}",
    ] {
        assert!(
            validate_display_text(bad, "name", 64).is_err(),
            "expected rejection for {bad:?}"
        );
    }
}
