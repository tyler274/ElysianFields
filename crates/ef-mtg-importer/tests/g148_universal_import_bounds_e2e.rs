//! E2E tests for `ef-mtg-importer`: universal decklist import sanitization,
//! oversized/control/commander-count rejections, and deterministic digest parity.

#![forbid(unsafe_code)]

use ef_mtg_importer::{
    DecklistImportBoundsError, MAX_COMMANDERS, MAX_IMPORT_BYTES, MAX_IMPORT_LINES,
    prepare_universal_decklist_import, validate_commander_count_pure, validate_raw_import_bounds,
};

#[test]
fn universal_decklist_import_sanitizes_and_rejects_oversized_or_too_many_commanders() {
    let raw = "1 Sol Ring\n1 Arcane Signet\n1 Command Tower\n";
    let env_a =
        prepare_universal_decklist_import(raw, &["Atraxa, Praetors' Voice"]).expect("valid import");
    let env_b =
        prepare_universal_decklist_import(raw, &["Atraxa, Praetors' Voice"]).expect("valid repeat");

    assert_eq!(env_a.digest_u64, env_b.digest_u64);
    assert_ne!(env_a.digest_u64, 0);
    assert_eq!(env_a.sanitized_lines.len(), 3);
    assert_eq!(env_a.commander_keys.len(), 1);

    // Commander count bounds: 0..=2 valid, > 2 rejected fail-closed.
    assert!(validate_commander_count_pure(0).is_ok());
    assert!(validate_commander_count_pure(MAX_COMMANDERS).is_ok());
    assert!(validate_commander_count_pure(MAX_COMMANDERS + 1).is_err());
    assert!(matches!(
        prepare_universal_decklist_import(raw, &["Cmd A", "Cmd B", "Cmd C"]),
        Err(DecklistImportBoundsError::TooManyCommanders { count: 3 })
    ));

    // Oversized byte payload rejected fail-closed.
    let huge = "a".repeat(MAX_IMPORT_BYTES + 1);
    assert!(matches!(
        validate_raw_import_bounds(&huge),
        Err(DecklistImportBoundsError::PayloadTooLarge { .. })
    ));

    // Too many lines rejected fail-closed.
    let many_lines = "x\n".repeat(MAX_IMPORT_LINES + 1);
    assert!(matches!(
        validate_raw_import_bounds(&many_lines),
        Err(DecklistImportBoundsError::TooManyLines { .. })
    ));
}
