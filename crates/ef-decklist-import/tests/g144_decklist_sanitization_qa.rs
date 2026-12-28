//! G144.20 QA suite for `ef-decklist-import`.
//!
//! Covers invisible/bidi/control-char stripping inside `normalize_card_name`
//! (preventing duplicate-entry and banlist evasion), oversized/malformed raw
//! decklist bounds, and Commander color-identity / singleton pre-audit guards.

#![forbid(unsafe_code)]

use ef_decklist_import::{
    CI_U, CI_W, ImportAuditCard, ImportBoundsError, MAX_IMPORT_BYTES, MAX_IMPORT_LINES,
    MAX_RAW_IMPORT_BYTES, fold_duplicate_entries, import_decklist, normalize_card_name,
    preaudit_commander_import, validate_raw_decklist_bounds,
};

#[test]
fn normalize_card_name_strips_bidi_invisible_and_control_chars_for_dedup() {
    let variants = [
        "Sol Ring",
        "So\u{200B}l Ring",
        "Sol\u{00AD}\u{061C}\u{180E}\u{200E}\u{202E}\u{2060}\u{2069}\u{FEFF} Ring",
        "Sol\x00\x07\x1b Ring",
    ];
    for v in variants {
        assert_eq!(normalize_card_name(v), "Sol Ring", "failed for {v:?}");
    }

    let entries: Vec<ImportAuditCard> = variants
        .iter()
        .map(|name| ImportAuditCard {
            name: (*name).to_owned(),
            quantity: 1,
            color_identity_mask: 0,
            is_basic_land: false,
            is_commander: false,
            is_repeatable_allowed: false,
        })
        .collect();
    let folded = fold_duplicate_entries(&entries);
    assert_eq!(folded.len(), 1);
    assert_eq!(folded[0].quantity, 4);

    let audit = preaudit_commander_import(&entries).expect("preaudit");
    assert!(!audit.is_legal_commander_100);
    assert_eq!(audit.singleton_violations.len(), 1);
    assert_eq!(audit.singleton_violations[0].1, 4);
}

#[test]
fn decklist_import_rejects_oversized_and_off_color_inputs() {
    let too_big = "a".repeat(MAX_IMPORT_BYTES + 1);
    assert!(matches!(
        validate_raw_decklist_bounds(&too_big),
        Err(ImportBoundsError::InputTooLarge { .. })
    ));

    let too_many_lines = "1 Plains\n".repeat(MAX_IMPORT_LINES + 1);
    assert!(matches!(
        validate_raw_decklist_bounds(&too_many_lines),
        Err(ImportBoundsError::TooManyLines { .. })
    ));

    let over_raw = "1 Plains\n".repeat(MAX_RAW_IMPORT_BYTES / 8 + 1);
    assert!(import_decklist(&over_raw, None).is_err());

    let off_color = vec![
        ImportAuditCard {
            name: "White Commander".to_owned(),
            quantity: 1,
            color_identity_mask: CI_W,
            is_basic_land: false,
            is_commander: true,
            is_repeatable_allowed: false,
        },
        ImportAuditCard {
            name: "Blue Intruder".to_owned(),
            quantity: 1,
            color_identity_mask: CI_U,
            is_basic_land: false,
            is_commander: false,
            is_repeatable_allowed: false,
        },
    ];
    let rep = preaudit_commander_import(&off_color).expect("preaudit");
    assert!(!rep.is_legal_commander_100);
    assert_eq!(rep.off_color_cards, vec!["Blue Intruder".to_owned()]);
}
