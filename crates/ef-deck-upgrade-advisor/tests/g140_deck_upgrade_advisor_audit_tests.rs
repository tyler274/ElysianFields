#![forbid(unsafe_code)]

//! Targeted audit regression tests for `ef-deck-upgrade-advisor`.
//!
//! Covers:
//! - `audit_mana_base` saturates duplicate/extreme `quantity` counters without
//!   `u32` overflow panics.
//! - `audit_commander_ratios` saturates pillar counts and caps listed card-name
//!   expansion per entry to prevent OOM on extreme quantities.
//! - `evaluate_mana_base_fixing` handles empty and zero-total demand slices cleanly.

use ef_deck_upgrade_advisor::{
    ColorPipDemand, DeckPillar, audit_commander_ratios, audit_mana_base, evaluate_mana_base_fixing,
};
use ef_decklist_import::{DeckEntry, DeckSection, DecklistFormat, ImportedDecklist};

#[test]
fn mana_base_audit_saturates_extreme_quantities_without_overflow() {
    let mut deck = ImportedDecklist::new(DecklistFormat::MtgaText, 100);
    deck.deck_name = Some("Overflow Stress".to_owned());
    deck.push_entry(
        DeckSection::Mainboard,
        DeckEntry::new(u32::MAX - 2, "Plains"),
    );
    deck.push_entry(DeckSection::Mainboard, DeckEntry::new(50, "Plains"));
    deck.push_entry(DeckSection::Mainboard, DeckEntry::new(u32::MAX, "Island"));
    deck.push_entry(
        DeckSection::Mainboard,
        DeckEntry::new(u32::MAX - 1, "Counterspell"),
    );
    deck.push_entry(DeckSection::Mainboard, DeckEntry::new(10, "Counterspell"));

    let report = audit_mana_base(&deck);
    assert_eq!(report.total_colored_source_slots, u32::MAX);
    assert_eq!(report.land_count, u32::MAX);
    assert_eq!(report.total_colored_pips, u32::MAX);
    for b in &report.balances {
        assert!(b.pip_share_bps <= 10_000);
        assert!(b.source_share_bps <= 10_000);
    }
}

#[test]
fn ratio_audit_saturates_counts_and_caps_listed_copies() {
    let mut deck = ImportedDecklist::new(DecklistFormat::MtgaText, 100);
    deck.deck_name = Some("OOM Guard Stress".to_owned());
    deck.push_entry(DeckSection::Mainboard, DeckEntry::new(u32::MAX, "Plains"));
    deck.push_entry(DeckSection::Mainboard, DeckEntry::new(100, "Plains"));
    deck.push_entry(DeckSection::Mainboard, DeckEntry::new(u32::MAX, "Sol Ring"));
    deck.push_entry(DeckSection::Mainboard, DeckEntry::new(50, "Sol Ring"));

    let report = audit_commander_ratios(&deck);
    let lands = report
        .pillars
        .iter()
        .find(|p| p.pillar == DeckPillar::Lands)
        .expect("lands pillar exists");
    assert_eq!(lands.count, u32::MAX);
    assert_eq!(lands.cards.len(), 356);

    let ramp = report
        .pillars
        .iter()
        .find(|p| p.pillar == DeckPillar::Ramp)
        .expect("ramp pillar exists");
    assert_eq!(ramp.count, u32::MAX);
    assert_eq!(ramp.cards.len(), 306);
}

#[test]
fn mana_base_fixing_handles_empty_and_zero_totals() {
    let empty = evaluate_mana_base_fixing(&[]);
    assert_eq!(empty.deficit_color_count, 0);
    assert_eq!(empty.balance_score_bps, 10_000);

    let zeroes = evaluate_mana_base_fixing(&[
        ColorPipDemand {
            color: 'W',
            pip_count: 0,
            source_count: 0,
        },
        ColorPipDemand {
            color: 'U',
            pip_count: 0,
            source_count: 0,
        },
    ]);
    assert_eq!(zeroes.deficit_color_count, 0);
    assert_eq!(zeroes.balance_score_bps, 10_000);
}
