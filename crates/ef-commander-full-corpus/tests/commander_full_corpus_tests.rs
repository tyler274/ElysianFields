//! Integration tests for `ef-commander-full-corpus` (28k+ greedy set cover,
//! pairwise `t=2` covering array, legality audit, determinism, and monotonic ratchet).

use std::collections::BTreeSet;
use std::time::Instant;

use ef_commander_full_corpus::{
    ALL_LAYOUT_KEYS, ALL_MECHANIC_FAMILIES, BPS_SCALE, COMMANDER_POD_SEATS, CatalogCardEntry,
    ColorMask, CommanderCorpusRatchet, CommanderDeckSlot, CommanderRatchetMetrics,
    FullCardCommanderCorpusReport, FullCorpusError, MechanicFamily, SeatOrder, SetCoverConfig,
    SetCoverPod, TOTAL_EXPECTED_PAIRS, build_catalog_entries_from_scale, build_commander_set_cover,
    enforce_commander_ratchet, generate_pairwise_t2_cases, generate_pairwise_t2_report,
    load_committed_commander_ratchet, parse_commander_ratchet_json, ratio_bps,
    run_full_card_commander_corpus_showcase, run_full_card_commander_corpus_showcase_json,
    verify_pairwise_t2_coverage, verify_set_cover_legality,
};
use ef_commander_full_corpus::{CommanderArchetypePair, PoliticalMode};

#[test]
fn full_28k_set_cover_achieves_100_pct_legal_coverage_under_5s_debug() -> Result<(), FullCorpusError>
{
    let start = Instant::now();
    let config = SetCoverConfig::default();
    let entries = build_catalog_entries_from_scale(config.target_card_count, config.chunk_size);
    let report = build_commander_set_cover(&entries, &config)?;
    let elapsed = start.elapsed();

    assert!(
        elapsed.as_secs_f64() < 5.0,
        "28k set cover exceeded 5s debug budget: {elapsed:?}"
    );
    assert_eq!(report.total_catalog_cards, 28_000);
    assert_eq!(report.total_unique_cards_covered, 28_000);
    assert_eq!(report.unique_coverage_bps, BPS_SCALE);
    assert_eq!(report.legality.verified_unique_cards, 28_000);
    assert_eq!(report.legality.singleton_violations, 0);
    assert_eq!(report.legality.color_identity_violations, 0);
    assert_eq!(report.legality.deck_size_violations, 0);
    assert_eq!(report.legality.pod_seat_violations, 0);
    assert!(report.uncovered_outliers.is_empty());
    assert!(report.pods_generated >= 50);
    assert_eq!(
        report.total_deck_slots_assigned,
        report.pods_generated * COMMANDER_POD_SEATS * 100
    );
    assert!(
        report.overlap_ratio_bps < 1_000,
        "expected low overlap ratio (<10%), got {} bps",
        report.overlap_ratio_bps
    );
    Ok(())
}

#[test]
fn full_28k_covers_all_23_layouts_and_all_12_mechanic_families() -> Result<(), FullCorpusError> {
    let config = SetCoverConfig::default();
    let entries = build_catalog_entries_from_scale(config.target_card_count, config.chunk_size);
    let report = build_commander_set_cover(&entries, &config)?;

    assert_eq!(report.layouts_covered, 23);
    for layout in ALL_LAYOUT_KEYS {
        let count = report.layout_coverage.get(layout).copied().unwrap_or(0);
        assert!(count > 0, "missing layout `{layout}` in set-cover output");
    }

    assert_eq!(report.families_covered, 12);
    for fam in ALL_MECHANIC_FAMILIES {
        let count = report
            .family_coverage
            .get(fam.as_str())
            .copied()
            .unwrap_or(0);
        assert!(
            count > 0,
            "missing mechanic family `{}` in set-cover output",
            fam.as_str()
        );
    }
    Ok(())
}

