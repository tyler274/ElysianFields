//! Integration tests for `ef-commander-permutation-matrix`.

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_permutation_matrix::{
    BPS_SCALE, CommanderPermutationMatrixReport, MechanicAxis, ORDERED_T2_PAIR_COUNT,
    OracleDivergenceKind, OracleEngine, PermutationMatrixError, PermutationRatchetMetrics,
    PoliticsSubmode, SeatRotation, TARGETED_T3_TRIPLE_COUNT, UNORDERED_T2_PAIR_COUNT,
    collect_corpus_bridge_summary, collect_xmage_oracle_bridge_summary, compare_state_snapshots,
    digest_t2_matrix, digest_t3_triples, divergence_kind_slug, enforce_permutation_ratchet,
    evaluate_permutation_ratchet, generate_t2_matrix, generate_targeted_t3_triples,
    load_committed_permutation_ratchet, map_trace_source, parse_permutation_ratchet_json,
    run_commander_permutation_matrix_showcase, run_commander_permutation_matrix_showcase_json,
    run_divergence_detection_self_test, validate_pair_case, verify_bundled_cross_log_parity,
    verify_case_against_oracles, verify_corpus_report_json, verify_matrix_oracle_parity,
    verify_t2_coverage, verify_t3_coverage,
};
use ef_xmage_log_oracle::{DivergenceKind, TraceSourceKind};

fn passing_metrics() -> PermutationRatchetMetrics {
    PermutationRatchetMetrics {
        axes_covered: MechanicAxis::COUNT,
        unordered_t2_pairs_covered: UNORDERED_T2_PAIR_COUNT,
        ordered_t2_pairs_covered: ORDERED_T2_PAIR_COUNT,
        targeted_t3_triples_covered: TARGETED_T3_TRIPLE_COUNT,
        politics_submodes_covered: PoliticsSubmode::COUNT,
        oracle_engines_verified: OracleEngine::PRIMARY_PARITY.len(),
        t2_coverage_bps: BPS_SCALE,
        t3_coverage_bps: BPS_SCALE,
        oracle_parity_bps: BPS_SCALE,
        unverified_mismatches: 0,
    }
}

#[test]
fn all_twelve_mechanics_axes_are_unique_and_cr_anchored() {
    let mut slugs = BTreeSet::new();
    let mut indices = BTreeSet::new();

    for axis in MechanicAxis::ALL {
        assert!(
            slugs.insert(axis.as_str()),
            "duplicate slug {}",
            axis.as_str()
        );
        assert!(
            indices.insert(axis.index()),
            "duplicate index {}",
            axis.index()
        );
        assert!(
            axis.primary_cr().starts_with("CR "),
            "missing CR prefix for {}",
            axis.as_str()
        );
    }

    assert_eq!(slugs.len(), 12);
    assert_eq!(indices.len(), 12);
    assert!(slugs.contains("4p_politics"));
    assert!(slugs.contains("morph_manifest"));
    assert!(slugs.contains("layer_conflict"));
}

#[test]
fn t2_matrix_achieves_complete_unordered_and_ordered_coverage() {
    let cases = generate_t2_matrix();
    assert_eq!(cases.len(), ORDERED_T2_PAIR_COUNT);
    assert_eq!(UNORDERED_T2_PAIR_COUNT, 66);
    assert_eq!(ORDERED_T2_PAIR_COUNT, 132);

    for case in &cases {
        validate_pair_case(case).expect("every generated t=2 case must satisfy invariants");
    }

    let verification = verify_t2_coverage(&cases);
    assert!(verification.complete);
    assert_eq!(verification.unordered_pairs_covered, 66);
    assert_eq!(verification.unordered_coverage_bps, BPS_SCALE);
    assert_eq!(verification.ordered_pairs_covered, 132);
    assert_eq!(verification.ordered_coverage_bps, BPS_SCALE);
    assert!(verification.missing_ordered_pairs.is_empty());
}

#[test]
fn t2_matrix_includes_both_stack_orders_for_every_axis_pair() {
    let cases = generate_t2_matrix();
    let pairs: BTreeSet<(MechanicAxis, MechanicAxis)> = cases
        .iter()
        .map(|c| (c.primary_axis, c.secondary_axis))
        .collect();

    for a in MechanicAxis::ALL {
        for b in MechanicAxis::ALL {
            if a != b {
                assert!(pairs.contains(&(a, b)), "missing ({a:?}, {b:?})");
                assert!(pairs.contains(&(b, a)), "missing reverse ({b:?}, {a:?})");
            }
        }
    }
}

