//! G147.3 E2E verification for `ef-mtg-cards` expanded Commander staple pack.
//!
//! Covers:
//! - Preserved 16-card `evergreen_staples()` legacy contract
//! - Additive 52-card `expanded_commander_staple_pack()` audit integrity
//! - Full coverage of ramp rocks, spot removal, counterspells, board wipes,
//!   enchantments, utility lands, and all 12 combat keywords
//! - Order-independent digest determinism and pure-ASCII metadata

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_cards::{
    CardType, audit_evergreen_staples_catalog, audit_expanded_commander_staples_catalog,
    catalog_order_independent_digest, evergreen_staples, expanded_commander_staple_pack,
};

#[test]
fn expanded_commander_staple_pack_passes_audit_and_preserves_legacy_16() {
    let legacy = evergreen_staples();
    assert_eq!(legacy.len(), 16);
    let legacy_report = audit_evergreen_staples_catalog().expect("legacy audit passes");
    assert_eq!(legacy_report.card_count, 16);

    let expanded = expanded_commander_staple_pack();
    assert_eq!(expanded.len(), 52);

    let report = audit_expanded_commander_staples_catalog().expect("expanded audit passes");
    assert_eq!(report.card_count, 52);
    assert_eq!(report.basic_land_count, 5);
    assert_eq!(report.order_independent_digest.len(), 16);

    let mut cards: Vec<_> = expanded.all().cloned().collect();
    let d1 = catalog_order_independent_digest(&cards);
    cards.reverse();
    let d2 = catalog_order_independent_digest(&cards);
    assert_eq!(d1, d2);
    assert_eq!(d1, report.order_independent_digest);
}

#[test]
fn expanded_staple_pack_covers_all_requested_categories_and_12_combat_keywords() {
    let expanded = expanded_commander_staple_pack();
    let mut keywords = BTreeSet::new();
    let mut artifacts = 0usize;
    let mut instants = 0usize;
    let mut sorceries = 0usize;
    let mut enchantments = 0usize;
    let mut nonbasic_lands = 0usize;

    for card in expanded.all() {
        assert!(card.name.is_ascii(), "non-ASCII name: {}", card.name);
        assert!(
            card.oracle_text.is_ascii(),
            "non-ASCII oracle text on {}",
            card.name
        );
        for kw in &card.keywords {
            keywords.insert(kw.as_str());
        }
        if card.type_line.types.contains(&CardType::Artifact) {
            artifacts += 1;
        }
        if card.type_line.types.contains(&CardType::Instant) {
            instants += 1;
        }
        if card.type_line.types.contains(&CardType::Sorcery) {
            sorceries += 1;
        }
        if card.type_line.types.contains(&CardType::Enchantment) {
            enchantments += 1;
        }
        if card.type_line.is_land() && !card.type_line.is_basic_land() {
            nonbasic_lands += 1;
        }
    }

    assert!(artifacts >= 7, "expected >= 7 mana rocks, got {artifacts}");
    assert!(instants >= 11, "expected >= 11 instants, got {instants}");
    assert!(sorceries >= 4, "expected >= 4 sorceries, got {sorceries}");
    assert!(
        enchantments >= 5,
        "expected >= 5 enchantments, got {enchantments}"
    );
    assert!(
        nonbasic_lands >= 5,
        "expected >= 5 nonbasic/utility lands, got {nonbasic_lands}"
    );

    let required_keywords = [
        "Flying",
        "First Strike",
        "Double Strike",
        "Trample",
        "Deathtouch",
        "Lifelink",
        "Vigilance",
        "Menace",
        "Haste",
        "Reach",
        "Hexproof",
        "Ward",
    ];
    for kw in required_keywords {
        assert!(
            keywords.contains(kw),
            "missing required combat keyword `{kw}` in expanded staple pack"
        );
    }
}