#[test]
fn companion_variant_cards_distribute_evenly_across_pods() -> Result<(), FullCorpusError> {
    let config = SetCoverConfig::default();
    let entries = build_catalog_entries_from_scale(config.target_card_count, config.chunk_size);
    let report = build_commander_set_cover(&entries, &config)?;

    assert!(report.total_companion_slots_assigned > 0);
    let counts: Vec<usize> = report
        .pods
        .iter()
        .map(|p| p.companion_ordinals.len())
        .collect();
    let min_c = counts.iter().copied().min().unwrap_or(0);
    let max_c = counts.iter().copied().max().unwrap_or(0);
    assert!(
        max_c - min_c <= 1,
        "companion distribution skewed: min={min_c}, max={max_c}"
    );
    Ok(())
}

#[test]
fn duplicate_card_names_respect_singleton_rule_across_pods() -> Result<(), FullCorpusError> {
    let mut entries = Vec::with_capacity(420);
    for idx in 0..420_usize {
        // Every card name appears twice across distinct ordinals.
        let canonical = idx % 210;
        entries.push(CatalogCardEntry {
            ordinal: idx,
            name: format!("Duplicate Card #{canonical:03}"),
            layout: "normal".to_owned(),
            color_identity: ColorMask::WHITE,
            primary_type_line: if canonical < 8 {
                "Legendary Creature — Knight".to_owned()
            } else {
                "Creature — Soldier".to_owned()
            },
            is_commander_candidate: canonical < 8,
            is_variant_companion: false,
            mechanic_families: vec![MechanicFamily::Trigger],
        });
    }
    let config = SetCoverConfig {
        target_card_count: entries.len(),
        chunk_size: 64,
        allow_anchor_commanders: true,
    };
    let report = build_commander_set_cover(&entries, &config)?;
    assert_eq!(report.legality.singleton_violations, 0);
    assert_eq!(report.legality.color_identity_violations, 0);
    assert_eq!(report.total_unique_cards_covered, 420);
    assert_eq!(report.unique_coverage_bps, BPS_SCALE);
    Ok(())
}

#[test]
fn restricted_catalog_reports_uncovered_color_identity_outliers() -> Result<(), FullCorpusError> {
    let mut entries = Vec::new();
    entries.push(CatalogCardEntry {
        ordinal: 0,
        name: "Mono White Captain".to_owned(),
        layout: "normal".to_owned(),
        color_identity: ColorMask::WHITE,
        primary_type_line: "Legendary Creature — Human".to_owned(),
        is_commander_candidate: true,
        is_variant_companion: false,
        mechanic_families: vec![MechanicFamily::Trigger],
    });
    for i in 1..105_usize {
        entries.push(CatalogCardEntry {
            ordinal: i,
            name: format!("White Soldier #{i:03}"),
            layout: "normal".to_owned(),
            color_identity: ColorMask::WHITE,
            primary_type_line: "Creature — Soldier".to_owned(),
            is_commander_candidate: false,
            is_variant_companion: false,
            mechanic_families: vec![MechanicFamily::Trigger],
        });
    }
    entries.push(CatalogCardEntry {
        ordinal: 105,
        name: "Prismatic Outlier".to_owned(),
        layout: "normal".to_owned(),
        color_identity: ColorMask::WUBRG,
        primary_type_line: "Sorcery".to_owned(),
        is_commander_candidate: false,
        is_variant_companion: false,
        mechanic_families: vec![MechanicFamily::AltCost],
    });

    let config = SetCoverConfig {
        target_card_count: entries.len(),
        chunk_size: 64,
        allow_anchor_commanders: false,
    };
    let report = build_commander_set_cover(&entries, &config)?;
    assert_eq!(report.legality.color_identity_violations, 0);
    assert_eq!(report.uncovered_outliers.len(), 1);
    assert_eq!(report.uncovered_outliers[0].name, "Prismatic Outlier");
    assert!(
        report.uncovered_outliers[0]
            .reason
            .contains("no_catalog_commander_covers_color_identity_WUBRG")
    );
    Ok(())
}

