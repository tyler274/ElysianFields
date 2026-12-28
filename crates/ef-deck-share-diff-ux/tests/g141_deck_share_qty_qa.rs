//! G141.84 regression tests verifying aligned quantity ceilings across
//! `codec::MAX_CARD_QUANTITY` and `MAX_EXPORT_CARD_QTY` (`250`).

#![forbid(unsafe_code)]

use ef_deck_share_diff_ux::{
    DeckCard, DeckExportTarget, DeckFormat, DeckSection, DeckSnapshot, DiffExportError,
    MAX_CARD_QUANTITY, MAX_EXPORT_CARD_QTY, MAX_EXPORT_LINE_BYTES, MAX_EXPORT_LINES,
    ShareDiffError, SimpleDeckEntry, canonicalize_deck, compute_symmetric_deck_diff,
    decode_share_code, encode_share_code, format_bounded_deck_export,
};

#[test]
fn codec_and_export_quantity_ceilings_match_and_roundtrip_without_truncation() {
    const {
        assert!(MAX_CARD_QUANTITY == MAX_EXPORT_CARD_QTY);
        assert!(MAX_CARD_QUANTITY == 250);
    }

    // 100..=250 cards now round-trip cleanly through codec, symmetric diff, and export.
    let qty = MAX_CARD_QUANTITY;
    let deck = DeckSnapshot {
        name: "Big Basic Pile".to_owned(),
        format: DeckFormat::Commander,
        declared_bracket: Some(2),
        commander_color_identity: 0,
        cards: vec![
            DeckCard::new(DeckSection::Commander, "Sol Commander", 1),
            DeckCard::new(DeckSection::Main, "Island", qty),
        ],
    };
    let canon = canonicalize_deck(&deck).expect("canonicalize 250-copy entry");
    let code = encode_share_code(&canon).expect("encode 250-copy deck");
    let decoded = decode_share_code(&code).expect("decode 250-copy deck");
    assert_eq!(decoded, canon);

    let entries: Vec<SimpleDeckEntry> = decoded
        .cards
        .iter()
        .map(|c| SimpleDeckEntry {
            section: c.section,
            card_name: c.name.clone(),
            quantity: c.quantity,
        })
        .collect();

    let diff = compute_symmetric_deck_diff(&entries, &entries).expect("diff 250-copy deck");
    assert!(diff.conserved);
    assert_eq!(diff.before_total, u64::from(qty) + 1);
    assert_eq!(diff.after_total, u64::from(qty) + 1);
    assert_eq!(diff.added_total, 0);
    assert_eq!(diff.removed_total, 0);

    for target in [
        DeckExportTarget::Arena,
        DeckExportTarget::Moxfield,
        DeckExportTarget::Archidekt,
    ] {
        let exported =
            format_bounded_deck_export(target, &entries, MAX_EXPORT_LINES).expect("export 250");
        assert!(exported.contains(&format!("{qty} Island")));
        assert!(
            exported
                .lines()
                .all(|line| line.len() <= MAX_EXPORT_LINE_BYTES)
        );
    }
}

#[test]
fn out_of_range_quantities_fail_closed_across_codec_diff_and_export() {
    let over = MAX_CARD_QUANTITY + 1;
    let over_deck = DeckSnapshot {
        name: "Over Cap".to_owned(),
        format: DeckFormat::Commander,
        declared_bracket: Some(2),
        commander_color_identity: 0,
        cards: vec![DeckCard::new(DeckSection::Main, "Island", over)],
    };
    assert!(matches!(
        canonicalize_deck(&over_deck),
        Err(ShareDiffError::InvalidQuantity {
            actual,
            max,
            ..
        }) if actual == u32::from(over) && max == MAX_CARD_QUANTITY
    ));

    let zero_entry = [SimpleDeckEntry {
        section: DeckSection::Main,
        card_name: "Island".to_owned(),
        quantity: 0,
    }];
    let over_entry = [SimpleDeckEntry {
        section: DeckSection::Main,
        card_name: "Island".to_owned(),
        quantity: over,
    }];
    assert_eq!(
        compute_symmetric_deck_diff(&zero_entry, &[]),
        Err(DiffExportError::InvalidQuantity { qty: 0 })
    );
    assert_eq!(
        compute_symmetric_deck_diff(&over_entry, &[]),
        Err(DiffExportError::InvalidQuantity { qty: over })
    );
    assert_eq!(
        format_bounded_deck_export(DeckExportTarget::Arena, &over_entry, MAX_EXPORT_LINES),
        Err(DiffExportError::InvalidQuantity { qty: over })
    );

    // 3-digit quantity + maximum sanitized card name stays within MAX_EXPORT_LINE_BYTES.
    let long_name = "A".repeat(MAX_EXPORT_LINE_BYTES);
    let long_entry = [SimpleDeckEntry {
        section: DeckSection::Main,
        card_name: long_name,
        quantity: MAX_EXPORT_CARD_QTY,
    }];
    let exported =
        format_bounded_deck_export(DeckExportTarget::Arena, &long_entry, MAX_EXPORT_LINES)
            .expect("max-length 250-copy line");
    assert!(
        exported
            .lines()
            .all(|line| line.len() <= MAX_EXPORT_LINE_BYTES)
    );
}
