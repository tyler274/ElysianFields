#![forbid(unsafe_code)]

use ef_mtg_deckbuilder::Rarity;
use ef_scryfall_bulk_ingest::{
    BulkIngestError, CardDbIndex, IngestOptions, MAX_SCRYFALL_CHUNK_SIZE, MIN_SCRYFALL_CHUNK_SIZE,
    ScryfallBoundsError, ScryfallIngestAccounting, clamp_scryfall_chunk_size_pure,
    ingest_mtgjson_atomic, ingest_scryfall_json, ingest_scryfall_json_with_options,
    parse_mana_value_x2, parse_rarity, showcase_scryfall_bulk_ingest,
    slice_scryfall_cursor_checked_pure, slice_scryfall_cursor_clamped_pure,
    validate_ingest_stats_conservation,
};
use serde_json::json;

#[test]
fn bulk_json_parsing_bounds_and_conservation() {
    assert_eq!(clamp_scryfall_chunk_size_pure(0), MIN_SCRYFALL_CHUNK_SIZE);
    assert_eq!(
        clamp_scryfall_chunk_size_pure(MIN_SCRYFALL_CHUNK_SIZE),
        MIN_SCRYFALL_CHUNK_SIZE
    );
    assert_eq!(clamp_scryfall_chunk_size_pure(256), 256);
    assert_eq!(
        clamp_scryfall_chunk_size_pure(MAX_SCRYFALL_CHUNK_SIZE),
        MAX_SCRYFALL_CHUNK_SIZE
    );
    assert_eq!(
        clamp_scryfall_chunk_size_pure(MAX_SCRYFALL_CHUNK_SIZE + 1),
        MAX_SCRYFALL_CHUNK_SIZE
    );
    assert_eq!(
        clamp_scryfall_chunk_size_pure(usize::MAX),
        MAX_SCRYFALL_CHUNK_SIZE
    );

    // Clamped cursor slices remain bounded for empty totals and extreme offsets.
    let empty_slice = slice_scryfall_cursor_clamped_pure(0, 10, 50);
    assert_eq!(empty_slice.offset, 0);
    assert_eq!(empty_slice.len, 0);
    assert!(empty_slice.is_within_bounds());

    let past_end = slice_scryfall_cursor_clamped_pure(25, usize::MAX, usize::MAX);
    assert_eq!(past_end.offset, 25);
    assert_eq!(past_end.len, 0);
    assert_eq!(past_end.end_offset(), 25);
    assert!(past_end.is_within_bounds());

    assert_eq!(
        slice_scryfall_cursor_checked_pure(10, 10, 0).map(|s| s.end_offset()),
        Ok(10)
    );
    assert_eq!(
        slice_scryfall_cursor_checked_pure(10, 5, usize::MAX),
        Err(ScryfallBoundsError::CursorOutOfBounds)
    );

    // Accounting uses u128 arithmetic so large u64 values cannot wrap into false conservation.
    let huge = ScryfallIngestAccounting {
        accepted: u64::MAX,
        skipped: 1,
        rejected: 0,
        total: u64::MAX,
    };
    assert!(!huge.is_conserved());
    assert_eq!(
        huge.validate_conservation_pure(),
        Err(ScryfallBoundsError::ConservationMismatch {
            sum: u128::from(u64::MAX) + 1,
            total: u64::MAX,
        })
    );

    // End-to-end stats conservation across both Scryfall and MTGJSON ingest paths.
    let scryfall = r#"[
      {"name":"Sol Ring","layout":"normal","cmc":1.0,"rarity":"uncommon","set":"c21"},
      {"name":"Treasure","layout":"token","cmc":0.0,"rarity":"common","set":"t21"},
      {"name":"Sol Ring","layout":"normal","cmc":1.0,"rarity":"rare","set":"lea","edhrec_rank":1}
    ]"#;
    let sf_res = ingest_scryfall_json(scryfall).expect("valid scryfall payload");
    assert_eq!(sf_res.stats.input_entries, 3);
    assert_eq!(sf_res.stats.ingested_cards, 1);
    assert_eq!(sf_res.stats.skipped_non_playable, 1);
    assert_eq!(sf_res.stats.skipped_duplicates, 1);
    assert_eq!(validate_ingest_stats_conservation(&sf_res.stats), Ok(3));

    let mtgjson = r#"{"data":{
      "Counterspell":[{"name":"Counterspell","layout":"normal","manaCost":"{U}{U}","manaValue":2,"type":"Instant","rarity":"common"}],
      "Soldier":[{"name":"Soldier","layout":"token","type":"Token Creature"}]
    }}"#;
    let mj_res = ingest_mtgjson_atomic(mtgjson).expect("valid mtgjson payload");
    assert_eq!(mj_res.stats.input_entries, 2);
    assert_eq!(mj_res.stats.ingested_cards, 1);
    assert_eq!(mj_res.stats.skipped_non_playable, 1);
    assert_eq!(validate_ingest_stats_conservation(&mj_res.stats), Ok(2));

    // Mana value scaling and rarity fail-closed defaulting.
    assert_eq!(parse_mana_value_x2(Some(&json!(-2.0))), 0);
    assert_eq!(parse_mana_value_x2(Some(&json!(0.5))), 1);
    assert_eq!(parse_mana_value_x2(Some(&json!(3.5))), 7);
    assert_eq!(parse_mana_value_x2(Some(&json!(1e30))), u32::MAX);
    assert_eq!(parse_mana_value_x2(None), 0);

    assert_eq!(parse_rarity(Some("common")), Rarity::Common);
    assert_eq!(parse_rarity(Some("uncommon")), Rarity::Uncommon);
    assert_eq!(parse_rarity(Some("mythic rare")), Rarity::Mythic);
    assert_eq!(parse_rarity(Some("unknown_tier")), Rarity::Rare);
    assert_eq!(parse_rarity(None), Rarity::Rare);
}