#[test]
fn legality_verifier_catches_singleton_and_color_violations() {
    let entries = vec![
        CatalogCardEntry {
            ordinal: 0,
            name: "Duplicate Token".to_owned(),
            layout: "normal".to_owned(),
            color_identity: ColorMask::RED,
            primary_type_line: "Creature — Goblin".to_owned(),
            is_commander_candidate: false,
            is_variant_companion: false,
            mechanic_families: vec![MechanicFamily::Trigger],
        },
        CatalogCardEntry {
            ordinal: 1,
            name: "Illegal Blue Spell".to_owned(),
            layout: "normal".to_owned(),
            color_identity: ColorMask::BLUE,
            primary_type_line: "Instant".to_owned(),
            is_commander_candidate: false,
            is_variant_companion: false,
            mechanic_families: vec![MechanicFamily::AltCost],
        },
    ];
    let bad_pod = SetCoverPod {
        pod_index: 0,
        seats: vec![CommanderDeckSlot {
            seat: 0,
            commander_name: "Mono Red Anchor".to_owned(),
            commander_ordinal: None,
            color_identity: ColorMask::RED,
            card_ordinals: vec![0, 0, 1],
            newly_covered_count: 2,
            overlap_count: 1,
        }],
        companion_ordinals: Vec::new(),
        archetype_pair: CommanderArchetypePair::ComboVsControl,
        seat_order: SeatOrder::Clockwise0123,
        political_mode: PoliticalMode::FreeForAllNeutral,
        mechanic_families_hit: vec![MechanicFamily::Trigger],
        pod_digest_hex: "0000000000000000".to_owned(),
    };
    let audit = verify_set_cover_legality(&entries, &[bad_pod]);
    assert_eq!(audit.pod_seat_violations, 1);
    assert_eq!(audit.deck_size_violations, 1);
    assert_eq!(audit.singleton_violations, 1);
    assert_eq!(audit.color_identity_violations, 1);
    assert_eq!(audit.verified_unique_cards, 2);
}

#[test]
fn empty_catalog_and_zero_chunk_fail_closed() {
    let err_empty = build_commander_set_cover(&[], &SetCoverConfig::default());
    assert!(matches!(err_empty, Err(FullCorpusError::EmptyCatalog)));

    let dummy = vec![CatalogCardEntry {
        ordinal: 0,
        name: "Sol".to_owned(),
        layout: "normal".to_owned(),
        color_identity: ColorMask::COLORLESS,
        primary_type_line: "Artifact".to_owned(),
        is_commander_candidate: false,
        is_variant_companion: false,
        mechanic_families: vec![MechanicFamily::ManaAbility],
    }];
    let bad_cfg = SetCoverConfig {
        target_card_count: 1,
        chunk_size: 0,
        allow_anchor_commanders: true,
    };
    let err_cfg = build_commander_set_cover(&dummy, &bad_cfg);
    assert!(matches!(
        err_cfg,
        Err(FullCorpusError::InvalidPodConfig { .. })
    ));
}

#[test]
fn pairwise_t2_covering_array_hits_100_pct_364_pairs_quickly() {
    let start = Instant::now();
    let report = generate_pairwise_t2_report(57);
    let elapsed = start.elapsed();

    assert!(
        elapsed.as_secs_f64() < 5.0,
        "pairwise generation exceeded 5s debug budget: {elapsed:?}"
    );
    assert_eq!(TOTAL_EXPECTED_PAIRS, 364);
    assert_eq!(report.verification.total_pairs, 364);
    assert_eq!(report.verification.covered_pairs, 364);
    assert_eq!(report.verification.coverage_bps, BPS_SCALE);
    assert!(report.verification.complete);
    assert!(report.verification.missing_pairs.is_empty());
    // Greedy t=2 covering array should stay compact relative to full 2,880 Cartesian product.
    assert!(
        report.total_cases >= 120 && report.total_cases <= 180,
        "unexpected pairwise row count: {}",
        report.total_cases
    );
    assert!(
        report.cases.iter().all(|c| c.target_pod_index < 57),
        "all pairwise target_pod_index values must be bounded by pod_count"
    );
}

