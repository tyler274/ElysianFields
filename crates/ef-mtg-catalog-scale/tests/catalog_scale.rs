//! Comprehensive integration tests for `ef-mtg-catalog-scale`.

use std::collections::BTreeSet;

use ef_mtg_bulk::archetype_100_atomic_json;
use ef_mtg_card_factory::{
    CardBlueprintInput, MechanicBindingKind, OutlierPriority, compile_universal_card_batch,
    prioritize_outliers,
};
use ef_mtg_catalog_scale::{
    AtomicStreamCard, BPS_SCALE, CANONICAL_AUDIT_CARD_COUNT, CatalogRatchet, CatalogScaleError,
    CatalogScaleReport, OutlierAggregator, OutlierComplexity, RatchetMetrics, all_layouts_sample,
    atomic_card_to_raw_import, enforce_ratchet, evaluate_ratchet, generate_catalog_chunk,
    load_committed_ratchet, parse_atomic_cards_reader, parse_atomic_cards_slice,
    parse_ratchet_json, ratio_bps, run_28k_catalog_audit_showcase,
    run_28k_catalog_audit_showcase_json, run_catalog_scale_audit, seed_archetype_cards,
    template_count, to_bulk_baseline,
};
use ef_mtg_oracle::{AtomicCardEntry, CardLayout};

#[test]
fn full_28k_showcase_covers_all_23_layouts_and_12_families_under_3s() {
    let report = run_28k_catalog_audit_showcase();

    assert_eq!(report.total_cards_audited, CANONICAL_AUDIT_CARD_COUNT);
    assert_eq!(report.layouts_covered, 23);
    assert_eq!(report.families_covered, 12);
    assert_eq!(report.streaming_seed_cards_verified, 100);
    assert_eq!(
        report.full_executable_count + report.partial_executable_count + report.outlier_stub_count,
        report.total_cards_audited
    );
    assert_eq!(
        report.synthesized_count,
        report.full_executable_count + report.partial_executable_count
    );
    assert!(report.clean_parse_bps <= BPS_SCALE);
    assert!(report.synthesized_bps <= BPS_SCALE);
    assert!(
        report.elapsed_ms < 3000,
        "28k audit exceeded 3s budget: {} ms",
        report.elapsed_ms
    );
    assert!(
        report.ratchet_result.passed,
        "committed ratchet failed: {:?} (clean_bps={}, synth_bps={}, outlier_groups={})",
        report.ratchet_result.violations,
        report.clean_parse_bps,
        report.synthesized_bps,
        report.outlier_worklist.groups.len()
    );

    // Confirm every single official layout appeared at least once.
    assert_eq!(report.layout_stats.len(), CardLayout::ALL.len());
    for stat in &report.layout_stats {
        assert!(
            stat.card_count >= 1,
            "layout `{}` had zero audited cards",
            stat.layout
        );
    }

    // Confirm every single mechanic binding family appeared at least once.
    assert_eq!(report.family_stats.len(), MechanicBindingKind::ALL.len());
    for stat in &report.family_stats {
        assert!(
            stat.binding_occurrences >= 1,
            "mechanic family `{}` had zero binding occurrences",
            stat.family
        );
    }

    // Ensure outlier worklist is populated and strictly respects cap.
    assert!(!report.outlier_worklist.groups.is_empty());
    assert!(report.outlier_worklist.groups.len() <= report.ratchet.outlier_worklist_cap);
}

#[test]
fn showcase_json_round_trips_cleanly() {
    let json = run_28k_catalog_audit_showcase_json();
    let decoded: CatalogScaleReport = serde_json::from_str(&json).expect("valid report JSON");
    assert_eq!(decoded.total_cards_audited, CANONICAL_AUDIT_CARD_COUNT);
    assert_eq!(decoded.layouts_covered, 23);
    assert_eq!(decoded.families_covered, 12);
    assert!(decoded.ratchet_result.passed);
    assert_eq!(decoded.card_stream_digest_hex.len(), 16);
    assert_eq!(decoded.audit_digest_hex.len(), 16);
}

