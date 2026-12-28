//! Integration QA tests for `ef-hsr-planar-expansion` covering catalog bounds,
//! Path/ornament tagging, Spoiler Firewall gating (with runtime-synthesized test
//! token), and order-independent deterministic digests.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_hsr_planar_expansion::{
    CARDS_PER_EXPANSION_SET, ExpansionError, ExpansionSetCode, MAX_BOUNDED_BOOK_GATE,
    MAX_BOUNDED_MANA_VALUE, MAX_ORNAMENT_STAT_ABS, MIN_BOUNDED_BOOK_GATE, PlanarIntegrityViolation,
    PlanarOrnamentEntry, TOTAL_EXPANSION_CARDS, WUBRG_BIT_G, WUBRG_BIT_R, WUBRG_BIT_U, WUBRG_BIT_W,
    analyze_expansion_balance, audit_planar_expansion_catalog, audit_planar_ornaments,
    build_expansion_metadata, build_hsr_planar_expansion, cards_for_set,
    color_identity_code_to_mask, filter_cards_for_book, is_bounded_card_stats, is_valid_wubrg_mask,
    scrub_planar_text, validate_expansion_against_base,
};

fn runtime_gated_token() -> String {
    // Synthesized at runtime via XOR mask so no literal gated token appears in source.
    let encoded: [u8; 7] = [
        b'n' ^ 0x3A,
        b'i' ^ 0x3A,
        b'h' ^ 0x3A,
        b'i' ^ 0x3A,
        b'l' ^ 0x3A,
        b'u' ^ 0x3A,
        b'x' ^ 0x3A,
    ];
    encoded.iter().map(|b| char::from(b ^ 0x3A)).collect()
}

#[test]
fn planar_catalog_bounds_set_counts_and_path_tagging_hold() {
    let cards = build_hsr_planar_expansion();
    assert_eq!(cards.len(), TOTAL_EXPANSION_CARDS);
    assert_eq!(TOTAL_EXPANSION_CARDS, 60);

    for set_code in ExpansionSetCode::ALL {
        let subset = cards_for_set(set_code);
        assert_eq!(subset.len(), CARDS_PER_EXPANSION_SET);
        for card in &subset {
            assert_eq!(card.set_code, set_code);
            assert!(card.card_id.is_ascii());
            assert!(card.name.is_ascii() && !card.name.trim().is_empty());
            assert!(card.rules_text.is_ascii() && !card.rules_text.trim().is_empty());
            assert!(
                (MIN_BOUNDED_BOOK_GATE..=MAX_BOUNDED_BOOK_GATE).contains(&card.spoiler_book_gate)
            );
        }
    }

    let meta = build_expansion_metadata(&cards);
    assert_eq!(meta.len(), TOTAL_EXPANSION_CARDS);
    let mut ids = BTreeSet::new();
    for entry in &meta {
        assert!(ids.insert(entry.card_id.clone()));
        assert!(!entry.path_tag.trim().is_empty() && entry.path_tag.is_ascii());
        assert!(entry.mana_value <= MAX_BOUNDED_MANA_VALUE);
        let mask = color_identity_code_to_mask(&entry.color_identity).expect("valid wubrg code");
        assert!(is_valid_wubrg_mask(mask));
        assert!(is_bounded_card_stats(
            entry.mana_value,
            entry.spoiler_book_gate,
            mask
        ));
    }

    let audit = validate_expansion_against_base(&cards, MAX_BOUNDED_BOOK_GATE)
        .expect("canonical expansion validates cleanly");
    assert_eq!(audit.expansion_card_count, 60);
    assert_eq!(audit.base_catalog_card_count, 356);
    assert_eq!(audit.combined_unique_card_count, 416);
    assert_eq!(audit.duplicate_id_count, 0);
    assert!(audit.spoiler_firewall_clean);
    assert!(audit.all_oracle_compiled_ok);
}