#[test]
fn pairwise_t2_covers_all_four_seat_order_permutations() {
    let cases = generate_pairwise_t2_cases(4);
    let perms: BTreeSet<[u8; 4]> = cases.iter().map(|c| c.seat_permutation).collect();
    assert_eq!(perms.len(), 4);
    assert!(perms.contains(&[0, 1, 2, 3]));
    assert!(perms.contains(&[1, 2, 3, 0]));
    assert!(perms.contains(&[2, 3, 0, 1]));
    assert!(perms.contains(&[3, 0, 1, 2]));
}

#[test]
fn pairwise_verifier_reports_missing_pairs_when_truncated() {
    let mut cases = generate_pairwise_t2_cases(4);
    cases.truncate(5);
    let verification = verify_pairwise_t2_coverage(&cases);
    assert!(!verification.complete);
    assert!(verification.covered_pairs < TOTAL_EXPECTED_PAIRS);
    assert!(!verification.missing_pairs.is_empty());
    assert!(verification.coverage_bps < BPS_SCALE);
}

#[test]
fn set_cover_and_pairwise_are_strictly_deterministic() -> Result<(), FullCorpusError> {
    let config = SetCoverConfig::default();
    let entries = build_catalog_entries_from_scale(config.target_card_count, config.chunk_size);
    let sc_a = build_commander_set_cover(&entries, &config)?;
    let sc_b = build_commander_set_cover(&entries, &config)?;
    assert_eq!(sc_a.set_cover_digest_hex, sc_b.set_cover_digest_hex);
    assert_eq!(sc_a.pods_generated, sc_b.pods_generated);
    assert_eq!(sc_a.overlap_ratio_bps, sc_b.overlap_ratio_bps);

    let pw_a = generate_pairwise_t2_report(sc_a.pods_generated);
    let pw_b = generate_pairwise_t2_report(sc_b.pods_generated);
    assert_eq!(pw_a, pw_b);
    Ok(())
}

#[test]
fn color_mask_operations_and_formatting_work() {
    let wu = ColorMask::from_codes(["w", " U ", ""]);
    assert_eq!(wu.as_wubrg_string(), "WU");
    assert!(ColorMask::COLORLESS.is_subset_of(wu));
    assert!(ColorMask::WHITE.is_subset_of(wu));
    assert!(!ColorMask::RED.is_subset_of(wu));
    assert!(wu.is_subset_of(ColorMask::WUBRG));
    assert_eq!(ColorMask::COLORLESS.as_wubrg_string(), "C");
    assert_eq!(
        ColorMask::RED.union(ColorMask::GREEN).as_wubrg_string(),
        "RG"
    );
}

