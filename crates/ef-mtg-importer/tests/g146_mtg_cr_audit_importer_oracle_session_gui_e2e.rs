//! G146.66 E2E tests for `ef-mtg-importer`.
//!
//! Covers control/invisible/bidi and script/style markup stripping, raw byte
//! and line caps, commander extraction caps, and deterministic SHA-256 digests.

#![forbid(unsafe_code)]

use ef_mtg_importer::{
    DecklistImportBoundsError, MAX_IMPORT_BYTES, MAX_IMPORT_LINES, extract_commanders,
    prepare_universal_decklist_import, sanitize_import_line, validate_raw_import_bounds,
};

#[test]
fn importer_sanitizes_control_bidi_markup_and_enforces_caps() {
    let cleaned = sanitize_import_line(
        "1\x00\u{202E}\u{200B} Sol <script>alert(1)</script> Ring <style>x{}</style>\x1b",
    );
    assert_eq!(cleaned, "1 Sol Ring");
    assert!(cleaned.is_ascii());

    assert!(matches!(
        validate_raw_import_bounds(&"x".repeat(MAX_IMPORT_BYTES + 1)),
        Err(DecklistImportBoundsError::PayloadTooLarge { .. })
    ));
    assert!(matches!(
        validate_raw_import_bounds(&"1 Sol Ring\n".repeat(MAX_IMPORT_LINES + 1)),
        Err(DecklistImportBoundsError::TooManyLines { .. })
    ));
    assert!(matches!(
        extract_commanders(&["A", "B", "C"]),
        Err(DecklistImportBoundsError::TooManyCommanders { count: 3 })
    ));

    let env_a = prepare_universal_decklist_import("1 Sol Ring\n1 Command Tower\n", &["Sol Ring"])
        .expect("import a");
    let env_b = prepare_universal_decklist_import("1 Sol Ring\n1 Command Tower\n", &["Sol Ring"])
        .expect("import b");
    assert_eq!(env_a, env_b);
}
