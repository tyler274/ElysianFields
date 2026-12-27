#![forbid(unsafe_code)]

//! Additional QA coverage for `ef-mtg-catalog-scale`:
//! catalog shard/page/cache bounds, short-seed generator underflow safety,
//! streaming parser edge cases, outlier determinism, and ratchet validation.

use ef_mtg_card_factory::OutlierPriority;
use ef_mtg_catalog_scale::{
    AtomicStreamCard, BPS_SCALE, CatalogBoundsError, CatalogRatchet, CatalogScaleError,
    MAX_CACHE_CAPACITY, MAX_CATALOG_SHARDS, MAX_LOOKUP_PAGE_LEN, OutlierAggregator, PageRange,
    RatchetMetrics, atomic_card_to_raw_import, clamp_cache_capacity_pure, enforce_ratchet,
    evaluate_ratchet, generate_catalog_chunk, load_committed_ratchet, parse_atomic_cards_slice,
    parse_ratchet_json, ratio_bps, route_shard_index_clamped_pure, route_shard_index_pure,
    run_catalog_scale_audit, shard_load_share_bps_pure, slice_lookup_page_clamped_pure,
    template_count, to_bulk_baseline, validate_lookup_page_pure,
};
use ef_mtg_oracle::{AtomicCardEntry, CardLayout};

#[test]
fn shard_page_cache_and_ratio_bounds_hold_at_extremes() {
    // Route index stays strictly within 0..shard_count across u64 extremes.
    assert_eq!(
        route_shard_index_pure(u64::MAX, MAX_CATALOG_SHARDS),
        Ok((u64::MAX % u64::from(MAX_CATALOG_SHARDS)) as u32)
    );
    assert_eq!(
        route_shard_index_clamped_pure(u64::MAX, u32::MAX),
        (u64::MAX % u64::from(MAX_CATALOG_SHARDS)) as u32
    );

    // Cache capacity clamping respects MAX_CACHE_CAPACITY and inverted bounds.
    assert_eq!(
        clamp_cache_capacity_pure(usize::MAX, 10, usize::MAX),
        MAX_CACHE_CAPACITY
    );
    assert_eq!(clamp_cache_capacity_pure(0, 128, 512), 128);
    assert_eq!(clamp_cache_capacity_pure(1_024, 128, 512), 512);
    assert_eq!(clamp_cache_capacity_pure(256, 128, 512), 256);
    assert_eq!(
        clamp_cache_capacity_pure(1, MAX_CACHE_CAPACITY + 50, MAX_CACHE_CAPACITY + 100),
        MAX_CACHE_CAPACITY
    );

    // PageRange::end_checked reports None on overflow and exact sum otherwise.
    assert_eq!(
        PageRange {
            offset: usize::MAX,
            len: 1
        }
        .end_checked(),
        None
    );
    assert_eq!(
        PageRange {
            offset: 12,
            len: 30
        }
        .end_checked(),
        Some(42)
    );

    // Clamped slicing enforces MAX_LOOKUP_PAGE_LEN and zero-length at EOF.
    assert_eq!(
        slice_lookup_page_clamped_pure(0, usize::MAX, usize::MAX),
        PageRange {
            offset: 0,
            len: MAX_LOOKUP_PAGE_LEN,
        }
    );
    assert_eq!(
        slice_lookup_page_clamped_pure(0, 10, 0),
        PageRange { offset: 0, len: 0 }
    );
    assert_eq!(
        validate_lookup_page_pure(0, 0, 0),
        Ok(PageRange { offset: 0, len: 0 })
    );
    assert_eq!(
        validate_lookup_page_pure(1, 0, 0),
        Err(CatalogBoundsError::PageOutOfBounds {
            offset: 1,
            len: 0,
            total: 0,
        })
    );

    // Basis-point helpers stay overflow-free and conservative.
    assert_eq!(shard_load_share_bps_pure(u64::MAX, u64::MAX), BPS_SCALE);
    assert_eq!(shard_load_share_bps_pure(1, 3), 3_333);
    assert_eq!(ratio_bps(usize::MAX, usize::MAX), BPS_SCALE);
    assert_eq!(ratio_bps(usize::MAX, 1), BPS_SCALE);
}

#[test]
fn short_seed_generator_and_zero_card_zero_chunk_audit_are_safe() {
    // Regression check: seed.len() < 100 with start_index < 100 must not underflow.
    let empty_seed_chunk = generate_catalog_chunk(&[], 0, template_count());
    assert_eq!(empty_seed_chunk.cards.len(), template_count());
    assert_eq!(empty_seed_chunk.cards[0].collector_number, "00000");

    // Re-running generation produces identical card streams.
    let empty_seed_chunk_2 = generate_catalog_chunk(&[], 0, template_count());
    assert_eq!(empty_seed_chunk, empty_seed_chunk_2);

    // Zero-card, zero-chunk audit handles division-by-zero cleanly and enforces ratchet.
    let base_ratchet = load_committed_ratchet().expect("committed ratchet parses");
    let zero_ratchet = CatalogRatchet {
        total_cards_audited: 0,
        layouts_covered: 0,
        families_covered: 0,
        min_clean_parse_bps: 0,
        min_synthesized_bps: 0,
        ..base_ratchet
    };
    let report_a = run_catalog_scale_audit(0, 0, &zero_ratchet);
    let report_b = run_catalog_scale_audit(0, 16, &zero_ratchet);
    assert_eq!(report_a.total_cards_audited, 0);
    assert_eq!(report_a.chunk_size, 1);
    assert_eq!(report_a.chunk_count, 0);
    assert_eq!(report_a.clean_parse_bps, 0);
    assert_eq!(report_a.synthesized_bps, 0);
    assert!(report_a.ratchet_result.passed);
    assert_eq!(
        report_a.card_stream_digest_hex,
        report_b.card_stream_digest_hex
    );
    assert_eq!(report_a.audit_digest_hex, report_b.audit_digest_hex);
}