#[test]
fn all_layouts_sample_covers_all_23_layouts_and_12_families() {
    let sample = all_layouts_sample();
    assert_eq!(sample.len(), template_count());

    let layouts: BTreeSet<CardLayout> = sample.iter().map(|c| c.layout).collect();
    assert_eq!(layouts.len(), CardLayout::ALL.len());
    for layout in CardLayout::ALL {
        assert!(layouts.contains(&layout), "missing layout: {layout:?}");
    }

    let blueprints: Vec<CardBlueprintInput> = sample
        .iter()
        .map(CardBlueprintInput::from_raw_import)
        .collect();
    let batch_report = compile_universal_card_batch(&blueprints);
    assert_eq!(
        batch_report.covered_mechanic_families.len(),
        MechanicBindingKind::ALL.len()
    );
}

#[test]
fn repeated_28k_runs_produce_identical_digests_and_metrics() {
    let a = run_28k_catalog_audit_showcase();
    let b = run_28k_catalog_audit_showcase();

    assert_eq!(a.card_stream_digest_hex, b.card_stream_digest_hex);
    assert_eq!(a.audit_digest_hex, b.audit_digest_hex);
    assert_eq!(a.chunk_digests, b.chunk_digests);
    assert_eq!(a.clean_parse_bps, b.clean_parse_bps);
    assert_eq!(a.synthesized_bps, b.synthesized_bps);
    assert_eq!(a.outlier_worklist, b.outlier_worklist);
}

#[test]
fn chunk_size_variation_preserves_stream_digest_and_totals() {
    let ratchet = load_committed_ratchet().expect("committed ratchet loads");
    let small = run_catalog_scale_audit(
        1_500,
        128,
        &CatalogRatchet {
            total_cards_audited: 1_500,
            ..ratchet.clone()
        },
    );
    let medium = run_catalog_scale_audit(
        1_500,
        512,
        &CatalogRatchet {
            total_cards_audited: 1_500,
            ..ratchet.clone()
        },
    );
    let large = run_catalog_scale_audit(
        1_500,
        1_000,
        &CatalogRatchet {
            total_cards_audited: 1_500,
            ..ratchet
        },
    );

    assert_eq!(small.card_stream_digest_hex, medium.card_stream_digest_hex);
    assert_eq!(medium.card_stream_digest_hex, large.card_stream_digest_hex);
    assert_eq!(small.audit_digest_hex, medium.audit_digest_hex);
    assert_eq!(medium.audit_digest_hex, large.audit_digest_hex);
    assert_eq!(small.clean_parse_count, large.clean_parse_count);
    assert_eq!(small.synthesized_count, large.synthesized_count);
    assert_eq!(small.layout_stats, large.layout_stats);
    assert_eq!(small.family_stats, large.family_stats);
    assert_eq!(small.outlier_worklist, large.outlier_worklist);
    assert_eq!(small.chunk_count, 12);
    assert_eq!(medium.chunk_count, 3);
    assert_eq!(large.chunk_count, 2);
}

#[test]
fn streaming_parser_ingests_archetype_100_atomic_json() {
    let json = archetype_100_atomic_json();
    let mut cards = Vec::new();
    let stats = parse_atomic_cards_slice(json.as_bytes(), |card| {
        cards.push(card);
        Ok(())
    })
    .expect("archetype 100 must stream cleanly");

    assert_eq!(stats.cards_read, 100);
    assert_eq!(cards.len(), 100);
    assert!(stats.faces_read >= 100);
    assert!(stats.bytes_read > 0);
}

#[test]
fn streaming_parser_handles_bom_meta_order_and_unknown_top_level_fields() {
    let mut payload = vec![0xEF, 0xBB, 0xBF];
    payload.extend_from_slice(
        br#"{
            "extra": [1, {"nested": "value"}, true, null],
            "data": {
                "Astral Bolt": [{
                    "name": "Astral Bolt",
                    "layout": "normal",
                    "manaCost": "{R}",
                    "type": "Instant",
                    "text": "Deal 3 damage to any target.",
                    "colorIdentity": ["R"]
                }]
            },
            "meta": { "version": "5.3.0", "date": "2026-12-26" }
        }"#,
    );

    let mut seen = Vec::new();
    let stats = parse_atomic_cards_reader(std::io::Cursor::new(payload), |card| {
        seen.push(card);
        Ok(())
    })
    .expect("BOM + reordered meta should parse");

    assert!(stats.saw_meta);
    assert_eq!(stats.cards_read, 1);
    assert_eq!(seen[0].name, "Astral Bolt");
}

