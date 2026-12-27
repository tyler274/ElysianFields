//! QA integration tests for `ef-commander-deck-harvester` verifying offline-only
//! decklist harvest parsing bounds, duplicate/malformed entry rejection,
//! Commander legality checks, and deterministic provenance digests.
#![forbid(unsafe_code)]

use ef_commander_deck_harvester::{
    ARCHIDEKT_DECK_FIXTURE, CandidateKind, DEFAULT_HARVESTER_BATCH_QUOTA, EDHREC_AVG_DECK_FIXTURE,
    HarvestSource, HarvestedCardEntry, HarvestedCardRole, HarvestedCommanderDeck,
    HarvesterBatchGuard, HarvesterBoundsError, HarvesterDisposition, HarvesterError,
    HarvesterStepState, MAX_HARVESTER_BATCH_QUOTA, MAX_RATE_BUCKET_CAPACITY,
    MIN_HARVESTER_BATCH_QUOTA, MOXFIELD_V2_FIXTURE, MOXFIELD_V3_PARTNER_FIXTURE, RateLimitBucket,
    SPELLBOOK_COMBOS_FIXTURE, canonical_deck_key, clamp_batch_quota_pure,
    clamp_bucket_capacity_pure, link_combos_to_deck, normalize_color_identity,
    parse_archidekt_deck_json, parse_edhrec_average_deck_json, parse_moxfield_deck_json,
    parse_spellbook_variants_json, run_deck_harvester_showcase, run_deck_harvester_showcase_json,
    try_step_harvester_pure,
};

#[test]
fn offline_batch_bounds_key_validation_and_token_conservation() {
    assert_eq!(clamp_batch_quota_pure(0), MIN_HARVESTER_BATCH_QUOTA);
    assert_eq!(
        clamp_batch_quota_pure(DEFAULT_HARVESTER_BATCH_QUOTA),
        DEFAULT_HARVESTER_BATCH_QUOTA
    );
    assert_eq!(clamp_batch_quota_pure(u32::MAX), MAX_HARVESTER_BATCH_QUOTA);
    assert_eq!(clamp_bucket_capacity_pure(0), 1);
    assert_eq!(
        clamp_bucket_capacity_pure(u32::MAX),
        MAX_RATE_BUCKET_CAPACITY
    );

    // Invalid keys: empty, whitespace, control, colon, backslash, non-ASCII.
    for bad_id in [
        "",
        "   ",
        "bad key",
        "bad\tkey",
        "bad\nkey",
        "bad:key",
        r"bad\key",
        "deck-\u{00e9}",
    ] {
        assert_eq!(
            canonical_deck_key(HarvestSource::Moxfield, bad_id),
            None,
            "expected invalid key rejection for {bad_id:?}"
        );
    }

    // Same raw ID from distinct sources yields distinct canonical keys.
    let mox_key = canonical_deck_key(HarvestSource::Moxfield, "Shared-01");
    let arch_key = canonical_deck_key(HarvestSource::Archidekt, "Shared-01");
    assert_ne!(mox_key, arch_key);
    assert_eq!(mox_key.as_deref(), Some("moxfield:shared-01"));
    assert_eq!(arch_key.as_deref(), Some("archidekt:shared-01"));

    // Duplicates, invalid keys, and quota rejections must not consume rate tokens.
    let mut guard = HarvesterBatchGuard::new(2, RateLimitBucket::new(2, 2));
    assert_eq!(
        guard.ingest(HarvestSource::Moxfield, "deck-a"),
        Ok(HarvesterDisposition::Accepted)
    );
    assert_eq!(guard.bucket().available(), 1);
    assert_eq!(
        guard.ingest(HarvestSource::Moxfield, "  DECK-A "),
        Ok(HarvesterDisposition::Duplicate)
    );
    assert_eq!(guard.bucket().available(), 1);
    assert_eq!(
        guard.ingest(HarvestSource::Edhrec, "bad:id"),
        Ok(HarvesterDisposition::RejectedInvalidKey)
    );
    assert_eq!(guard.bucket().available(), 1);
    assert_eq!(
        guard.ingest(HarvestSource::Archidekt, "deck-a"),
        Ok(HarvesterDisposition::Accepted)
    );
    assert_eq!(guard.bucket().available(), 0);
    assert_eq!(
        guard.ingest(HarvestSource::Edhrec, "deck-b"),
        Ok(HarvesterDisposition::RejectedQuota)
    );
    assert_eq!(guard.bucket().available(), 0);

    // Rate-limit exhaustion leaves seen_keys untouched until refill.
    let mut rl_guard = HarvesterBatchGuard::new(4, RateLimitBucket::new(1, 0));
    assert_eq!(
        rl_guard.ingest(HarvestSource::Moxfield, "retry-me"),
        Ok(HarvesterDisposition::RejectedRateLimit)
    );
    assert_eq!(rl_guard.seen_count(), 0);
    assert_eq!(rl_guard.refill(5), 1);
    assert_eq!(rl_guard.bucket().available(), 1);
    assert_eq!(
        rl_guard.ingest(HarvestSource::Moxfield, "retry-me"),
        Ok(HarvesterDisposition::Accepted)
    );
    assert_eq!(rl_guard.seen_count(), 1);
    assert!(rl_guard.accounting().is_conserved(2));

    // Exhaustion on every counter fails closed without overflowing.
    let base_max = HarvesterStepState {
        quota: 1,
        bucket_capacity: 1,
        bucket_available: 1,
        accounting: ef_commander_deck_harvester::HarvesterAccounting {
            accepted: u32::MAX,
            duplicate: u32::MAX,
            rejected_quota: u32::MAX,
            rejected_rate_limit: u32::MAX,
            rejected_invalid_key: u32::MAX,
        },
    };
    for kind in [
        CandidateKind::InvalidKey,
        CandidateKind::DuplicateKey,
        CandidateKind::UniqueKey,
    ] {
        assert_eq!(
            try_step_harvester_pure(base_max, kind),
            Err(HarvesterBoundsError::CounterOverflow)
        );
    }
}

