#![forbid(unsafe_code)]
//! Integration QA tests for 4-player Commander full-corpus deck coverage,
//! accounting bounds, pairwise `t=2` permutation determinism, card-family
//! invariants, and fail-closed validation on invalid/empty entries.

use ef_commander_full_corpus::{
    ALL_LAYOUT_KEYS, ALL_MECHANIC_FAMILIES, BPS_SCALE, COMMANDER_POD_SEATS, CorpusIndexBoundsError,
    FullCorpusError, MAX_CORPUS_BATCH_LEN, SetCoverConfig, TOTAL_EXPECTED_PAIRS,
    build_catalog_entries_from_scale, build_commander_set_cover, clamp_corpus_page_pure,
    corpus_coverage_bps_pure, effective_batch_limit_pure, generate_pairwise_t2_cases,
    validate_unique_corpus_batch, verify_pairwise_t2_coverage,
};

#[test]
fn corpus_accounting_bounds_and_fail_closed_validation() {
    assert_eq!(effective_batch_limit_pure(0), 1);
    assert_eq!(
        effective_batch_limit_pure(MAX_CORPUS_BATCH_LEN + 99),
        MAX_CORPUS_BATCH_LEN
    );

    let full_clamp = clamp_corpus_page_pure(250, usize::MAX, usize::MAX, usize::MAX);
    assert_eq!(full_clamp.offset, 250);
    assert_eq!(full_clamp.len, 0);
    assert_eq!(full_clamp.end(), 250);

    let tail = clamp_corpus_page_pure(100, 95, 20, 64);
    assert_eq!(tail.offset, 95);
    assert_eq!(tail.len, 5);
    assert_eq!(tail.end(), 100);

    assert_eq!(
        corpus_coverage_bps_pure(0, 0),
        Err(CorpusIndexBoundsError::ZeroTotal)
    );
    assert_eq!(
        corpus_coverage_bps_pure(101, 100),
        Err(CorpusIndexBoundsError::CoveredExceedsTotal {
            covered: 101,
            total: 100,
        })
    );
    assert_eq!(corpus_coverage_bps_pure(0, 100), Ok(0));
    assert_eq!(
        corpus_coverage_bps_pure(50, 100),
        Ok((BPS_SCALE / 2) as u16)
    );
    assert_eq!(corpus_coverage_bps_pure(100, 100), Ok(BPS_SCALE as u16));

    // Empty batch is accepted as 0 unique entries; duplicates and oversize fail closed.
    assert_eq!(validate_unique_corpus_batch(&[], 16), Ok(0));
    assert_eq!(validate_unique_corpus_batch(&[10, 20, 30], 16), Ok(3));
    assert_eq!(
        validate_unique_corpus_batch(&[10, 20, 10], 16),
        Err(CorpusIndexBoundsError::DuplicateEntryId { id: 10 })
    );
    assert_eq!(
        validate_unique_corpus_batch(&[1, 2, 3, 4], 3),
        Err(CorpusIndexBoundsError::BatchTooLarge { len: 4, max: 3 })
    );
}

#[test]
fn pairwise_t2_permutations_are_deterministic_and_complete() {
    let cases_a = generate_pairwise_t2_cases(4);
    let cases_b = generate_pairwise_t2_cases(4);
    assert!(!cases_a.is_empty());
    assert_eq!(
        cases_a, cases_b,
        "pairwise t=2 generation must be deterministic"
    );

    let verification = verify_pairwise_t2_coverage(&cases_a);
    assert_eq!(verification.total_pairs, TOTAL_EXPECTED_PAIRS);
    assert_eq!(verification.covered_pairs, TOTAL_EXPECTED_PAIRS);
    assert!(verification.complete);
    assert!(verification.missing_pairs.is_empty());
    assert_eq!(verification.coverage_bps, BPS_SCALE);
}

#[test]
fn commander_set_cover_and_family_coverage_invariants() -> Result<(), FullCorpusError> {
    let config = SetCoverConfig::default();
    let entries = build_catalog_entries_from_scale(config.target_card_count, config.chunk_size);
    let report_a = build_commander_set_cover(&entries, &config)?;
    let report_b = build_commander_set_cover(&entries, &config)?;
    assert_eq!(report_a, report_b, "set-cover output must be deterministic");

    // Empty catalog input fails closed.
    assert!(build_commander_set_cover(&[], &config).is_err());

    // Exact deck-slot and coverage basis-point accounting.
    assert_eq!(report_a.total_catalog_cards, 28_000);
    assert_eq!(report_a.total_unique_cards_covered, 28_000);
    assert_eq!(
        u32::from(
            corpus_coverage_bps_pure(
                report_a.total_unique_cards_covered as u64,
                report_a.total_catalog_cards as u64,
            )
            .expect("valid coverage bps")
        ),
        report_a.unique_coverage_bps
    );
    assert_eq!(report_a.unique_coverage_bps, BPS_SCALE);
    assert_eq!(
        report_a.total_deck_slots_assigned,
        report_a.pods_generated * COMMANDER_POD_SEATS * 100
    );
    assert!(report_a.uncovered_outliers.is_empty());

    // Zero legality violations across every generated 4-player pod.
    assert_eq!(report_a.legality.singleton_violations, 0);
    assert_eq!(report_a.legality.color_identity_violations, 0);
    assert_eq!(report_a.legality.deck_size_violations, 0);
    assert_eq!(report_a.legality.pod_seat_violations, 0);

    // Every layout key and every mechanic family is represented.
    assert_eq!(report_a.layouts_covered, ALL_LAYOUT_KEYS.len());
    for layout in ALL_LAYOUT_KEYS {
        assert!(
            report_a.layout_coverage.get(layout).copied().unwrap_or(0) > 0,
            "missing layout `{layout}`"
        );
    }
    assert_eq!(report_a.families_covered, ALL_MECHANIC_FAMILIES.len());
    for fam in ALL_MECHANIC_FAMILIES {
        assert!(
            report_a
                .family_coverage
                .get(fam.as_str())
                .copied()
                .unwrap_or(0)
                > 0,
            "missing mechanic family `{}`",
            fam.as_str()
        );
    }
    Ok(())
}