#[test]
fn streaming_parser_handles_escaped_quotes_braces_and_multi_face_cards() {
    let json = r#"{
        "meta": {"note": "escaped \"quote\" and \\ backslash and {braces}"},
        "data": {
            "Dawn // Dusk": [
                {
                    "name": "Dawn // Dusk",
                    "faceName": "Dawn",
                    "layout": "split",
                    "manaCost": "{1}{W}",
                    "type": "Sorcery",
                    "text": "Create a token named \"Echo [1]\" with \"{T}: Add {W}.\""
                },
                {
                    "name": "Dawn // Dusk",
                    "faceName": "Dusk",
                    "layout": "split",
                    "manaCost": "{2}{B}",
                    "type": "Sorcery",
                    "text": "Target player discards a card."
                }
            ]
        }
    }"#;

    let mut cards = Vec::new();
    let stats = parse_atomic_cards_slice(json.as_bytes(), |card| {
        cards.push(card);
        Ok(())
    })
    .expect("escaped multi-face card should parse");

    assert_eq!(stats.cards_read, 1);
    assert_eq!(stats.faces_read, 2);
    assert!(stats.saw_meta);
    let raw =
        atomic_card_to_raw_import(&cards[0], "TST", "001").expect("converts to RawImportCard");
    assert_eq!(raw.layout, CardLayout::Split);
    assert_eq!(raw.faces.len(), 2);
    assert_eq!(raw.faces[0].name, "Dawn");
    assert_eq!(raw.faces[1].name, "Dusk");
}

#[test]
fn streaming_parser_handles_empty_data_object() {
    let json = r#"{"meta": {"version": "5.3.0"}, "data": {}}"#;
    let mut called = 0usize;
    let stats = parse_atomic_cards_slice(json.as_bytes(), |_| {
        called += 1;
        Ok(())
    })
    .expect("empty data object is valid");
    assert_eq!(called, 0);
    assert_eq!(stats.cards_read, 0);
    assert_eq!(stats.faces_read, 0);
}

#[test]
fn streaming_parser_rejects_missing_or_duplicate_data_field() {
    let missing = br#"{"meta": {"version": "5.3.0"}}"#;
    assert!(matches!(
        parse_atomic_cards_slice(missing, |_| Ok(())),
        Err(CatalogScaleError::InvalidStream { .. })
    ));

    let duplicate = br#"{"data": {}, "data": {}}"#;
    assert!(matches!(
        parse_atomic_cards_slice(duplicate, |_| Ok(())),
        Err(CatalogScaleError::InvalidStream { .. })
    ));
}

#[test]
fn streaming_parser_rejects_empty_card_name_and_empty_face_array() {
    let empty_name = br#"{"data": {"  ": [{"name": "X", "type": "Land"}]}}"#;
    assert!(matches!(
        parse_atomic_cards_slice(empty_name, |_| Ok(())),
        Err(CatalogScaleError::InvalidStream { .. })
    ));

    let empty_faces = br#"{"data": {"Sol Ring": []}}"#;
    assert!(matches!(
        parse_atomic_cards_slice(empty_faces, |_| Ok(())),
        Err(CatalogScaleError::InvalidStream { .. })
    ));
}

#[test]
fn streaming_parser_rejects_trailing_commas_and_trailing_garbage() {
    let trailing_data_comma = br#"{"data": {"A": [{"name": "A", "type": "Land"}],}}"#;
    assert!(matches!(
        parse_atomic_cards_slice(trailing_data_comma, |_| Ok(())),
        Err(CatalogScaleError::InvalidStream { .. })
    ));

    let trailing_root_comma = br#"{"data": {},}"#;
    assert!(matches!(
        parse_atomic_cards_slice(trailing_root_comma, |_| Ok(())),
        Err(CatalogScaleError::InvalidStream { .. })
    ));

    let trailing_garbage = br#"{"data": {}} garbage"#;
    assert!(matches!(
        parse_atomic_cards_slice(trailing_garbage, |_| Ok(())),
        Err(CatalogScaleError::InvalidStream { .. })
    ));
}

#[test]
fn streaming_parser_rejects_malformed_literal_and_unterminated_string() {
    let bad_literal = br#"{"meta": truX, "data": {}}"#;
    assert!(matches!(
        parse_atomic_cards_slice(bad_literal, |_| Ok(())),
        Err(CatalogScaleError::InvalidStream { .. })
    ));

    let unterminated = br#"{"data": {"Unfinished"#;
    assert!(matches!(
        parse_atomic_cards_slice(unterminated, |_| Ok(())),
        Err(CatalogScaleError::InvalidStream { .. })
    ));
}