#[test]
fn t2_matrix_covers_all_four_politics_submodes_and_seat_rotations() {
    let cases = generate_t2_matrix();
    let submodes: BTreeSet<PoliticsSubmode> =
        cases.iter().filter_map(|c| c.politics_submode).collect();
    let rotations: BTreeSet<SeatRotation> = cases.iter().map(|c| c.seat_rotation).collect();

    assert_eq!(submodes.len(), PoliticsSubmode::COUNT);
    assert!(submodes.contains(&PoliticsSubmode::Goad));
    assert!(submodes.contains(&PoliticsSubmode::Monarch));
    assert!(submodes.contains(&PoliticsSubmode::Initiative));
    assert!(submodes.contains(&PoliticsSubmode::Vote));
    assert_eq!(rotations.len(), SeatRotation::ALL.len());
}

#[test]
fn t2_verifier_detects_missing_pair_regression() {
    let mut cases = generate_t2_matrix();
    let removed = cases.pop().expect("non-empty t=2 matrix");
    let verification = verify_t2_coverage(&cases);

    assert!(!verification.complete);
    assert_eq!(
        verification.ordered_pairs_covered,
        ORDERED_T2_PAIR_COUNT - 1
    );
    assert!(verification.ordered_coverage_bps < BPS_SCALE);
    assert_eq!(
        verification.missing_ordered_pairs,
        vec![[removed.primary_axis, removed.secondary_axis]]
    );
}

#[test]
fn validate_pair_case_rejects_invalid_structures() {
    let valid = generate_t2_matrix().remove(0);

    let mut self_pair = valid.clone();
    self_pair.secondary_axis = self_pair.primary_axis;
    assert!(matches!(
        validate_pair_case(&self_pair),
        Err(PermutationMatrixError::InvalidCase { .. })
    ));

    let mut unsorted = valid.clone();
    unsorted.unordered_key = [unsorted.unordered_key[1], unsorted.unordered_key[0]];
    assert!(matches!(
        validate_pair_case(&unsorted),
        Err(PermutationMatrixError::InvalidCase { .. })
    ));

    let mut no_cr = valid;
    no_cr.cr_citations.clear();
    assert!(matches!(
        validate_pair_case(&no_cr),
        Err(PermutationMatrixError::InvalidCase { .. })
    ));
}

#[test]
fn targeted_t3_triples_cover_all_twelve_axes_and_politics_submodes() {
    let triples = generate_targeted_t3_triples();
    assert_eq!(triples.len(), TARGETED_T3_TRIPLE_COUNT);

    let verification = verify_t3_coverage(&triples);
    assert!(verification.complete);
    assert_eq!(verification.triples_covered, 24);
    assert_eq!(verification.coverage_bps, BPS_SCALE);
    assert_eq!(verification.axes_covered, 12);
    assert_eq!(verification.per_politics_submode_counts.len(), 4);

    for axis in MechanicAxis::ALL {
        let count = verification
            .per_axis_counts
            .get(axis.as_str())
            .copied()
            .unwrap_or(0);
        assert!(
            count >= 3,
            "axis {} should appear in >= 3 targeted t=3 triples, got {count}",
            axis.as_str()
        );
    }
}

#[test]
fn t3_verifier_rejects_duplicate_or_unsorted_triples() {
    let mut triples = generate_targeted_t3_triples();
    let dup = triples[0].clone();
    triples[1] = dup;
    let verification = verify_t3_coverage(&triples);
    assert!(!verification.complete);
    assert_eq!(verification.triples_covered, TARGETED_T3_TRIPLE_COUNT - 1);
    assert!(verification.coverage_bps < BPS_SCALE);

    let mut unsorted = generate_targeted_t3_triples();
    unsorted[0].axes.swap(0, 2);
    let verification = verify_t3_coverage(&unsorted);
    assert!(!verification.complete);
    assert_eq!(verification.triples_covered, TARGETED_T3_TRIPLE_COUNT - 1);
}

#[test]
fn subgame_cases_model_depth_and_cr_727_life_halving() {
    let cases = generate_t2_matrix();
    let subgame_cases: Vec<_> = cases
        .iter()
        .filter(|c| {
            c.primary_axis == MechanicAxis::Subgame || c.secondary_axis == MechanicAxis::Subgame
        })
        .collect();
    assert_eq!(subgame_cases.len(), 22);

    for case in subgame_cases {
        assert_eq!(case.expected_state.subgame_depth, 1);
        let rival = usize::from(case.seat_permutation[1]);
        assert!(
            case.expected_state.life_totals[rival] <= 20,
            "CR 727.4 return should halve rival life total in {}",
            case.case_id
        );
        assert!(case.expected_state.loop_guarded);
    }
}

