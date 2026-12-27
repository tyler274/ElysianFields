//! Integration tests for offline Commander deck harvesting across all 4 upstream formats.

use ef_commander_deck_harvester::{
    ARCHIDEKT_DECK_FIXTURE, EDHREC_AVG_DECK_FIXTURE, HarvestSource, HarvestedCardEntry,
    HarvestedCardRole, HarvestedCommanderDeck, HarvesterError, MOXFIELD_V2_FIXTURE,
    MOXFIELD_V3_PARTNER_FIXTURE, SPELLBOOK_COMBOS_FIXTURE, format_color_identity,
    is_singleton_exempt, link_combos_to_deck, parse_archidekt_deck_json, parse_color_identity_str,
    parse_edhrec_average_deck_json, parse_moxfield_deck_json, parse_spellbook_variants_json,
    run_deck_harvester_showcase, run_deck_harvester_showcase_json,
};
use ef_mtg_cards::evergreen_staples;
use ef_mtg_catalog_scale::CANONICAL_AUDIT_CARD_COUNT;
use ef_mtg_deckbuilder::COMMANDER_EXACT_TOTAL;

#[test]
fn moxfield_v2_parses_single_commander_and_sums_to_100() {
    let deck = parse_moxfield_deck_json(MOXFIELD_V2_FIXTURE).expect("valid moxfield v2");
    assert_eq!(deck.source_site, HarvestSource::Moxfield);
    assert_eq!(deck.source_id, "mox-v2-kinnan-001");
    assert_eq!(deck.commander_names, vec!["Kinnan, Bonder Prodigy"]);
    assert!(deck.partner_names.is_empty());
    assert_eq!(format_color_identity(&deck.color_identity), "UG");
    assert_eq!(deck.bracket_or_power.as_deref(), Some("bracket_4"));
    assert_eq!(deck.total_cards(), COMMANDER_EXACT_TOTAL);
    assert_eq!(deck.provenance_sha.len(), 64);
    assert_eq!(deck.staple_overlap_count(&evergreen_staples()), 10);
}

#[test]
fn moxfield_v3_parses_partner_commanders_and_unions_color_identity() {
    let deck = parse_moxfield_deck_json(MOXFIELD_V3_PARTNER_FIXTURE).expect("valid moxfield v3");
    assert_eq!(deck.source_site, HarvestSource::Moxfield);
    assert_eq!(deck.source_id, "mox-v3-tymna-thrasios");
    assert_eq!(deck.commander_names.len(), 1);
    assert_eq!(deck.partner_names.len(), 1);
    assert_eq!(deck.commander_card_count(), 2);
    assert_eq!(format_color_identity(&deck.color_identity), "WUBG");
    assert_eq!(deck.bracket_or_power.as_deref(), Some("bracket_5"));
    assert_eq!(deck.total_cards(), COMMANDER_EXACT_TOTAL);
}

#[test]
fn archidekt_parses_deck_and_ignores_maybeboard_and_sideboard() {
    let deck = parse_archidekt_deck_json(ARCHIDEKT_DECK_FIXTURE).expect("valid archidekt");
    assert_eq!(deck.source_site, HarvestSource::Archidekt);
    assert_eq!(deck.source_id, "9042107");
    assert_eq!(deck.commander_names, vec!["Teysa Karlov"]);
    assert_eq!(format_color_identity(&deck.color_identity), "WB");
    assert_eq!(deck.bracket_or_power.as_deref(), Some("bracket_3"));
    assert_eq!(deck.total_cards(), COMMANDER_EXACT_TOTAL);
    assert!(!deck.contains_card("Lightning Bolt"));
    assert!(!deck.contains_card("Counterspell"));
}

#[test]
fn edhrec_cardlists_parses_average_deck_with_snow_covered_basics() {
    let deck = parse_edhrec_average_deck_json(EDHREC_AVG_DECK_FIXTURE).expect("valid edhrec");
    assert_eq!(deck.source_site, HarvestSource::Edhrec);
    assert_eq!(deck.source_id, "talrand-sky-summoner");
    assert_eq!(deck.commander_names, vec!["Talrand, Sky Summoner"]);
    assert_eq!(format_color_identity(&deck.color_identity), "U");
    assert_eq!(deck.total_cards(), COMMANDER_EXACT_TOTAL);
    assert!(deck.contains_card("Snow-Covered Island"));
}