#[test]
fn atomic_card_to_raw_import_rejects_unsupported_layout() {
    let card = AtomicStreamCard {
        name: "Mystery Card".to_owned(),
        faces: vec![AtomicCardEntry {
            name: "Mystery Card".to_owned(),
            face_name: None,
            layout: Some("hyper_unknown_layout".to_owned()),
            mana_cost: None,
            type_line: "Artifact".to_owned(),
            text: None,
            color_identity: Vec::new(),
            power: None,
            toughness: None,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
        }],
    };
    assert!(matches!(
        atomic_card_to_raw_import(&card, "TST", "001"),
        Err(CatalogScaleError::UnsupportedLayout { .. })
    ));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn load_atomic_cards_file_streams_disk_file_and_handles_missing_optional_file() {
    use ef_mtg_catalog_scale::{load_atomic_cards_file, load_atomic_cards_file_if_present};

    let missing = std::env::temp_dir().join("ef_catalog_scale_nonexistent_12345.json");
    let optional = load_atomic_cards_file_if_present(&missing, |_| Ok(()))
        .expect("missing optional file must return Ok(None)");
    assert!(optional.is_none());

    let temp_path =
        std::env::temp_dir().join(format!("ef_catalog_scale_test_{}.json", std::process::id()));
    let payload = archetype_100_atomic_json();
    std::fs::write(&temp_path, payload.as_bytes()).expect("write temp atomic json");

    let mut count = 0usize;
    let stats = load_atomic_cards_file(&temp_path, |_| {
        count += 1;
        Ok(())
    })
    .expect("load_atomic_cards_file must stream valid file");
    let _ = std::fs::remove_file(&temp_path);

    assert_eq!(stats.cards_read, 100);
    assert_eq!(count, 100);
}

#[test]
fn ratchet_detects_every_regression_axis_and_fails_closed() {
    let ratchet = CatalogRatchet {
        schema_version: 1,
        total_cards_audited: 28_000,
        layouts_covered: 23,
        families_covered: 12,
        min_clean_parse_bps: 9_000,
        min_synthesized_bps: 8_500,
        outlier_worklist_cap: 16,
    };

    let good = RatchetMetrics {
        total_cards_audited: 28_000,
        layouts_covered: 23,
        families_covered: 12,
        clean_parse_bps: 9_200,
        synthesized_bps: 8_700,
        outlier_worklist_groups: 10,
    };
    assert!(enforce_ratchet(&ratchet, &good).is_ok());

    let regressed = RatchetMetrics {
        total_cards_audited: 27_999,
        layouts_covered: 22,
        families_covered: 11,
        clean_parse_bps: 8_999,
        synthesized_bps: 8_499,
        outlier_worklist_groups: 17,
    };
    let check = evaluate_ratchet(&ratchet, &regressed);
    assert!(!check.passed);
    assert_eq!(check.violations.len(), 6);
    assert!(matches!(
        enforce_ratchet(&ratchet, &regressed),
        Err(CatalogScaleError::RatchetRegression { .. })
    ));
}

#[test]
fn ratchet_parser_rejects_invalid_schema_and_out_of_range_bps() {
    let bad_schema = r#"{
        "schema_version": 0,
        "total_cards_audited": 28000,
        "layouts_covered": 23,
        "families_covered": 12,
        "min_clean_parse_bps": 9000,
        "min_synthesized_bps": 8000,
        "outlier_worklist_cap": 64
    }"#;
    assert!(matches!(
        parse_ratchet_json(bad_schema),
        Err(CatalogScaleError::InvalidRatchet { .. })
    ));

    let bad_bps = r#"{
        "schema_version": 1,
        "total_cards_audited": 28000,
        "layouts_covered": 23,
        "families_covered": 12,
        "min_clean_parse_bps": 10001,
        "min_synthesized_bps": 8000,
        "outlier_worklist_cap": 64
    }"#;
    assert!(matches!(
        parse_ratchet_json(bad_bps),
        Err(CatalogScaleError::InvalidRatchet { .. })
    ));
}

