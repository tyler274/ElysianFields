//! Integration tests for decklist import bounds, duplicate folding, and Commander pre-audit.

use ef_decklist_import::{
    CI_G, CI_R, CI_W, IMPORT_AUDIT_KANI_HARNESS_COUNT, ImportAuditCard, ImportBoundsError,
    MAX_IMPORT_BYTES, preaudit_commander_import, validate_raw_decklist_bounds,
};

#[test]
fn raw_decklist_bounds_reject_empty_oversized_truncated_and_negative_lines() {
    assert_eq!(
        validate_raw_decklist_bounds("   \n\t "),
        Err(ImportBoundsError::EmptyInput)
    );

    let huge = "1 Plains\n".repeat((MAX_IMPORT_BYTES / 8) + 10);
    assert!(matches!(
        validate_raw_decklist_bounds(&huge),
        Err(ImportBoundsError::InputTooLarge { .. })
    ));

    assert!(matches!(
        validate_raw_decklist_bounds("4"),
        Err(ImportBoundsError::InvalidLineQuantity { line_number: 1, .. })
    ));
    assert!(matches!(
        validate_raw_decklist_bounds("0 Sol Ring"),
        Err(ImportBoundsError::InvalidLineQuantity { line_number: 1, .. })
    ));
    assert!(matches!(
        validate_raw_decklist_bounds("-2 Plains"),
        Err(ImportBoundsError::InvalidLineQuantity { line_number: 1, .. })
    ));

    let valid = "Commander:\n1 Sample Commander\n\nDeck:\n38 Plains\n// comment\n1 Sol Ring\n";
    let summary = validate_raw_decklist_bounds(valid).expect("valid decklist passes bounds");
    assert_eq!(summary.card_lines, 3);
    assert_eq!(summary.total_quantity, 40);
    assert_eq!(IMPORT_AUDIT_KANI_HARNESS_COUNT, 2);
}

#[test]
fn duplicate_folding_and_100_card_wubrg_preaudit_detect_violations() {
    let legal = vec![
        ImportAuditCard {
            name: "Mono White Hero".to_owned(),
            quantity: 1,
            color_identity_mask: CI_W,
            is_basic_land: false,
            is_commander: true,
            is_repeatable_allowed: false,
        },
        ImportAuditCard {
            name: "Plains".to_owned(),
            quantity: 50,
            color_identity_mask: CI_W,
            is_basic_land: true,
            is_commander: false,
            is_repeatable_allowed: false,
        },
        ImportAuditCard {
            name: " plains ".to_owned(),
            quantity: 49,
            color_identity_mask: CI_W,
            is_basic_land: true,
            is_commander: false,
            is_repeatable_allowed: false,
        },
    ];
    let ok = preaudit_commander_import(&legal).expect("legal 100-card mono-white deck");
    assert!(ok.is_legal_commander_100);
    assert_eq!(ok.total_cards, 100);
    assert_eq!(ok.folded_entries.len(), 2);

    let mut invalid = legal;
    invalid.push(ImportAuditCard {
        name: "Red Burn".to_owned(),
        quantity: 1,
        color_identity_mask: CI_R,
        is_basic_land: false,
        is_commander: false,
        is_repeatable_allowed: false,
    });
    invalid.push(ImportAuditCard {
        name: "Sol Ring".to_owned(),
        quantity: 1,
        color_identity_mask: 0,
        is_basic_land: false,
        is_commander: false,
        is_repeatable_allowed: false,
    });
    invalid.push(ImportAuditCard {
        name: "sol ring".to_owned(),
        quantity: 1,
        color_identity_mask: 0,
        is_basic_land: false,
        is_commander: false,
        is_repeatable_allowed: false,
    });

    let bad = preaudit_commander_import(&invalid).expect("audit completes with findings");
    assert!(!bad.is_legal_commander_100);
    assert_eq!(bad.total_cards, 103);
    assert_eq!(bad.off_color_cards, vec!["Red Burn".to_owned()]);
    assert_eq!(bad.singleton_violations, vec![("Sol Ring".to_owned(), 2)]);

    let reserved_err = preaudit_commander_import(&[ImportAuditCard {
        name: "Bad Mask".to_owned(),
        quantity: 1,
        color_identity_mask: CI_G | 0x80,
        is_basic_land: false,
        is_commander: true,
        is_repeatable_allowed: false,
    }])
    .expect_err("reserved WUBRG mask bits fail closed");
    assert!(matches!(
        reserved_err,
        ImportBoundsError::InvalidColorIdentityMask { .. }
    ));
}