#[test]
fn malformed_entries_rejected_across_all_four_offline_parsers() {
    // Moxfield: missing deck object, blank id, unsupported non-commander format.
    assert!(matches!(
        parse_moxfield_deck_json(r#"{}"#),
        Err(HarvesterError::MalformedPayload {
            source_site: "moxfield",
            ..
        })
    ));
    assert!(matches!(
        parse_moxfield_deck_json(r#"{"id": "   ", "format": "commander"}"#),
        Err(HarvesterError::MalformedPayload {
            source_site: "moxfield",
            ..
        })
    ));
    assert!(matches!(
        parse_moxfield_deck_json(r#"{"id": "std-1", "format": "standard"}"#),
        Err(HarvesterError::MalformedPayload {
            source_site: "moxfield",
            ..
        })
    ));

    // Archidekt: missing id, excluded custom category, zero quantity.
    assert!(matches!(
        parse_archidekt_deck_json(r#"{"name": "No Id", "deckFormat": 3, "cards": []}"#),
        Err(HarvesterError::MalformedPayload {
            source_site: "archidekt",
            ..
        })
    ));
    let arch_excluded = r#"{
      "id": "custom-excl",
      "deckFormat": 3,
      "categories": [
        { "name": "Cuts", "includedInDeck": false }
      ],
      "cards": [
        { "quantity": 1, "categories": ["Commander", "Maybeboard"], "card": { "oracleCard": { "name": "Talrand, Sky Summoner", "colorIdentity": ["U"] } } },
        { "quantity": 1, "categories": ["Cuts"], "card": { "oracleCard": { "name": "Lightning Bolt", "colorIdentity": ["R"] } } },
        { "quantity": 99, "categories": ["Land"], "card": { "oracleCard": { "name": "Island", "colorIdentity": ["U"] } } }
      ]
    }"#;
    let parsed_arch =
        parse_archidekt_deck_json(arch_excluded).expect("custom excluded category ignored");
    assert_eq!(parsed_arch.total_cards(), 100);
    assert!(!parsed_arch.contains_card("Lightning Bolt"));
    assert!(parsed_arch.contains_card("Talrand, Sky Summoner"));

    let arch_zero_qty = r#"{
      "id": 99,
      "deckFormat": 3,
      "cards": [
        { "quantity": 1, "categories": ["Commander"], "card": { "oracleCard": { "name": "Talrand, Sky Summoner", "colorIdentity": ["U"] } } },
        { "quantity": 0, "categories": ["Ramp"], "card": { "oracleCard": { "name": "Sol Ring", "colorIdentity": [] } } }
      ]
    }"#;
    assert!(matches!(
        parse_archidekt_deck_json(arch_zero_qty),
        Err(HarvesterError::InvalidQuantity {
            source_site: "archidekt",
            quantity: 0,
            ..
        })
    ));

    // EDHREC: nested json_dict fallback, slugify_name, malformed line, zero quantity.
    let edhrec_nested = r#"{
      "container": {
        "json_dict": {
          "card": { "name": "Krenko, Mob Boss!", "color_identity": ["R"] },
          "cardlists": [
            { "header": "Lands", "cardviews": [{ "name": "Mountain", "quantity": 99, "color_identity": ["R"] }] }
          ]
        }
      }
    }"#;
    let nested_deck =
        parse_edhrec_average_deck_json(edhrec_nested).expect("nested json_dict card parses");
    assert_eq!(nested_deck.source_id, "krenko-mob-boss");
    assert_eq!(nested_deck.total_cards(), 100);

    let edhrec_bad_line = r#"{
      "commanders": [{ "name": "Krenko, Mob Boss", "color_identity": ["R"] }],
      "deck": ["not-a-valid-line"]
    }"#;
    assert!(matches!(
        parse_edhrec_average_deck_json(edhrec_bad_line),
        Err(HarvesterError::DecklistParse {
            source_site: "edhrec",
            ..
        })
    ));

    let edhrec_zero_qty = r#"{
      "commanders": [{ "name": "Krenko, Mob Boss", "color_identity": ["R"] }],
      "cardlists": [{ "cardviews": [{ "name": "Mountain", "quantity": 0 }] }]
    }"#;
    assert!(matches!(
        parse_edhrec_average_deck_json(edhrec_zero_qty),
        Err(HarvesterError::InvalidQuantity {
            source_site: "edhrec",
            quantity: 0,
            ..
        })
    ));

    // Spellbook: missing id, empty uses, empty card name, zero quantity, invalid color.
    for payload in [
        r#"{"id": "  ", "identity": "U", "uses": [{"card": "Island"}]}"#,
        r#"{"id": "s1", "identity": "U", "uses": []}"#,
        r#"{"id": "s2", "identity": "U", "uses": [{"card": "   "}]}"#,
    ] {
        assert!(matches!(
            parse_spellbook_variants_json(payload),
            Err(HarvesterError::MalformedPayload {
                source_site: "commander_spellbook",
                ..
            })
        ));
    }
    assert!(matches!(
        parse_spellbook_variants_json(
            r#"{"id": "s3", "identity": "U", "uses": [{"card": "Island", "quantity": 0}]}"#
        ),
        Err(HarvesterError::InvalidQuantity {
            source_site: "commander_spellbook",
            quantity: 0,
            ..
        })
    ));
    assert!(matches!(
        parse_spellbook_variants_json(
            r#"{"id": "s4", "identity": "Q", "uses": [{"card": "Island"}]}"#
        ),
        Err(HarvesterError::InvalidColorSymbol {
            source_site: "commander_spellbook",
            ..
        })
    ));
}