#[test]
fn ratio_bps_and_bulk_baseline_bridge_work_conservatively() {
    assert_eq!(ratio_bps(0, 0), 0);
    assert_eq!(ratio_bps(1, 2), 5_000);
    assert_eq!(ratio_bps(2, 3), 6_666); // floor division, never over-reports
    assert_eq!(ratio_bps(100, 100), 10_000);

    let ratchet = load_committed_ratchet().expect("committed ratchet loads");
    let baseline = to_bulk_baseline(&ratchet);
    assert!(baseline.min_avg_ir_coverage_pct >= 0.0 && baseline.min_avg_ir_coverage_pct <= 100.0);
    assert!(baseline.min_auto_synthesis_pct >= 0.0 && baseline.min_auto_synthesis_pct <= 100.0);
    assert!(baseline.max_manual_swarm_pct >= 0.0 && baseline.max_manual_swarm_pct <= 100.0);
}

#[test]
fn outlier_aggregator_orders_by_priority_complexity_and_volume() {
    let mut agg = OutlierAggregator::new();
    for i in 0..4 {
        agg.record_raw(
            OutlierPriority::P3FlavorOrEdgeCase,
            &format!("Coin Card {i}"),
            &["coin-flip".to_owned()],
            &["CR 705".to_owned()],
            "ef-mtg-card-factory",
        );
    }
    agg.record_raw(
        OutlierPriority::P2SubgameOrRecursive,
        "Subgame A",
        &["recursive subgame".to_owned()],
        &["CR 727".to_owned()],
        "ef-mtg-subgames",
    );
    agg.record_raw(
        OutlierPriority::P1ReplacementOrLayer,
        "Layer A",
        &["continuous_layer dependency".to_owned()],
        &["CR 613.8".to_owned()],
        "ef-mtg-subgames",
    );
    agg.record_raw(
        OutlierPriority::P0RulesPrimitive,
        "Restart A",
        &["requires core rules primitive: restart the game".to_owned()],
        &["CR 726".to_owned()],
        "ef-mtg-rules",
    );

    let worklist = agg.finalize(3);
    assert_eq!(worklist.total_outlier_cards, 7);
    assert_eq!(worklist.total_groups_discovered, 4);
    assert!(worklist.truncated);
    assert_eq!(worklist.groups.len(), 3);
    assert_eq!(
        worklist.groups[0].priority,
        OutlierPriority::P0RulesPrimitive
    );
    assert_eq!(worklist.groups[0].complexity, OutlierComplexity::Critical);
    assert_eq!(
        worklist.groups[1].priority,
        OutlierPriority::P1ReplacementOrLayer
    );
    assert_eq!(
        worklist.groups[2].priority,
        OutlierPriority::P2SubgameOrRecursive
    );
    assert!(worklist.groups[0].rank_score > worklist.groups[1].rank_score);
    assert!(worklist.groups[1].rank_score > worklist.groups[2].rank_score);
}

#[test]
fn outlier_aggregator_bridges_card_factory_tasks_and_caps_samples() {
    let batch = ef_mtg_card_factory::canonical_showcase_batch();
    let factory_report = compile_universal_card_batch(&batch);
    let tasks = prioritize_outliers(&factory_report);
    assert!(!tasks.is_empty());

    let mut agg = OutlierAggregator::new();
    for task in &tasks {
        agg.record_task(task);
    }
    for i in 0..10 {
        agg.record_raw(
            OutlierPriority::P3FlavorOrEdgeCase,
            &format!("Sample Coin {i:02}"),
            &["coin-flip".to_owned()],
            &["CR 705".to_owned()],
            "ef-mtg-card-factory",
        );
    }

    let worklist = agg.finalize(64);
    assert!(!worklist.truncated);
    for group in &worklist.groups {
        assert!(group.sample_cards.len() <= 5);
    }
}

#[test]
fn generator_chunk_is_bounded_and_starts_with_100_archetype_seed() {
    let seed = seed_archetype_cards();
    assert_eq!(seed.len(), 100);
    let first_chunk = generate_catalog_chunk(&seed, 0, 50);
    assert_eq!(first_chunk.cards.len(), 50);
    assert_eq!(first_chunk.cards[0].name, seed[0].name);

    let boundary_chunk = generate_catalog_chunk(&seed, 95, 20);
    assert_eq!(boundary_chunk.cards.len(), 20);
    assert_eq!(boundary_chunk.cards[0].name, seed[95].name);
    assert_eq!(boundary_chunk.cards[5].collector_number, "00100");
}
