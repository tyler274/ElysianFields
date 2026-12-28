//! G146.50 E2E QA suite for `ef-commander-deck-harvester`:
//! - Rejects invisible/bidi/control-only commander and card names in `validate()`
//! - Detects zero-width-split singleton duplicates cleanly

#![forbid(unsafe_code)]

use ef_commander_deck_harvester::{
    HarvestSource, HarvestedCardEntry, HarvestedCardRole, HarvestedCommanderDeck, HarvesterError,
    run_deck_harvester_showcase,
};

fn base_deck(commander: &str, extra_cards: Vec<HarvestedCardEntry>) -> HarvestedCommanderDeck {
    let mut cards = vec![HarvestedCardEntry {
        name: commander.to_owned(),
        quantity: 1,
        role: HarvestedCardRole::Commander,
        color_identity: vec!["U".to_owned()],
        set_code: None,
        collector_number: None,
        oracle_id: None,
        type_hint: None,
    }];
    cards.extend(extra_cards);
    HarvestedCommanderDeck {
        source_site: HarvestSource::Moxfield,
        source_id: "g146-test".to_owned(),
        deck_name: Some("Test".to_owned()),
        commander_names: vec![commander.to_owned()],
        partner_names: Vec::new(),
        color_identity: vec!["U".to_owned()],
        bracket_or_power: None,
        cards,
        combo_tags: Vec::new(),
        provenance_sha: "a".repeat(64),
    }
}

#[test]
fn harvester_rejects_invisible_names_and_zero_width_singleton_bypasses() {
    let invisible_cmdr = base_deck("\u{200b}\u{202e}\u{0085}", Vec::new());
    assert!(matches!(
        invisible_cmdr.validate(),
        Err(HarvesterError::MalformedPayload { .. })
    ));

    let split_dup = base_deck(
        "Arcane Tactician",
        vec![
            HarvestedCardEntry {
                name: "Sol Ring".to_owned(),
                quantity: 1,
                role: HarvestedCardRole::Mainboard,
                color_identity: vec!["C".to_owned()],
                set_code: None,
                collector_number: None,
                oracle_id: None,
                type_hint: None,
            },
            HarvestedCardEntry {
                name: "Sol\u{200b} Ring".to_owned(),
                quantity: 1,
                role: HarvestedCardRole::Mainboard,
                color_identity: vec!["C".to_owned()],
                set_code: None,
                collector_number: None,
                oracle_id: None,
                type_hint: None,
            },
            HarvestedCardEntry {
                name: "Island".to_owned(),
                quantity: 97,
                role: HarvestedCardRole::Mainboard,
                color_identity: vec!["U".to_owned()],
                set_code: None,
                collector_number: None,
                oracle_id: None,
                type_hint: None,
            },
        ],
    );
    assert!(matches!(
        split_dup.validate(),
        Err(HarvesterError::SingletonViolation { .. })
    ));

    let a = run_deck_harvester_showcase().expect("showcase a");
    let b = run_deck_harvester_showcase().expect("showcase b");
    assert_eq!(a, b);
}