#[test]
fn showcase_completes_under_5s_debug_and_passes_committed_ratchet() {
    let start = Instant::now();
    let report = run_full_card_commander_corpus_showcase();
    let elapsed = start.elapsed();

    assert!(
        elapsed.as_secs_f64() < 5.0,
        "full showcase exceeded 5s debug budget: {elapsed:?}"
    );
    assert!(
        report.ratchet_result.passed,
        "committed ratchet failed: {:?}",
        report.ratchet_result.violations
    );
    assert_eq!(report.total_catalog_cards, 28_000);
    assert_eq!(report.total_unique_cards_covered, 28_000);
    assert_eq!(report.unique_coverage_bps, BPS_SCALE);
    assert_eq!(report.layouts_covered, 23);
    assert_eq!(report.families_covered, 12);
    assert_eq!(report.pairwise_pairs_covered, 364);
    assert_eq!(report.pairwise_coverage_bps, BPS_SCALE);
    assert_eq!(report.singleton_violations, 0);
    assert_eq!(report.color_identity_violations, 0);
    assert_eq!(report.deck_size_violations, 0);
    assert_eq!(report.pod_seat_violations, 0);
    assert!(report.uncovered_outliers.is_empty());
    assert_eq!(report.sample_pods.len(), 4);

    // Emit exact verified metrics in test stderr (--nocapture) for audit transparency.
    eprintln!(
        "METRICS cards={} pods={} deck_slots={} overlap_slots={} companion_slots={} overlap_bps={} pairwise_cases={} pairwise_pairs={} elapsed_ms={} sc_digest={} pw_digest={} report_digest={}",
        report.total_catalog_cards,
        report.pods_generated,
        report.total_deck_slots_assigned,
        report.overlap_deck_slots,
        report.total_companion_slots_assigned,
        report.overlap_ratio_bps,
        report.pairwise_cases_generated,
        report.pairwise_pairs_covered,
        elapsed.as_millis(),
        report.set_cover_digest_hex,
        report.pairwise_digest_hex,
        report.report_digest_hex,
    );
}

#[test]
fn showcase_digest_is_stable_across_runs() {
    let a = run_full_card_commander_corpus_showcase();
    let b = run_full_card_commander_corpus_showcase();
    assert_eq!(a.set_cover_digest_hex, b.set_cover_digest_hex);
    assert_eq!(a.pairwise_digest_hex, b.pairwise_digest_hex);
    assert_eq!(a.report_digest_hex, b.report_digest_hex);
}

#[test]
fn showcase_json_roundtrips_cleanly() -> Result<(), FullCorpusError> {
    let json = run_full_card_commander_corpus_showcase_json();
    let decoded: FullCardCommanderCorpusReport = serde_json::from_str(&json)?;
    assert_eq!(decoded.total_unique_cards_covered, 28_000);
    assert_eq!(decoded.layouts_covered, 23);
    assert_eq!(decoded.families_covered, 12);
    assert_eq!(decoded.pairwise_pairs_covered, 364);
    assert!(decoded.ratchet_result.passed);
    assert_eq!(decoded.report_digest_hex.len(), 16);
    Ok(())
}

#[test]
fn committed_ratchet_loads_and_matches_exact_showcase_floors() -> Result<(), FullCorpusError> {
    let ratchet = load_committed_commander_ratchet()?;
    let report = run_full_card_commander_corpus_showcase();
    assert_eq!(ratchet.schema_version, 1);
    assert!(ratchet.total_unique_cards_covered >= 28_000);
    assert_eq!(ratchet.layouts_covered, 23);
    assert_eq!(ratchet.families_covered, 12);
    assert_eq!(ratchet.pairwise_pairs_covered, 364);
    assert_eq!(ratchet.min_unique_coverage_bps, BPS_SCALE);
    assert_eq!(ratchet.min_pairwise_coverage_bps, BPS_SCALE);
    assert_eq!(ratchet.max_uncovered_outliers, 0);
    assert_eq!(ratchet.pods_generated, report.pods_generated);
    Ok(())
}