#[test]
fn edhrec_plain_text_deck_lines_delegate_to_deckbuilder() {
    let json = r#"{
      "header": "Krenko Mob Boss Avg",
      "commanders": [{ "name": "Krenko, Mob Boss", "color_identity": ["R"] }],
      "deck": ["1 Sol Ring", "98 Mountain"]
    }"#;
    let deck = parse_edhrec_average_deck_json(json).expect("valid edhrec text deck");
    assert_eq!(deck.total_cards(), COMMANDER_EXACT_TOTAL);
    assert!(deck.contains_card("Sol Ring"));
    assert!(deck.contains_card("Mountain"));
}

#[test]
fn spellbook_parses_paginated_variants_and_single_object() {
    let variants = parse_spellbook_variants_json(SPELLBOOK_COMBOS_FIXTURE).expect("valid combos");
    assert_eq!(variants.len(), 5);
    assert_eq!(variants[0].id, "1001");
    assert_eq!(format_color_identity(&variants[0].identity), "UG");
    assert_eq!(variants[0].result_tags, vec!["Infinite colorless mana"]);

    let single = r#"{
      "id": 4242,
      "identity": "BW",
      "uses": [{ "card": "Exquisite Blood" }, { "card": "Sanguine Bond" }],
      "produces": ["Infinite lifegain", "Infinite lifeloss"]
    }"#;
    let parsed_single = parse_spellbook_variants_json(single).expect("valid single combo");
    assert_eq!(parsed_single.len(), 1);
    assert_eq!(parsed_single[0].id, "4242");
    assert_eq!(format_color_identity(&parsed_single[0].identity), "WB");
}

#[test]
fn combo_linker_matches_each_deck_and_skips_off_color_combos() {
    let variants = parse_spellbook_variants_json(SPELLBOOK_COMBOS_FIXTURE).expect("combos");

    let mut mox_v2 = parse_moxfield_deck_json(MOXFIELD_V2_FIXTURE).expect("mox v2");
    let v2_links = link_combos_to_deck(&mut mox_v2, &variants);
    assert_eq!(v2_links.len(), 1);
    assert_eq!(v2_links[0].variant_id, "1001");
    assert!(
        mox_v2
            .combo_tags
            .contains(&"Infinite colorless mana".to_owned())
    );
    assert!(mox_v2.combo_tags.contains(&"spellbook:1001".to_owned()));

    let mut mox_v3 = parse_moxfield_deck_json(MOXFIELD_V3_PARTNER_FIXTURE).expect("mox v3");
    let v3_links = link_combos_to_deck(&mut mox_v3, &variants);
    assert_eq!(v3_links.len(), 1);
    assert_eq!(v3_links[0].variant_id, "1002");

    let mut arch = parse_archidekt_deck_json(ARCHIDEKT_DECK_FIXTURE).expect("archidekt");
    let arch_links = link_combos_to_deck(&mut arch, &variants);
    assert_eq!(arch_links.len(), 1);
    assert_eq!(arch_links[0].variant_id, "1003");

    let mut edhrec = parse_edhrec_average_deck_json(EDHREC_AVG_DECK_FIXTURE).expect("edhrec");
    let edhrec_links = link_combos_to_deck(&mut edhrec, &variants);
    assert_eq!(edhrec_links.len(), 1);
    assert_eq!(edhrec_links[0].variant_id, "1004");
}

#[test]
fn singleton_validation_rejects_duplicate_non_basic_cards() {
    let bad = r#"{
      "id": "dup-test",
      "format": "commander",
      "boards": {
        "commanders": { "cards": { "Talrand": { "quantity": 1, "card": { "name": "Talrand, Sky Summoner", "color_identity": ["U"] } } } },
        "mainboard": {
          "cards": {
            "Sol Ring": { "quantity": 2, "card": { "name": "Sol Ring", "color_identity": [] } },
            "Island": { "quantity": 97, "card": { "name": "Island", "color_identity": ["U"] } }
          }
        }
      }
    }"#;
    let err = parse_moxfield_deck_json(bad).expect_err("duplicate Sol Ring must fail");
    assert!(matches!(
        err,
        HarvesterError::SingletonViolation {
            actual_copies: 2,
            ..
        }
    ));
}

