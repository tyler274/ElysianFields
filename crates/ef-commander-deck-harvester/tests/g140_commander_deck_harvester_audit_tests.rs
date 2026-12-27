#![forbid(unsafe_code)]

//! Targeted audit regression tests for harvester payload caps, Spellbook combo
//! quantity enforcement, explicit colorless symbol validation, and traversal-safe
//! canonical deck keys.

use ef_commander_deck_harvester::schema::MAX_HARVESTER_PAYLOAD_BYTES;
use ef_commander_deck_harvester::{
    HarvestSource, HarvesterError, MOXFIELD_V2_FIXTURE, SpellbookCardUse, SpellbookComboVariant,
    canonical_deck_key, link_combos_to_deck, parse_archidekt_deck_json,
    parse_edhrec_average_deck_json, parse_moxfield_deck_json, parse_spellbook_variants_json,
};

#[test]
fn all_four_parsers_reject_oversized_payloads_before_json_deserialization() {
    let oversized = " ".repeat(MAX_HARVESTER_PAYLOAD_BYTES + 1);

    assert!(matches!(
        parse_moxfield_deck_json(&oversized),
        Err(HarvesterError::MalformedPayload {
            source_site: "moxfield",
            ..
        })
    ));
    assert!(matches!(
        parse_archidekt_deck_json(&oversized),
        Err(HarvesterError::MalformedPayload {
            source_site: "archidekt",
            ..
        })
    ));
    assert!(matches!(
        parse_edhrec_average_deck_json(&oversized),
        Err(HarvesterError::MalformedPayload {
            source_site: "edhrec",
            ..
        })
    ));
    assert!(matches!(
        parse_spellbook_variants_json(&oversized),
        Err(HarvesterError::MalformedPayload {
            source_site: "commander_spellbook",
            ..
        })
    ));
}

#[test]
fn spellbook_linker_enforces_required_card_quantity() {
    let mut deck = parse_moxfield_deck_json(MOXFIELD_V2_FIXTURE).expect("valid fixture deck");

    let needs_two_sol_rings = SpellbookComboVariant {
        id: "qty-2-sol".to_owned(),
        identity: Vec::new(),
        uses: vec![SpellbookCardUse {
            card_name: "Sol Ring".to_owned(),
            quantity: 2,
            zone_locations: vec!["B".to_owned()],
        }],
        prerequisites: Vec::new(),
        result_tags: vec!["Should not match".to_owned()],
        bracket_tag: None,
        mana_needed: None,
        popularity: None,
        provenance_sha: "0".repeat(64),
    };
    let needs_two_islands = SpellbookComboVariant {
        id: "qty-2-island".to_owned(),
        identity: vec!["U".to_owned()],
        uses: vec![SpellbookCardUse {
            card_name: "Island".to_owned(),
            quantity: 2,
            zone_locations: vec!["B".to_owned()],
        }],
        prerequisites: Vec::new(),
        result_tags: vec!["Matches basics".to_owned()],
        bracket_tag: None,
        mana_needed: None,
        popularity: None,
        provenance_sha: "0".repeat(64),
    };

    let linked = link_combos_to_deck(&mut deck, &[needs_two_sol_rings, needs_two_islands]);
    assert_eq!(linked.len(), 1);
    assert_eq!(linked[0].variant_id, "qty-2-island");
}

#[test]
fn validate_accepts_explicit_colorless_symbol_on_card_entry() {
    let mut deck = parse_moxfield_deck_json(MOXFIELD_V2_FIXTURE).expect("valid fixture deck");
    let sol_ring = deck
        .cards
        .iter_mut()
        .find(|c| c.name == "Sol Ring")
        .expect("Sol Ring present");
    sol_ring.color_identity = vec!["C".to_owned()];

    assert!(deck.validate().is_ok());
}

#[test]
fn canonical_deck_key_rejects_parent_traversal() {
    assert_eq!(canonical_deck_key(HarvestSource::Moxfield, "../etc"), None);
    assert_eq!(
        canonical_deck_key(HarvestSource::Archidekt, "deck..1"),
        None
    );
    assert_eq!(
        canonical_deck_key(HarvestSource::Moxfield, "valid-deck_1"),
        Some("moxfield:valid-deck_1".to_owned())
    );
}