#[test]
fn commander_legality_enforces_colorless_identity_cross_zone_dup_and_wubrg_order() {
    // Normalization deduplicates, accepts braces/separators, ignores C, and sorts WUBRG.
    let norm = normalize_color_identity(
        "qa",
        &[
            "{G/U}".to_owned(),
            "c, r".to_owned(),
            "w".to_owned(),
            "B".to_owned(),
            "u".to_owned(),
        ],
    )
    .expect("valid symbols");
    assert_eq!(norm, vec!["W", "U", "B", "R", "G"]);

    // Colorless commander rejects any colored pip in mainboard.
    let colorless_deck = HarvestedCommanderDeck {
        source_site: HarvestSource::Moxfield,
        source_id: "colorless-fail".to_owned(),
        deck_name: None,
        commander_names: vec!["Kozilek, the Great Distortion".to_owned()],
        partner_names: Vec::new(),
        color_identity: Vec::new(),
        bracket_or_power: None,
        cards: vec![
            HarvestedCardEntry {
                name: "Kozilek, the Great Distortion".to_owned(),
                quantity: 1,
                role: HarvestedCardRole::Commander,
                color_identity: Vec::new(),
                set_code: None,
                collector_number: None,
                oracle_id: None,
                type_hint: None,
            },
            HarvestedCardEntry {
                name: "Brainstorm".to_owned(),
                quantity: 1,
                role: HarvestedCardRole::Mainboard,
                color_identity: vec!["U".to_owned()],
                set_code: None,
                collector_number: None,
                oracle_id: None,
                type_hint: None,
            },
            HarvestedCardEntry {
                name: "Wastes".to_owned(),
                quantity: 98,
                role: HarvestedCardRole::Mainboard,
                color_identity: Vec::new(),
                set_code: None,
                collector_number: None,
                oracle_id: None,
                type_hint: None,
            },
        ],
        combo_tags: Vec::new(),
        provenance_sha: "0".repeat(64),
    };
    assert!(matches!(
        colorless_deck.validate(),
        Err(HarvesterError::ColorIdentityViolation {
            card_identity,
            commander_identity,
            ..
        }) if card_identity == "U" && commander_identity == "C"
    ));

    // Commander duplicated in mainboard (case/whitespace variant) fails singleton check.
    let cross_zone_dup = HarvestedCommanderDeck {
        source_site: HarvestSource::Moxfield,
        source_id: "cross-zone-dup".to_owned(),
        deck_name: None,
        commander_names: vec!["Talrand, Sky Summoner".to_owned()],
        partner_names: Vec::new(),
        color_identity: vec!["U".to_owned()],
        bracket_or_power: None,
        cards: vec![
            HarvestedCardEntry {
                name: "Talrand, Sky Summoner".to_owned(),
                quantity: 1,
                role: HarvestedCardRole::Commander,
                color_identity: vec!["U".to_owned()],
                set_code: None,
                collector_number: None,
                oracle_id: None,
                type_hint: None,
            },
            HarvestedCardEntry {
                name: "  talrand, sky summoner ".to_owned(),
                quantity: 1,
                role: HarvestedCardRole::Mainboard,
                color_identity: vec!["U".to_owned()],
                set_code: None,
                collector_number: None,
                oracle_id: None,
                type_hint: None,
            },
            HarvestedCardEntry {
                name: "Island".to_owned(),
                quantity: 98,
                role: HarvestedCardRole::Mainboard,
                color_identity: vec!["U".to_owned()],
                set_code: None,
                collector_number: None,
                oracle_id: None,
                type_hint: None,
            },
        ],
        combo_tags: Vec::new(),
        provenance_sha: "0".repeat(64),
    };
    assert!(matches!(
        cross_zone_dup.validate(),
        Err(HarvesterError::SingletonViolation {
            actual_copies: 2,
            ..
        })
    ));

    // Huge quantity saturates safely and still fails exact 100-card size check.
    let huge_qty = HarvestedCommanderDeck {
        source_site: HarvestSource::Moxfield,
        source_id: "huge-basic".to_owned(),
        deck_name: None,
        commander_names: vec!["Talrand, Sky Summoner".to_owned()],
        partner_names: Vec::new(),
        color_identity: vec!["U".to_owned()],
        bracket_or_power: None,
        cards: vec![
            HarvestedCardEntry {
                name: "Talrand, Sky Summoner".to_owned(),
                quantity: 1,
                role: HarvestedCardRole::Commander,
                color_identity: vec!["U".to_owned()],
                set_code: None,
                collector_number: None,
                oracle_id: None,
                type_hint: None,
            },
            HarvestedCardEntry {
                name: "Island".to_owned(),
                quantity: u32::MAX,
                role: HarvestedCardRole::Mainboard,
                color_identity: vec!["U".to_owned()],
                set_code: None,
                collector_number: None,
                oracle_id: None,
                type_hint: None,
            },
        ],
        combo_tags: Vec::new(),
        provenance_sha: "0".repeat(64),
    };
    assert!(matches!(
        huge_qty.validate(),
        Err(HarvesterError::InvalidDeckSize { expected: 100, .. })
    ));

    let valid_base = HarvestedCommanderDeck {
        source_site: HarvestSource::Moxfield,
        source_id: "cmd-parity-base".to_owned(),
        deck_name: None,
        commander_names: vec!["Talrand, Sky Summoner".to_owned()],
        partner_names: Vec::new(),
        color_identity: vec!["U".to_owned()],
        bracket_or_power: None,
        cards: vec![
            HarvestedCardEntry {
                name: "Talrand, Sky Summoner".to_owned(),
                quantity: 1,
                role: HarvestedCardRole::Commander,
                color_identity: vec!["U".to_owned()],
                set_code: None,
                collector_number: None,
                oracle_id: None,
                type_hint: None,
            },
            HarvestedCardEntry {
                name: "Island".to_owned(),
                quantity: 99,
                role: HarvestedCardRole::Mainboard,
                color_identity: vec!["U".to_owned()],
                set_code: None,
                collector_number: None,
                oracle_id: None,
                type_hint: None,
            },
        ],
        combo_tags: Vec::new(),
        provenance_sha: "0".repeat(64),
    };
    assert!(valid_base.validate().is_ok());

    // Blank/whitespace commander name rejected.
    let mut blank_cmd = valid_base.clone();
    blank_cmd.commander_names = vec!["   ".to_owned()];
    assert!(matches!(
        blank_cmd.validate(),
        Err(HarvesterError::MalformedPayload { .. })
    ));

    // Duplicate name across commander_names and partner_names rejected.
    let mut dup_cmd = valid_base.clone();
    dup_cmd.partner_names = vec!["  talrand, sky summoner ".to_owned()];
    assert!(matches!(
        dup_cmd.validate(),
        Err(HarvesterError::SingletonViolation {
            actual_copies: 2,
            ..
        })
    ));

    // Command-zone role entry count mismatch against declared commanders rejected.
    let mut role_mismatch = valid_base.clone();
    role_mismatch.cards[0].role = HarvestedCardRole::Mainboard;
    assert!(matches!(
        role_mismatch.validate(),
        Err(HarvesterError::MalformedPayload { .. })
    ));

    // Blank/whitespace card entry name rejected.
    let mut blank_card = valid_base;
    blank_card.cards[1].name = "\t  ".to_owned();
    assert!(matches!(
        blank_card.validate(),
        Err(HarvesterError::MalformedPayload { .. })
    ));
}