#[test]
fn streaming_edge_cases_outlier_ties_and_ratchet_boundaries() {
    // Truncated UTF-8 BOM fails closed.
    let bad_bom_short = [0xEF, 0xBB];
    assert!(matches!(
        parse_atomic_cards_slice(&bad_bom_short, |_| Ok(())),
        Err(CatalogScaleError::InvalidStream { .. })
    ));

    // Zero-face AtomicStreamCard rejected on conversion.
    let empty_card = AtomicStreamCard {
        name: "Empty Faces".to_owned(),
        faces: Vec::new(),
    };
    assert!(matches!(
        atomic_card_to_raw_import(&empty_card, "TST", "001"),
        Err(CatalogScaleError::InvalidStream { .. })
    ));

    // Color identity and keywords deduplicate deterministically across faces;
    // blank face_name falls back to trimmed card name.
    let multi_face = AtomicStreamCard {
        name: "Front // Back".to_owned(),
        faces: vec![
            AtomicCardEntry {
                name: "Front // Back".to_owned(),
                face_name: Some("   ".to_owned()),
                layout: Some("modal_dfc".to_owned()),
                mana_cost: Some("{1}{U}".to_owned()),
                type_line: "Instant".to_owned(),
                text: Some("Draw a card.".to_owned()),
                color_identity: vec!["U".to_owned(), "W".to_owned()],
                power: None,
                toughness: None,
                loyalty: None,
                defense: None,
                keywords: vec!["Flying".to_owned()],
            },
            AtomicCardEntry {
                name: "Back".to_owned(),
                face_name: Some("Back".to_owned()),
                layout: None,
                mana_cost: None,
                type_line: "Land".to_owned(),
                text: Some("{T}: Add {W}.".to_owned()),
                color_identity: vec!["W".to_owned(), "U".to_owned(), "G".to_owned()],
                power: None,
                toughness: None,
                loyalty: None,
                defense: None,
                keywords: vec!["Flying".to_owned(), "Vigilance".to_owned()],
            },
        ],
    };
    let raw = atomic_card_to_raw_import(&multi_face, "TST", "042").expect("converts cleanly");
    assert_eq!(raw.layout, CardLayout::ModalDfc);
    assert_eq!(raw.color_identity, vec!["U", "W", "G"]);
    assert_eq!(raw.keywords, vec!["Flying", "Vigilance"]);
    assert_eq!(raw.faces[0].name, "Front // Back");
    assert_eq!(raw.faces[1].name, "Back");

    // OutlierAggregator cap == 0 keeps all groups, and tie-breaks deterministically by group_key.
    let mut agg_a = OutlierAggregator::new();
    let mut agg_b = OutlierAggregator::new();
    let inputs = [
        (
            OutlierPriority::P3FlavorOrEdgeCase,
            "Zeta",
            vec!["turn control".to_owned()],
            vec![],
        ),
        (
            OutlierPriority::P3FlavorOrEdgeCase,
            "Alpha",
            vec!["coin-flip".to_owned()],
            vec!["CR 705".to_owned()],
        ),
    ];
    for (prio, name, mech, cr) in &inputs {
        agg_a.record_raw(*prio, name, mech, cr, "ef-mtg-card-factory");
    }
    for (prio, name, mech, cr) in inputs.iter().rev() {
        agg_b.record_raw(*prio, name, mech, cr, "ef-mtg-card-factory");
    }
    let wl_a = agg_a.finalize(0);
    let wl_b = agg_b.finalize(0);
    assert!(!wl_a.truncated);
    assert_eq!(wl_a, wl_b);
    assert_eq!(wl_a.groups.len(), 2);
    assert_eq!(wl_a.groups[0].family, "coin_flip_randomness");
    assert_eq!(wl_a.groups[1].family, "turn_control_primitive");

    // Ratchet rejects invalid min_synthesized_bps on parse and metric BPS > BPS_SCALE on evaluate.
    let bad_synth_json = r#"{
        "schema_version": 1,
        "total_cards_audited": 10,
        "layouts_covered": 1,
        "families_covered": 1,
        "min_clean_parse_bps": 1000,
        "min_synthesized_bps": 10001,
        "outlier_worklist_cap": 4
    }"#;
    assert!(matches!(
        parse_ratchet_json(bad_synth_json),
        Err(CatalogScaleError::InvalidRatchet { .. })
    ));

    let strict_ratchet = CatalogRatchet {
        schema_version: 1,
        total_cards_audited: 10,
        layouts_covered: 1,
        families_covered: 1,
        min_clean_parse_bps: 10_000,
        min_synthesized_bps: 10_000,
        outlier_worklist_cap: 4,
    };
    let baseline = to_bulk_baseline(&strict_ratchet);
    assert_eq!(baseline.min_avg_ir_coverage_pct, 100.0);
    assert_eq!(baseline.min_auto_synthesis_pct, 100.0);
    assert_eq!(baseline.max_manual_swarm_pct, 0.0);

    let bad_metrics = RatchetMetrics {
        total_cards_audited: 10,
        layouts_covered: 1,
        families_covered: 1,
        clean_parse_bps: BPS_SCALE + 1,
        synthesized_bps: BPS_SCALE + 1,
        outlier_worklist_groups: 0,
    };
    let res = evaluate_ratchet(&strict_ratchet, &bad_metrics);
    assert!(!res.passed);
    assert_eq!(res.violations.len(), 2);
    assert!(matches!(
        enforce_ratchet(&strict_ratchet, &bad_metrics),
        Err(CatalogScaleError::RatchetRegression { .. })
    ));
}