#[test]
fn unlimited_copy_cards_are_exempt_from_singleton_limit() {
    assert!(is_singleton_exempt("Relentless Rats"));
    assert!(is_singleton_exempt("Shadowborn Apostle"));
    assert!(is_singleton_exempt("Slime Against Humanity"));
    assert!(is_singleton_exempt("Snow-Covered Swamp"));
    assert!(!is_singleton_exempt("Sol Ring"));

    let deck = HarvestedCommanderDeck {
        source_site: HarvestSource::Moxfield,
        source_id: "rat-colony-test".to_owned(),
        deck_name: Some("Rats".to_owned()),
        commander_names: vec!["Marrow-Gnawer".to_owned()],
        partner_names: Vec::new(),
        color_identity: vec!["B".to_owned()],
        bracket_or_power: None,
        cards: vec![
            HarvestedCardEntry {
                name: "Marrow-Gnawer".to_owned(),
                quantity: 1,
                role: HarvestedCardRole::Commander,
                color_identity: vec!["B".to_owned()],
                set_code: None,
                collector_number: None,
                oracle_id: None,
                type_hint: None,
            },
            HarvestedCardEntry {
                name: "Rat Colony".to_owned(),
                quantity: 60,
                role: HarvestedCardRole::Mainboard,
                color_identity: vec!["B".to_owned()],
                set_code: None,
                collector_number: None,
                oracle_id: None,
                type_hint: None,
            },
            HarvestedCardEntry {
                name: "Swamp".to_owned(),
                quantity: 39,
                role: HarvestedCardRole::Mainboard,
                color_identity: vec!["B".to_owned()],
                set_code: None,
                collector_number: None,
                oracle_id: None,
                type_hint: None,
            },
        ],
        combo_tags: Vec::new(),
        provenance_sha: "0".repeat(64),
    };
    deck.validate()
        .expect("Rat Colony and Swamp are singleton-exempt");
}

#[test]
fn deck_size_validation_rejects_99_and_101_card_decks() {
    let under = r#"{
      "id": "size-99",
      "boards": {
        "commanders": { "cards": { "Talrand": { "quantity": 1, "card": { "name": "Talrand, Sky Summoner", "color_identity": ["U"] } } } },
        "mainboard": { "cards": { "Island": { "quantity": 98, "card": { "name": "Island", "color_identity": ["U"] } } } }
      }
    }"#;
    let err = parse_moxfield_deck_json(under).expect_err("99 cards must fail");
    assert!(matches!(
        err,
        HarvesterError::InvalidDeckSize {
            expected: 100,
            actual: 99,
            ..
        }
    ));

    let over = r#"{
      "id": "size-101",
      "boards": {
        "commanders": { "cards": { "Talrand": { "quantity": 1, "card": { "name": "Talrand, Sky Summoner", "color_identity": ["U"] } } } },
        "mainboard": { "cards": { "Island": { "quantity": 100, "card": { "name": "Island", "color_identity": ["U"] } } } }
      }
    }"#;
    let err2 = parse_moxfield_deck_json(over).expect_err("101 cards must fail");
    assert!(matches!(
        err2,
        HarvesterError::InvalidDeckSize {
            expected: 100,
            actual: 101,
            ..
        }
    ));
}

#[test]
fn color_identity_check_fails_closed_on_off_color_card() {
    let off_color = r#"{
      "id": 77,
      "deckFormat": 3,
      "cards": [
        { "quantity": 1, "categories": ["Commander"], "card": { "oracleCard": { "name": "Talrand, Sky Summoner", "colorIdentity": ["U"] } } },
        { "quantity": 1, "categories": ["Removal"], "card": { "oracleCard": { "name": "Lightning Bolt", "colorIdentity": ["R"] } } },
        { "quantity": 98, "categories": ["Land"], "card": { "oracleCard": { "name": "Island", "colorIdentity": ["U"] } } }
      ]
    }"#;
    let err = parse_archidekt_deck_json(off_color).expect_err("off-color card must fail");
    assert!(matches!(
        err,
        HarvesterError::ColorIdentityViolation {
            card_identity,
            commander_identity,
            ..
        } if card_identity == "R" && commander_identity == "U"
    ));
}