#[test]
fn commander_tax_and_politics_states_match_rules_semantics() {
    let cases = generate_t2_matrix();
    for case in &cases {
        let lead = usize::from(case.seat_permutation[0]);
        if case.primary_axis == MechanicAxis::CommanderTax
            || case.secondary_axis == MechanicAxis::CommanderTax
        {
            assert_eq!(case.expected_state.command_zone_tax[lead], 2);
        }
        if case.politics_submode == Some(PoliticsSubmode::Monarch) {
            assert_eq!(
                case.expected_state.monarch_seat,
                Some(case.seat_permutation[0])
            );
        }
        if case.politics_submode == Some(PoliticsSubmode::Initiative) {
            assert_eq!(
                case.expected_state.initiative_seat,
                Some(case.seat_permutation[0])
            );
        }
    }
}

#[test]
fn matrix_oracle_parity_passes_across_xmage_forge_and_mtgo() {
    let t2 = generate_t2_matrix();
    let t3 = generate_targeted_t3_triples();
    let (records, summary) = verify_matrix_oracle_parity(&t2, &t3);

    assert_eq!(
        records.len(),
        ORDERED_T2_PAIR_COUNT + TARGETED_T3_TRIPLE_COUNT
    );
    assert_eq!(summary.total_cases_checked, 156);
    assert_eq!(summary.total_oracle_checks, 156 * 3);
    assert_eq!(summary.matched_oracle_checks, 156 * 3);
    assert_eq!(summary.unverified_mismatches, 0);
    assert_eq!(summary.parity_bps, BPS_SCALE);
    assert_eq!(summary.engines_verified, 3);
    assert_eq!(summary.per_engine_matches.get("xmage"), Some(&156));
    assert_eq!(summary.per_engine_matches.get("forge"), Some(&156));
    assert_eq!(summary.per_engine_matches.get("mtgo"), Some(&156));
}

#[test]
fn divergence_self_test_catches_injected_mtgo_life_mismatch() {
    let div = run_divergence_detection_self_test().expect("must catch deliberate divergence");
    assert_eq!(div.kind, OracleDivergenceKind::LifeTotalMismatch);
    assert_eq!(div.slot, "life_totals");
    assert_eq!(div.expected, "[40, 37, 40, 40]");
    assert_eq!(div.observed, "[40, 36, 40, 40]");
}

#[test]
fn compare_state_snapshots_reports_all_mismatch_categories() {
    let base = generate_t2_matrix().remove(0).expected_state;
    assert!(compare_state_snapshots(&base, &base).is_none());

    let mut tax = base.clone();
    tax.command_zone_tax[0] += 2;
    assert_eq!(
        compare_state_snapshots(&base, &tax).map(|d| d.kind),
        Some(OracleDivergenceKind::CommanderTaxMismatch)
    );

    let mut perm = base.clone();
    perm.permanent_count += 1;
    assert_eq!(
        compare_state_snapshots(&base, &perm).map(|d| d.kind),
        Some(OracleDivergenceKind::PermanentCountMismatch)
    );

    let mut phased = base.clone();
    phased.phased_out_count += 1;
    assert_eq!(
        compare_state_snapshots(&base, &phased).map(|d| d.kind),
        Some(OracleDivergenceKind::PhasedOutCountMismatch)
    );

    let mut monarch = base.clone();
    monarch.monarch_seat = Some(2);
    assert_eq!(
        compare_state_snapshots(&base, &monarch).map(|d| d.kind),
        Some(OracleDivergenceKind::MonarchMismatch)
    );

    let mut initiative = base.clone();
    initiative.initiative_seat = Some(3);
    assert_eq!(
        compare_state_snapshots(&base, &initiative).map(|d| d.kind),
        Some(OracleDivergenceKind::InitiativeMismatch)
    );

    let mut depth = base.clone();
    depth.subgame_depth = 2;
    assert_eq!(
        compare_state_snapshots(&base, &depth).map(|d| d.kind),
        Some(OracleDivergenceKind::SubgameDepthMismatch)
    );

    let mut loop_guard = base.clone();
    loop_guard.loop_guarded = false;
    assert_eq!(
        compare_state_snapshots(&base, &loop_guard).map(|d| d.kind),
        Some(OracleDivergenceKind::LoopGuardMismatch)
    );

    let mut obs = BTreeMap::new();
    obs.insert(OracleEngine::Forge, tax);
    let record = verify_case_against_oracles("forge_tax_drift", &base, &obs);
    assert!(!record.all_matched);
}

