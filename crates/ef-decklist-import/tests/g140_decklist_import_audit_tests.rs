#![forbid(unsafe_code)]

//! Targeted regression tests for the G140 ef-decklist-import audit.

use ef_decklist_import::{
    ImportError, MAX_RAW_IMPORT_BYTES, MAX_RAW_IMPORT_LINES, import_decklist,
    import_universal_decklist, normalize_card_name,
    parsers::text_common::parse_edhrec_category_header, validate_raw_decklist_bounds,
};

#[test]
fn raw_import_entrypoints_enforce_byte_and_line_limits() {
    let huge_bytes = "a".repeat(MAX_RAW_IMPORT_BYTES + 1);
    assert!(matches!(
        import_decklist(&huge_bytes, None),
        Err(ImportError::UnsupportedFormat(_))
    ));
    assert!(matches!(
        import_universal_decklist(&huge_bytes, None),
        Err(ImportError::UnsupportedFormat(_))
    ));

    let huge_lines = "1 Plains\n".repeat(MAX_RAW_IMPORT_LINES + 1);
    assert!(matches!(
        import_decklist(&huge_lines, None),
        Err(ImportError::UnsupportedFormat(_))
    ));
    assert!(matches!(
        import_universal_decklist(&huge_lines, None),
        Err(ImportError::UnsupportedFormat(_))
    ));
}

#[test]
fn quantity_parser_and_edhrec_header_handle_edge_cases() {
    let summary = validate_raw_decklist_bounds("SB:x Sol Ring\n1 Plains\n")
        .expect("bare 'x' token should not trigger empty-digit parse error");
    assert_eq!(summary.card_lines, 2);

    assert_eq!(
        parse_edhrec_category_header("Creatures (28)"),
        Some("Creatures".to_owned())
    );
    assert_eq!(parse_edhrec_category_header(")()"), None);
    assert_eq!(parse_edhrec_category_header("Foo ()"), None);
}

#[test]
fn accent_folding_remains_identical_with_unicode_escapes() {
    assert_eq!(normalize_card_name("\u{00c6}ther Vial"), "AEther Vial");
    assert_eq!(
        normalize_card_name("Lim-D\u{00fb}l\u{2019}s Vault"),
        "Lim-Dul's Vault"
    );
    assert_eq!(normalize_card_name("Caf\u{00e9} // Bar"), "Cafe // Bar");
}
