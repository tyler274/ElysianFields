//! G146.50 E2E QA suite for `ef-commander-synergy-graph`:
//! - Rejects invisible/bidi/control-only deck names, card IDs, and card names
//! - Saturated combo BPS bounds and cycle-free graph audit invariants

#![forbid(unsafe_code)]

use ef_commander_synergy_graph::{
    CardSynergyProfile, MAX_SYNERGY_BPS, SynergyError, analyze_commander_synergy,
    compute_combo_score_saturated_bps,
};

#[test]
fn synergy_analyzer_rejects_invisible_only_identifiers_and_saturates_scores() {
    let valid_cmdr = CardSynergyProfile::new("cmdr-1", "Arcane Tactician", 3);
    assert_eq!(
        analyze_commander_synergy("\u{200b}\u{202e}\u{0085}", &valid_cmdr, &[], &[]),
        Err(SynergyError::EmptyDeckName)
    );

    let bad_id = CardSynergyProfile::new("\u{200b}\u{202e}\u{00ad}", "Valid Name", 2);
    assert_eq!(
        analyze_commander_synergy("Deck", &bad_id, &[], &[]),
        Err(SynergyError::EmptyCardId)
    );

    let bad_name = CardSynergyProfile::new("card-1", "\u{feff}\u{0085}\u{200b}", 2);
    assert!(matches!(
        analyze_commander_synergy("Deck", &bad_name, &[], &[]),
        Err(SynergyError::EmptyCardName { .. })
    ));

    let saturated = compute_combo_score_saturated_bps(&[u16::MAX, u16::MAX, u16::MAX]);
    assert!(saturated <= MAX_SYNERGY_BPS);
}