#[test]
fn deterministic_provenance_digests_and_idempotent_combo_linking() {
    let is_lower_hex_64 = |s: &str| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };

    let d1 = parse_moxfield_deck_json(MOXFIELD_V2_FIXTURE).expect("mox v2 first");
    let d2 = parse_moxfield_deck_json(MOXFIELD_V2_FIXTURE).expect("mox v2 second");
    assert_eq!(d1.provenance_sha, d2.provenance_sha);
    assert!(is_lower_hex_64(&d1.provenance_sha));

    let spaced = format!("{MOXFIELD_V2_FIXTURE}\n");
    let d_spaced = parse_moxfield_deck_json(&spaced).expect("mox v2 spaced");
    assert_ne!(d1.provenance_sha, d_spaced.provenance_sha);

    let v3 = parse_moxfield_deck_json(MOXFIELD_V3_PARTNER_FIXTURE).expect("mox v3");
    let arch = parse_archidekt_deck_json(ARCHIDEKT_DECK_FIXTURE).expect("arch");
    let edhrec = parse_edhrec_average_deck_json(EDHREC_AVG_DECK_FIXTURE).expect("edhrec");
    for sha in [
        &v3.provenance_sha,
        &arch.provenance_sha,
        &edhrec.provenance_sha,
    ] {
        assert!(is_lower_hex_64(sha));
    }

    // Repeated combo linking must not duplicate combo_tags.
    let variants = parse_spellbook_variants_json(SPELLBOOK_COMBOS_FIXTURE).expect("combos");
    let mut linked_deck = d1;
    let first_links = link_combos_to_deck(&mut linked_deck, &variants);
    let tags_after_first = linked_deck.combo_tags.clone();
    let second_links = link_combos_to_deck(&mut linked_deck, &variants);
    assert_eq!(first_links, second_links);
    assert_eq!(linked_deck.combo_tags, tags_after_first);

    // Showcase report and JSON serialization are deterministic.
    let r1 = run_deck_harvester_showcase().expect("showcase 1");
    let r2 = run_deck_harvester_showcase().expect("showcase 2");
    assert_eq!(r1, r2);
    assert!(is_lower_hex_64(&r1.report_provenance_sha));
    assert_eq!(
        run_deck_harvester_showcase_json().expect("json 1"),
        run_deck_harvester_showcase_json().expect("json 2")
    );
}