#[test]
fn corpus_bridge_matches_committed_28k_and_364_pair_array() {
    let summary = collect_corpus_bridge_summary().expect("corpus bridge must succeed");
    assert!(summary.complete);
    assert_eq!(summary.ratchet_unique_cards_covered, 28_000);
    assert_eq!(summary.ratchet_pods_generated, 57);
    assert_eq!(summary.corpus_pairwise_pairs_covered, 364);
    assert_eq!(summary.corpus_pairwise_pairs_total, 364);
    assert_eq!(summary.corpus_pairwise_coverage_bps, BPS_SCALE);
    assert_eq!(summary.corpus_pairwise_digest_hex.len(), 16);
}

#[test]
fn xmage_oracle_bridge_verifies_cross_log_parity_and_divergence() {
    let summary = collect_xmage_oracle_bridge_summary().expect("xmage bridge must succeed");
    assert_eq!(summary.fixtures_parsed, 6);
    assert!(summary.total_events > 0);
    assert!(summary.total_assertions > 0);
    assert_eq!(summary.xmage_scenarios_transpiled, 2);
    assert!(summary.cross_log_parity_passed);
    assert!(summary.divergence_detection_verified);
    assert!(summary.sample_first_divergence.is_some());
}

#[test]
fn direct_cross_log_parity_helper_checks_bundled_fixtures() {
    let (parity_ok, first_div) =
        verify_bundled_cross_log_parity().expect("direct log parity helper must succeed");
    assert!(parity_ok);
    assert!(
        first_div
            .as_deref()
            .is_some_and(|s| s.starts_with("life_total:")),
        "expected life_total divergence, got {first_div:?}"
    );
}

#[test]
fn bridge_enum_mappers_cover_all_xmage_variants() {
    assert_eq!(
        map_trace_source(TraceSourceKind::XmageSinglePlayer),
        Some(OracleEngine::Xmage)
    );
    assert_eq!(
        map_trace_source(TraceSourceKind::XmageMultiPlayer),
        Some(OracleEngine::Xmage)
    );
    assert_eq!(
        map_trace_source(TraceSourceKind::CardForge),
        Some(OracleEngine::Forge)
    );
    assert_eq!(
        map_trace_source(TraceSourceKind::MtgoMort),
        Some(OracleEngine::Mtgo)
    );
    assert_eq!(
        map_trace_source(TraceSourceKind::Cockatrice),
        Some(OracleEngine::Cockatrice)
    );
    assert_eq!(map_trace_source(TraceSourceKind::NativeEngine), None);

    assert_eq!(
        divergence_kind_slug(DivergenceKind::LifeTotal),
        "life_total"
    );
    assert_eq!(
        divergence_kind_slug(DivergenceKind::ZoneCount),
        "zone_count"
    );
    assert_eq!(
        divergence_kind_slug(DivergenceKind::PermanentCount),
        "permanent_count"
    );
    assert_eq!(
        divergence_kind_slug(DivergenceKind::CounterCount),
        "counter_count"
    );
    assert_eq!(
        divergence_kind_slug(DivergenceKind::PowerToughness),
        "power_toughness"
    );
    assert_eq!(divergence_kind_slug(DivergenceKind::Winner), "winner");
    assert_eq!(
        divergence_kind_slug(DivergenceKind::Elimination),
        "elimination"
    );

    assert!(verify_corpus_report_json("{not json").is_err());
}

#[test]
fn committed_permutation_ratchet_loads_with_strict_floors() {
    let ratchet = load_committed_permutation_ratchet().expect("committed ratchet must parse");
    assert_eq!(ratchet.schema_version, 1);
    assert_eq!(ratchet.axes_covered, 12);
    assert_eq!(ratchet.unordered_t2_pairs_covered, 66);
    assert_eq!(ratchet.ordered_t2_pairs_covered, 132);
    assert_eq!(ratchet.targeted_t3_triples_covered, 24);
    assert_eq!(ratchet.politics_submodes_covered, 4);
    assert_eq!(ratchet.oracle_engines_verified, 3);
    assert_eq!(ratchet.min_t2_coverage_bps, BPS_SCALE);
    assert_eq!(ratchet.min_t3_coverage_bps, BPS_SCALE);
    assert_eq!(ratchet.min_oracle_parity_bps, BPS_SCALE);
    assert_eq!(ratchet.max_unverified_mismatches, 0);

    let ok = evaluate_permutation_ratchet(&ratchet, &passing_metrics());
    assert!(ok.passed);
    assert!(ok.violations.is_empty());
}

