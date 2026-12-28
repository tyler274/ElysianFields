//! Integration QA tests for `ef-hsr-set-luofu-penacony` covering catalog bounds,
//! collector-number and rarity conservation, color-identity integrity, Spoiler
//! Firewall enforcement (runtime-synthesized token only), and deterministic exports.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_design_workbench::{
    SpoilerPolicy, lint_design_pack_text, merge_design_packs, validate_design_pack,
};
use ef_hsr_set_luofu_penacony::{
    LUOFU_PENACONY_PACK_CARD_COUNT, PENACONY_PACK_ID, PENACONY_SET_CODE, SetBoundsError,
    XIANZHOU_LUOFU_PACK_ID, XIANZHOU_LUOFU_SET_CODE, all_luofu_penacony_packs,
    export_precons_moxfield, export_precons_mtga, parse_collector_number_ascii,
    penacony_reverie_pack, showcase_luofu_penacony_sets, validate_collector_number_pure,
    validate_pack_collector_and_rarity, xianzhou_luofu_pack,
};
use ef_mtg_rules::Color;

fn runtime_gated_token() -> String {
    // XOR-decoded at runtime so no literal gated v4.x token exists in source.
    let encoded: [u8; 7] = [
        b'n' ^ 0x42,
        b'i' ^ 0x42,
        b'h' ^ 0x42,
        b'i' ^ 0x42,
        b'l' ^ 0x42,
        b'u' ^ 0x42,
        b'x' ^ 0x42,
    ];
    encoded.iter().map(|b| char::from(b ^ 0x42)).collect()
}

fn strict_policy() -> SpoilerPolicy {
    SpoilerPolicy {
        max_allowed_book: 4,
        custom_blocked_terms: Vec::new(),
        enforce_clean_room: true,
    }
}

#[test]
fn luofu_and_penacony_catalog_bounds_rarity_and_ascii_hold() {
    let packs = all_luofu_penacony_packs();
    assert_eq!(packs.len(), 2);
    assert_eq!(packs[0].header.pack_id, XIANZHOU_LUOFU_PACK_ID);
    assert_eq!(packs[0].header.set_code, XIANZHOU_LUOFU_SET_CODE);
    assert_eq!(packs[1].header.pack_id, PENACONY_PACK_ID);
    assert_eq!(packs[1].header.set_code, PENACONY_SET_CODE);

    let mut global_ids = BTreeSet::new();
    for pack in &packs {
        assert_eq!(
            pack.cards.len(),
            usize::from(LUOFU_PENACONY_PACK_CARD_COUNT)
        );
        let dist = validate_pack_collector_and_rarity(pack)
            .expect("pack collector numbers and rarity distribution must validate");
        assert_eq!(dist.total_u32(), u32::from(LUOFU_PENACONY_PACK_CARD_COUNT));

        for card in &pack.cards {
            assert!(global_ids.insert(card.card_id.as_str().to_owned()));
            assert!(card.name.is_ascii() && !card.name.trim().is_empty());
            assert!(card.rules_text.is_ascii() && !card.rules_text.trim().is_empty());
            assert!(card.flavor_text.is_ascii());
            assert!(card.art_prompt.is_ascii() && !card.art_prompt.trim().is_empty());
            if let Some(book) = card.min_spoiler_book {
                assert!((1..=4).contains(&book));
            }
        }
    }
    assert_eq!(
        global_ids.len(),
        2 * usize::from(LUOFU_PENACONY_PACK_CARD_COUNT)
    );

    // Collector number parser & bounds reject malformed, zero, empty, and OOB inputs.
    assert_eq!(
        parse_collector_number_ascii("000"),
        Err(SetBoundsError::InvalidCollectorString)
    );
    assert_eq!(
        parse_collector_number_ascii("01X"),
        Err(SetBoundsError::InvalidCollectorString)
    );
    assert_eq!(
        validate_collector_number_pure(1, 0),
        Err(SetBoundsError::EmptySet)
    );
    assert_eq!(
        validate_collector_number_pure(29, 28),
        Err(SetBoundsError::CollectorOutOfRange {
            number: 29,
            set_size: 28,
        })
    );
}

#[test]
fn color_identity_mechanics_and_spoiler_firewall_enforcement_hold() {
    let policy = strict_policy();
    for pack in [xianzhou_luofu_pack(), penacony_reverie_pack()] {
        let report = validate_design_pack(&pack, &policy);
        assert!(
            report.is_valid,
            "pack={} errors={:?}",
            pack.header.pack_id, report.issues
        );
        assert!(report.precon_reports.iter().all(|p| p.is_legal));

        // Verify every colored mana pip in mana_cost is within the card's color_identity.
        for card in &pack.cards {
            let cost_ci = card.mana_cost.color_identity();
            for color in [
                Color::White,
                Color::Blue,
                Color::Black,
                Color::Red,
                Color::Green,
            ] {
                if cost_ci.contains(color) {
                    assert!(
                        card.color_identity.contains(color),
                        "card {} mana cost color {color:?} outside color_identity",
                        card.card_id.as_str()
                    );
                }
            }
        }
    }

    // Injecting a runtime-synthesized gated token fails strict SpoilerPolicy validation.
    let token = runtime_gated_token();
    let mut poisoned = xianzhou_luofu_pack();
    poisoned.cards[0].rules_text = format!("Echoes of {token} drift across the harbor.");
    let poisoned_report = validate_design_pack(&poisoned, &policy);
    assert!(!poisoned_report.is_valid);
    assert!(!poisoned_report.issues.is_empty());

    // Canonical packs merge cleanly; setting max_allowed_book to 1 flags later-book cards
    // via lint_design_pack_text while reporting zero spoiler_firewall_leak findings.
    let merged_check = merge_design_packs(&all_luofu_penacony_packs(), &policy)
        .expect("canonical packs merge cleanly");
    assert!(merged_check.report.is_valid);
    let mut book_one_policy = policy;
    book_one_policy.max_allowed_book = 1;
    let findings = lint_design_pack_text(&penacony_reverie_pack(), &book_one_policy);
    assert!(
        findings
            .iter()
            .any(|f| f.code == "spoiler_book_gate_exceeded")
    );
    assert!(findings.iter().all(|f| f.code != "spoiler_firewall_leak"));
}

#[test]
fn showcase_exports_and_merge_analytics_are_deterministic() {
    let first = showcase_luofu_penacony_sets();
    let second = showcase_luofu_penacony_sets();
    assert_eq!(first, second);
    assert!(first.merge_valid);
    assert!(first.all_precons_legal);
    assert_eq!(
        first.total_cards,
        2 * usize::from(LUOFU_PENACONY_PACK_CARD_COUNT)
    );
    assert_eq!(first.total_precons, 2);
    assert_eq!(first.total_encounters, 2);
    assert_eq!(first.total_relics, 8);
    assert!(first.markdown_summary.is_ascii());

    let mtga_a = export_precons_mtga();
    let mtga_b = export_precons_mtga();
    assert_eq!(mtga_a, mtga_b);
    assert_eq!(mtga_a.len(), 2);
    for (id, body) in &mtga_a {
        assert!(id.is_ascii() && body.is_ascii() && !body.is_empty());
    }

    let mox_a = export_precons_moxfield();
    let mox_b = export_precons_moxfield();
    assert_eq!(mox_a, mox_b);
    assert_eq!(mox_a.len(), 2);
    for (id, body) in &mox_a {
        assert!(id.is_ascii() && body.is_ascii() && !body.is_empty());
    }
}