#[test]
fn malformed_card_and_jsonl_rejection_with_ascii_diagnostics() {
    assert!(matches!(
        ingest_scryfall_json("{not valid json"),
        Err(BulkIngestError::Json(_))
    ));
    assert!(matches!(
        ingest_scryfall_json(r#"{"name":"Sol Ring"}"#),
        Err(BulkIngestError::InvalidRoot { .. })
    ));
    assert!(matches!(
        ingest_scryfall_json(r#"[{"name":"Sol Ring"}, 42]"#),
        Err(BulkIngestError::InvalidRecord { name, .. }) if name == "#1"
    ));
    assert!(matches!(
        ingest_scryfall_json(r#"[{"layout":"normal"}]"#),
        Err(BulkIngestError::MissingField { field: "name", .. })
    ));
    assert!(matches!(
        ingest_scryfall_json(r#"[{"name":"   ","layout":"normal"}]"#),
        Err(BulkIngestError::MissingField { field: "name", .. })
    ));

    // MTGJSON malformed root, face container, empty faces, and non-object face element.
    assert!(matches!(
        ingest_mtgjson_atomic(r#"[]"#),
        Err(BulkIngestError::InvalidRoot { .. })
    ));
    assert!(matches!(
        ingest_mtgjson_atomic(r#"{"data":{"Bad":"not-an-array"}}"#),
        Err(BulkIngestError::InvalidRecord { name, .. }) if name == "Bad"
    ));
    assert!(matches!(
        ingest_mtgjson_atomic(r#"{"data":{"Empty":[]}}"#),
        Err(BulkIngestError::InvalidRecord { name, .. }) if name == "Empty"
    ));
    assert!(matches!(
        ingest_mtgjson_atomic(r#"{"data":{"NonObj":[123]}}"#),
        Err(BulkIngestError::InvalidRecord { name, .. }) if name == "NonObj"
    ));

    // Non-playable layouts are filtered before field validation.
    let unnamed_token = r#"[{"layout":"token"}]"#;
    let skipped = ingest_scryfall_json(unnamed_token).expect("unnamed token skipped by default");
    assert_eq!(skipped.stats.skipped_non_playable, 1);
    assert_eq!(skipped.stats.ingested_cards, 0);

    let included = ingest_scryfall_json_with_options(
        unnamed_token,
        &IngestOptions {
            include_non_playable: true,
            dedupe_by_name: true,
        },
    );
    assert!(matches!(
        included,
        Err(BulkIngestError::MissingField { field: "name", .. })
    ));

    // JSONL reports 1-based line numbers while skipping blank lines.
    let valid_index = CardDbIndex::from_scryfall_json(
        r#"[{"name":"Opt","layout":"normal","cmc":1.0,"rarity":"common","set":"dom"}]"#,
    )
    .expect("valid index");
    let valid_line = valid_index.to_jsonl().expect("serialize jsonl");
    let corrupt_jsonl = format!("{valid_line}\n\n{{broken json line");
    assert!(matches!(
        CardDbIndex::from_jsonl(&corrupt_jsonl),
        Err(BulkIngestError::JsonlLine { line_number: 3, .. })
    ));

    // display_message sanitizes Unicode characters to ASCII.
    let unicode_err = BulkIngestError::InvalidRecord {
        name: "S\u{00e9}ance \u{2014} \u{00c6}ther".to_owned(),
        reason: "bad face".to_owned(),
    };
    assert!(unicode_err.display_message().is_ascii());
}

#[test]
fn duplicate_oracle_id_and_folded_name_handling() {
    // Same folded name (ligature vs ASCII): dedupe_by_name collapses and keeps richer record.
    let folded_dup = r#"[
      {
        "oracle_id": "oid-aether-1",
        "name": "\u00c6ther Vial",
        "layout": "normal",
        "cmc": 1.0,
        "rarity": "rare",
        "set": "dst"
      },
      {
        "oracle_id": "oid-aether-2",
        "name": "Aether Vial",
        "layout": "normal",
        "cmc": 1.0,
        "type_line": "Artifact",
        "oracle_text": "At the beginning of your upkeep, you may put a charge counter on Aether Vial.",
        "rarity": "rare",
        "set": "ima",
        "edhrec_rank": 120,
        "legalities": {"modern": "legal", "commander": "legal"}
      }
    ]"#;
    let collapsed = ingest_scryfall_json(folded_dup).expect("folded dup ingest");
    assert_eq!(collapsed.records.len(), 1);
    assert_eq!(collapsed.stats.skipped_duplicates, 1);
    assert_eq!(collapsed.records[0].id, "oid-aether-2");
    assert_eq!(collapsed.records[0].set_code, "IMA");

    // Equal richness keeps the first occurrence.
    let tie_dup = r#"[
      {"oracle_id":"oid-first","name":"Brainstorm","layout":"normal","rarity":"common","set":"ice"},
      {"oracle_id":"oid-second","name":"Brainstorm","layout":"normal","rarity":"common","set":"mmq"}
    ]"#;
    let tied = ingest_scryfall_json(tie_dup).expect("tie dup ingest");
    assert_eq!(tied.records.len(), 1);
    assert_eq!(tied.stats.skipped_duplicates, 1);
    assert_eq!(tied.records[0].id, "oid-first");

    // Document current contract: dedupe is keyed by folded card name, NOT oracle_id.
    // Distinct names sharing the same oracle_id are both retained; get_by_id returns the first.
    let shared_oracle_id = r#"[
      {"oracle_id":"shared-oid-99","name":"Alpha Print","layout":"normal","rarity":"common","set":"s01"},
      {"oracle_id":"shared-oid-99","name":"Beta Print","layout":"normal","rarity":"common","set":"s02"}
    ]"#;
    let shared_res = ingest_scryfall_json(shared_oracle_id).expect("shared oracle_id ingest");
    assert_eq!(shared_res.records.len(), 2);
    assert_eq!(shared_res.stats.skipped_duplicates, 0);
    let shared_idx = CardDbIndex::from_records(shared_res.records);
    assert_eq!(
        shared_idx
            .get_by_id("shared-oid-99")
            .map(|r| r.name.as_str()),
        Some("Alpha Print")
    );
    assert!(shared_idx.get_exact("Beta Print").is_some());

    // Disabling dedupe_by_name retains every entry while maps point to the first occurrence.
    let keep_all = ingest_scryfall_json_with_options(
        tie_dup,
        &IngestOptions {
            include_non_playable: false,
            dedupe_by_name: false,
        },
    )
    .expect("keep all ingest");
    assert_eq!(keep_all.records.len(), 2);
    assert_eq!(keep_all.stats.skipped_duplicates, 0);
    let keep_idx = CardDbIndex::from_records(keep_all.records);
    assert_eq!(
        keep_idx.get_exact("Brainstorm").map(|r| r.id.as_str()),
        Some("oid-first")
    );

    // Bounded search edge cases.
    assert!(keep_idx.search_prefix("brain", 0).is_empty());
    assert!(keep_idx.search_prefix("   ", 10).is_empty());
    assert!(keep_idx.did_you_mean("brainstrm", 2, 0).is_empty());
    assert!(keep_idx.did_you_mean("", 2, 5).is_empty());
}

#[test]
fn deterministic_jsonl_roundtrip_and_showcase_invariants() {
    let payload = r#"[
      {
        "oracle_id": "det-001",
        "name": "Swords to Plowshares",
        "layout": "normal",
        "mana_cost": "{W}",
        "cmc": 1.0,
        "type_line": "Instant",
        "oracle_text": "Exile target creature.",
        "colors": ["W"],
        "color_identity": ["W"],
        "rarity": "uncommon",
        "set": "lea",
        "edhrec_rank": 3,
        "legalities": {"commander": "legal", "legacy": "legal"}
      },
      {
        "oracle_id": "det-002",
        "name": "Fire // Ice",
        "layout": "split",
        "cmc": 4.0,
        "color_identity": ["U", "R"],
        "rarity": "uncommon",
        "set": "apc",
        "card_faces": [
          {"name":"Fire","mana_cost":"{1}{R}","type_line":"Instant","oracle_text":"Fire deals 2 damage.","colors":["R"]},
          {"name":"Ice","mana_cost":"{1}{U}","type_line":"Instant","oracle_text":"Tap target permanent. Draw a card.","colors":["U"]}
        ],
        "legalities": {"commander": "legal", "modern": "legal"}
      }
    ]"#;

    let r1 = ingest_scryfall_json(payload).expect("first ingest");
    let r2 = ingest_scryfall_json(payload).expect("second ingest");
    assert_eq!(r1, r2);
    assert_eq!(r1.stats.multi_face_cards, 1);

    // No standalone hash digest is exposed; verify determinism via byte-identical JSONL.
    let idx1 = CardDbIndex::from_records(r1.records);
    let jsonl1 = idx1.to_jsonl().expect("jsonl 1");
    let reloaded = CardDbIndex::from_jsonl(&jsonl1).expect("reload jsonl");
    let jsonl2 = reloaded.to_jsonl().expect("jsonl 2");
    assert_eq!(jsonl1, jsonl2);
    assert_eq!(idx1.records(), reloaded.records());
    assert_eq!(
        reloaded.lookup("fire").map(|r| r.name.as_str()),
        Some("Fire // Ice")
    );
    assert_eq!(
        reloaded.lookup("ice").map(|r| r.name.as_str()),
        Some("Fire // Ice")
    );

    let s1 = showcase_scryfall_bulk_ingest();
    let s2 = showcase_scryfall_bulk_ingest();
    assert_eq!(s1, s2);
    assert!(s1.jsonl_round_trip_ok);
    assert!(s1.bolt_legal_in_mono_red_commander);
    assert_eq!(s1.ruleset_catalog_entries, s1.indexed_cards);
}