#[test]
fn ratchet_fails_closed_on_every_regression_axis() {
    let ratchet = CommanderCorpusRatchet {
        schema_version: 1,
        total_unique_cards_covered: 28_000,
        pods_generated: 57,
        pairwise_pairs_covered: 364,
        layouts_covered: 23,
        families_covered: 12,
        min_unique_coverage_bps: 10_000,
        min_pairwise_coverage_bps: 10_000,
        max_uncovered_outliers: 0,
    };
    let ok_metrics = CommanderRatchetMetrics {
        total_unique_cards_covered: 28_000,
        pods_generated: 57,
        pairwise_pairs_covered: 364,
        layouts_covered: 23,
        families_covered: 12,
        unique_coverage_bps: 10_000,
        pairwise_coverage_bps: 10_000,
        uncovered_outliers: 0,
    };
    assert!(enforce_commander_ratchet(&ratchet, &ok_metrics).is_ok());

    let regressions = [
        CommanderRatchetMetrics {
            total_unique_cards_covered: 27_999,
            ..ok_metrics
        },
        CommanderRatchetMetrics {
            pods_generated: 56,
            ..ok_metrics
        },
        CommanderRatchetMetrics {
            pairwise_pairs_covered: 363,
            ..ok_metrics
        },
        CommanderRatchetMetrics {
            layouts_covered: 22,
            ..ok_metrics
        },
        CommanderRatchetMetrics {
            families_covered: 11,
            ..ok_metrics
        },
        CommanderRatchetMetrics {
            unique_coverage_bps: 9_999,
            ..ok_metrics
        },
        CommanderRatchetMetrics {
            pairwise_coverage_bps: 9_999,
            ..ok_metrics
        },
        CommanderRatchetMetrics {
            uncovered_outliers: 1,
            ..ok_metrics
        },
    ];
    for regressed in regressions {
        let res = enforce_commander_ratchet(&ratchet, &regressed);
        assert!(
            matches!(res, Err(FullCorpusError::RatchetRegression { .. })),
            "expected RatchetRegression for {regressed:?}, got {res:?}"
        );
    }
}

#[test]
fn invalid_ratchet_json_fails_closed() {
    let bad_schema = r#"{
        "schema_version": 0,
        "total_unique_cards_covered": 28000,
        "pods_generated": 57,
        "pairwise_pairs_covered": 364,
        "layouts_covered": 23,
        "families_covered": 12,
        "min_unique_coverage_bps": 10000,
        "min_pairwise_coverage_bps": 10000,
        "max_uncovered_outliers": 0
    }"#;
    assert!(matches!(
        parse_commander_ratchet_json(bad_schema),
        Err(FullCorpusError::InvalidRatchet { .. })
    ));

    let bad_layouts = r#"{
        "schema_version": 1,
        "total_unique_cards_covered": 28000,
        "pods_generated": 57,
        "pairwise_pairs_covered": 364,
        "layouts_covered": 22,
        "families_covered": 12,
        "min_unique_coverage_bps": 10000,
        "min_pairwise_coverage_bps": 10000,
        "max_uncovered_outliers": 0
    }"#;
    assert!(matches!(
        parse_commander_ratchet_json(bad_layouts),
        Err(FullCorpusError::InvalidRatchet { .. })
    ));

    let bad_bps = r#"{
        "schema_version": 1,
        "total_unique_cards_covered": 28000,
        "pods_generated": 57,
        "pairwise_pairs_covered": 364,
        "layouts_covered": 23,
        "families_covered": 12,
        "min_unique_coverage_bps": 10001,
        "min_pairwise_coverage_bps": 10000,
        "max_uncovered_outliers": 0
    }"#;
    assert!(matches!(
        parse_commander_ratchet_json(bad_bps),
        Err(FullCorpusError::InvalidRatchet { .. })
    ));
}

#[test]
fn ratio_bps_uses_conservative_floor_and_handles_zero_denominator() {
    assert_eq!(ratio_bps(0, 0), 0);
    assert_eq!(ratio_bps(1, 0), 0);
    assert_eq!(ratio_bps(1, 3), 3_333);
    assert_eq!(ratio_bps(2, 3), 6_666);
    assert_eq!(ratio_bps(28_000, 28_000), BPS_SCALE);
    assert_eq!(ratio_bps(30_000, 28_000), BPS_SCALE);
}

#[test]
fn showcase_records_ecosystem_anchor_constants() {
    let report = run_full_card_commander_corpus_showcase();
    assert_eq!(report.commander_starting_life, 40);
    assert_eq!(report.commander_deck_size, 100);
    assert_eq!(report.tournament_formats_supported, 14);
    assert_eq!(report.rules_audit_min_fixtures, 108);
    assert_eq!(report.qa_soak_axes_count, 11);
}