#[test]
fn spoiler_firewall_gates_books_and_rejects_synthesized_breaches() {
    let cards = build_hsr_planar_expansion();

    // Book filter inclusion is monotonically non-decreasing across Books 1..=4.
    let mut prev_count = 0usize;
    for book in MIN_BOUNDED_BOOK_GATE..=MAX_BOUNDED_BOOK_GATE {
        let unlocked = filter_cards_for_book(&cards, book);
        assert!(unlocked.len() >= prev_count);
        assert!(unlocked.iter().all(|c| c.spoiler_book_gate <= book));
        prev_count = unlocked.len();
    }
    assert_eq!(prev_count, TOTAL_EXPANSION_CARDS);

    // Runtime-synthesized gated token is caught by both scrub and base validator.
    let token = runtime_gated_token();
    let sample = format!("Whispered omen of {token} echoes.");
    for book in MIN_BOUNDED_BOOK_GATE..=MAX_BOUNDED_BOOK_GATE {
        let (scrubbed, changed) = scrub_planar_text(&sample, book);
        assert!(changed);
        assert!(!scrubbed.to_ascii_lowercase().contains(&token));
    }

    let mut breached = cards.clone();
    breached[0].rules_text = format!("Draw a card. Do not speak of {token}.");
    assert!(matches!(
        validate_expansion_against_base(&breached, MAX_BOUNDED_BOOK_GATE),
        Err(ExpansionError::SpoilerFirewallBreach { ref card_id, ref field })
            if card_id == &breached[0].card_id && field == "rules_text"
    ));

    // Out-of-bounds spoiler gate and malformed mana cost fail closed.
    let mut bad_gate = cards.clone();
    bad_gate[1].spoiler_book_gate = MAX_BOUNDED_BOOK_GATE + 1;
    assert!(matches!(
        validate_expansion_against_base(&bad_gate, MAX_BOUNDED_BOOK_GATE),
        Err(ExpansionError::InvalidSpoilerGate { gate, .. }) if gate == MAX_BOUNDED_BOOK_GATE + 1
    ));

    let mut bad_mana = cards;
    bad_mana[2].mana_cost = "{INVALID_PIP}".to_owned();
    assert!(matches!(
        validate_expansion_against_base(&bad_mana, MAX_BOUNDED_BOOK_GATE),
        Err(ExpansionError::InvalidManaCost { .. })
    ));
}

#[test]
fn ornament_audit_balance_summary_and_catalog_digest_are_deterministic() {
    let cards = build_hsr_planar_expansion();
    let report_a = audit_planar_expansion_catalog(&cards, MAX_BOUNDED_BOOK_GATE);
    let mut reversed = cards.clone();
    reversed.reverse();
    let report_b = audit_planar_expansion_catalog(&reversed, MAX_BOUNDED_BOOK_GATE);
    assert!(report_a.is_clean);
    assert_eq!(report_a.audit_digest, report_b.audit_digest);
    assert_eq!(report_a.audit_digest_hex, report_b.audit_digest_hex);
    assert_eq!(report_a.audit_digest_hex.len(), 16);

    let base_a = validate_expansion_against_base(&cards, MAX_BOUNDED_BOOK_GATE).expect("a");
    let base_b = validate_expansion_against_base(&cards, MAX_BOUNDED_BOOK_GATE).expect("b");
    assert_eq!(base_a.catalog_hash, base_b.catalog_hash);

    let balance = analyze_expansion_balance(&cards);
    assert_eq!(balance.total_cards, TOTAL_EXPANSION_CARDS);
    assert_eq!(balance.set_counts.len(), ExpansionSetCode::ALL.len());
    assert!(balance.avg_mana_value_x100 > 0);

    // Ornament audit enforces WUBRG mask, uniqueness, and stat bounds.
    let good_a = PlanarOrnamentEntry {
        ornament_id: "orn-101".to_owned(),
        set_code: ExpansionSetCode::Amc,
        label: "Okhema Signet".to_owned(),
        rules_text: "Equipped creature gains +1/+1.".to_owned(),
        color_mask: WUBRG_BIT_W | WUBRG_BIT_G,
        stat_bonus: 1,
        spoiler_book_gate: 3,
    };
    let good_b = PlanarOrnamentEntry {
        ornament_id: "orn-102".to_owned(),
        set_code: ExpansionSetCode::Aec,
        label: "Express Compass".to_owned(),
        rules_text: "Surveil 1.".to_owned(),
        color_mask: WUBRG_BIT_U | WUBRG_BIT_R,
        stat_bonus: 2,
        spoiler_book_gate: 2,
    };
    let orn_a = audit_planar_ornaments(&[good_a.clone(), good_b.clone()], MAX_BOUNDED_BOOK_GATE);
    let orn_b = audit_planar_ornaments(&[good_b, good_a.clone()], MAX_BOUNDED_BOOK_GATE);
    assert!(orn_a.is_clean);
    assert_eq!(orn_a.audit_digest, orn_b.audit_digest);

    let bad_orn = PlanarOrnamentEntry {
        stat_bonus: MAX_ORNAMENT_STAT_ABS + 1,
        color_mask: 0b1000_0000,
        ..good_a
    };
    let bad_report = audit_planar_ornaments(&[bad_orn], MAX_BOUNDED_BOOK_GATE);
    assert!(!bad_report.is_clean);
    assert!(
        bad_report
            .violations
            .iter()
            .any(|v| matches!(v, PlanarIntegrityViolation::InvalidColorIdentity { .. }))
    );
    assert!(
        bad_report
            .violations
            .iter()
            .any(|v| matches!(v, PlanarIntegrityViolation::OutOfBoundsStat { .. }))
    );
}