#[test]
fn rejects_missing_commander_and_too_many_commanders() {
    let no_cmd = r#"{
      "id": "no-cmd",
      "boards": {
        "mainboard": { "cards": { "Island": { "quantity": 100, "card": { "name": "Island", "color_identity": ["U"] } } } }
      }
    }"#;
    assert!(matches!(
        parse_moxfield_deck_json(no_cmd),
        Err(HarvesterError::MissingCommander { .. })
    ));

    let three_cmds = r#"{
      "id": "three-cmds",
      "boards": {
        "commanders": {
          "cards": {
            "A": { "quantity": 1, "card": { "name": "Cmd A", "color_identity": ["W"] } },
            "B": { "quantity": 1, "card": { "name": "Cmd B", "color_identity": ["U"] } },
            "C": { "quantity": 1, "card": { "name": "Cmd C", "color_identity": ["B"] } }
          }
        },
        "mainboard": { "cards": { "Island": { "quantity": 97, "card": { "name": "Island", "color_identity": ["U"] } } } }
      }
    }"#;
    assert!(matches!(
        parse_moxfield_deck_json(three_cmds),
        Err(HarvesterError::TooManyCommanders { actual: 3, .. })
    ));
}

#[test]
fn malformed_json_and_wrong_formats_fail_closed() {
    assert!(matches!(
        parse_moxfield_deck_json("{not json"),
        Err(HarvesterError::Json { .. })
    ));
    assert!(matches!(
        parse_archidekt_deck_json(r#"{"id": 12, "deckFormat": 1, "cards": []}"#),
        Err(HarvesterError::MalformedPayload { .. })
    ));
    assert!(matches!(
        parse_edhrec_average_deck_json(r#"{"header": "empty"}"#),
        Err(HarvesterError::MalformedPayload { .. })
    ));
    assert!(matches!(
        parse_spellbook_variants_json(r#"{"results": []}"#),
        Err(HarvesterError::MalformedPayload { .. })
    ));
}

#[test]
fn invalid_color_symbol_and_zero_quantity_fail_closed() {
    assert!(matches!(
        parse_color_identity_str("test", "WXZ"),
        Err(HarvesterError::InvalidColorSymbol { .. })
    ));
    let zero_qty = r#"{
      "id": "zero-q",
      "boards": {
        "commanders": { "cards": { "Talrand": { "quantity": 1, "card": { "name": "Talrand, Sky Summoner", "color_identity": ["U"] } } } },
        "mainboard": { "cards": { "Sol Ring": { "quantity": 0, "card": { "name": "Sol Ring", "color_identity": [] } } } }
      }
    }"#;
    assert!(matches!(
        parse_moxfield_deck_json(zero_qty),
        Err(HarvesterError::InvalidQuantity { quantity: 0, .. })
    ));
}

#[test]
fn bridges_to_deckbuilder_deck_list_losslessly() {
    let harvested = parse_moxfield_deck_json(MOXFIELD_V3_PARTNER_FIXTURE).expect("valid");
    let deck_list = harvested.to_deck_list();
    assert_eq!(deck_list.commander_count(), 2);
    assert_eq!(deck_list.mainboard_count(), 98);
    assert_eq!(
        deck_list.name.as_deref(),
        Some("Tymna Thrasios Partner Control (Offline Fixture)")
    );
}

#[test]
fn showcase_report_and_json_round_trip_cleanly() {
    let report = run_deck_harvester_showcase().expect("showcase succeeds");
    assert_eq!(report.decks_harvested, 4);
    assert_eq!(report.sources_covered, 4);
    assert_eq!(report.spellbook_variants_loaded, 5);
    assert_eq!(report.total_combos_linked, 4);
    assert_eq!(report.total_cards_bridged, 400);
    assert_eq!(
        report.catalog_scale_target_cards,
        CANONICAL_AUDIT_CARD_COUNT
    );
    assert_eq!(report.evergreen_staple_count, 16);
    assert_eq!(report.report_provenance_sha.len(), 64);

    let json = run_deck_harvester_showcase_json().expect("showcase json succeeds");
    let decoded: serde_json::Value = serde_json::from_str(&json).expect("valid json");
    assert_eq!(decoded["decks_harvested"], 4);
    assert_eq!(decoded["total_combos_linked"], 4);
    assert_eq!(decoded["total_cards_bridged"], 400);
}

#[test]
fn bundled_fixtures_and_showcase_snapshot_are_deterministic_and_ascii_only() {
    for (name, fixture) in [
        ("MOXFIELD_V2_FIXTURE", MOXFIELD_V2_FIXTURE),
        ("MOXFIELD_V3_PARTNER_FIXTURE", MOXFIELD_V3_PARTNER_FIXTURE),
        ("ARCHIDEKT_DECK_FIXTURE", ARCHIDEKT_DECK_FIXTURE),
        ("EDHREC_AVG_DECK_FIXTURE", EDHREC_AVG_DECK_FIXTURE),
        ("SPELLBOOK_COMBOS_FIXTURE", SPELLBOOK_COMBOS_FIXTURE),
    ] {
        assert!(fixture.is_ascii(), "{name} must contain ASCII only");
    }

    let first_json = run_deck_harvester_showcase_json().expect("first showcase json");
    let second_json = run_deck_harvester_showcase_json().expect("second showcase json");
    assert_eq!(first_json, second_json);
    assert!(
        first_json.is_ascii(),
        "showcase report JSON must be ASCII-only"
    );

    let first_report = run_deck_harvester_showcase().expect("first report");
    let second_report = run_deck_harvester_showcase().expect("second report");
    assert_eq!(
        first_report.report_provenance_sha,
        second_report.report_provenance_sha
    );
}

#[test]
fn ascii_display_helpers_preserve_canonical_lookup_and_error_text() {
    let raw_unicode = r#"{
      "id": "unicode-deck-01",
      "name": "Dan Heng \u2014 Imbibitor\u2019s Crew",
      "format": "commander",
      "boards": {
        "commanders": {
          "cards": {
            "Dan Heng": {
              "quantity": 1,
              "card": {
                "name": "Dan Heng \u00B7 Imbibitor Lunae",
                "color_identity": ["U"],
                "type_line": "Legendary Creature \u2014 Dragon"
              }
            }
          }
        },
        "mainboard": {
          "cards": {
            "Island": { "quantity": 99, "card": { "name": "Island", "color_identity": ["U"], "type_line": "Basic Land \u2014 Island" } }
          }
        }
      }
    }"#;
    let deck = parse_moxfield_deck_json(raw_unicode).expect("valid unicode deck");
    // Canonical card name stays intact for lookup/hash compatibility.
    assert_eq!(deck.commander_names[0], "Dan Heng \u{00B7} Imbibitor Lunae");
    assert!(deck.contains_card("Dan Heng \u{00B7} Imbibitor Lunae"));
    assert!(deck.contains_card("Dan Heng | Imbibitor Lunae"));

    let display_title = deck.display_deck_name().expect("deck title present");
    assert!(display_title.is_ascii());
    assert_eq!(display_title, "Dan Heng - Imbibitor's Crew");

    for entry in &deck.cards {
        assert!(entry.display_name().is_ascii());
        if let Some(hint) = entry.display_type_hint() {
            assert!(hint.is_ascii());
        }
    }

    let err = HarvesterError::SingletonViolation {
        source_id: "deck\u{2014}1".to_owned(),
        card_name: "Dan Heng \u{00B7} Imbibitor Lunae".to_owned(),
        actual_copies: 2,
    };
    let msg = err.display_message();
    assert!(msg.is_ascii());
    assert_eq!(
        msg,
        "singleton violation in deck `deck-1`: `Dan Heng | Imbibitor Lunae` has 2 copies"
    );
}