#[test]
fn parse_permutation_ratchet_json_rejects_malformed_configs() {
    let bad_schema = r#"{
        "schema_version": 0,
        "axes_covered": 12,
        "unordered_t2_pairs_covered": 66,
        "ordered_t2_pairs_covered": 132,
        "targeted_t3_triples_covered": 24,
        "politics_submodes_covered": 4,
        "oracle_engines_verified": 3,
        "min_t2_coverage_bps": 10000,
        "min_t3_coverage_bps": 10000,
        "min_oracle_parity_bps": 10000,
        "max_unverified_mismatches": 0
    }"#;
    assert!(matches!(
        parse_permutation_ratchet_json(bad_schema),
        Err(PermutationMatrixError::InvalidRatchet { .. })
    ));

    let bad_axes = bad_schema
        .replace("\"schema_version\": 0", "\"schema_version\": 1")
        .replace("\"axes_covered\": 12", "\"axes_covered\": 11");
    assert!(matches!(
        parse_permutation_ratchet_json(&bad_axes),
        Err(PermutationMatrixError::InvalidRatchet { .. })
    ));

    let bad_bps = bad_schema
        .replace("\"schema_version\": 0", "\"schema_version\": 1")
        .replace(
            "\"min_t2_coverage_bps\": 10000",
            "\"min_t2_coverage_bps\": 10001",
        );
    assert!(matches!(
        parse_permutation_ratchet_json(&bad_bps),
        Err(PermutationMatrixError::InvalidRatchet { .. })
    ));
}

#[test]
fn enforce_permutation_ratchet_rejects_every_regression_vector() {
    let ratchet = load_committed_permutation_ratchet().expect("committed ratchet must parse");

    let mut dropped_t2 = passing_metrics();
    dropped_t2.ordered_t2_pairs_covered -= 1;
    dropped_t2.t2_coverage_bps = 9_924;
    assert!(matches!(
        enforce_permutation_ratchet(&ratchet, &dropped_t2),
        Err(PermutationMatrixError::RatchetRegression { .. })
    ));

    let mut dropped_t3 = passing_metrics();
    dropped_t3.targeted_t3_triples_covered -= 1;
    assert!(matches!(
        enforce_permutation_ratchet(&ratchet, &dropped_t3),
        Err(PermutationMatrixError::RatchetRegression { .. })
    ));

    let mut dropped_parity = passing_metrics();
    dropped_parity.oracle_parity_bps = 9_999;
    assert!(matches!(
        enforce_permutation_ratchet(&ratchet, &dropped_parity),
        Err(PermutationMatrixError::RatchetRegression { .. })
    ));

    let mut mismatch = passing_metrics();
    mismatch.unverified_mismatches = 1;
    assert!(matches!(
        enforce_permutation_ratchet(&ratchet, &mismatch),
        Err(PermutationMatrixError::RatchetRegression { .. })
    ));
}

#[test]
fn deterministic_digests_replay_bit_exactly() {
    let t2_a = generate_t2_matrix();
    let t2_b = generate_t2_matrix();
    assert_eq!(digest_t2_matrix(&t2_a), digest_t2_matrix(&t2_b));

    let t3_a = generate_targeted_t3_triples();
    let t3_b = generate_targeted_t3_triples();
    assert_eq!(digest_t3_triples(&t3_a), digest_t3_triples(&t3_b));

    let r1 = run_commander_permutation_matrix_showcase();
    let r2 = run_commander_permutation_matrix_showcase();
    assert_eq!(r1.t2_digest_hex, r2.t2_digest_hex);
    assert_eq!(r1.t3_digest_hex, r2.t3_digest_hex);
    assert_eq!(r1.report_digest_hex, r2.report_digest_hex);
    assert_eq!(
        r1.oracle_parity.parity_digest_hex,
        r2.oracle_parity.parity_digest_hex
    );
}

#[test]
fn showcase_json_round_trips_and_passes_all_gates() {
    let json_a = run_commander_permutation_matrix_showcase_json();
    let json_b = run_commander_permutation_matrix_showcase_json();
    assert_eq!(json_a, json_b);

    let report: CommanderPermutationMatrixReport =
        serde_json::from_str(&json_a).expect("showcase JSON must deserialize cleanly");
    assert!(report.all_passed);
    assert!(report.ratchet_result.passed);
    assert!(report.t2_verification.complete);
    assert!(report.t3_verification.complete);
    assert_eq!(report.oracle_parity.unverified_mismatches, 0);
    assert!(report.divergence_self_test_caught.is_some());
    assert!(report.corpus_bridge.complete);
    assert!(report.xmage_oracle_bridge.cross_log_parity_passed);
    assert!(report.xmage_oracle_bridge.divergence_detection_verified);
}
