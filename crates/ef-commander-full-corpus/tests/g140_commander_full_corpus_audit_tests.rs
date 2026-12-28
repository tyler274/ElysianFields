#![forbid(unsafe_code)]

use ef_commander_full_corpus::{
    FullCorpusError, MAX_SET_COVER_CARD_COUNT, SetCoverConfig, build_catalog_entries_from_scale,
    build_commander_set_cover, evaluate_commander_ratchet, load_committed_commander_ratchet,
    ratio_bps,
};

#[test]
fn set_cover_caps_catalog_materialization_and_rejects_oversized_or_zero_chunk() {
    let entries = build_catalog_entries_from_scale(20, 0);
    assert_eq!(entries.len(), 20);

    let zero_chunk = SetCoverConfig {
        target_card_count: 20,
        chunk_size: 0,
        allow_anchor_commanders: true,
    };
    assert!(matches!(
        build_commander_set_cover(&entries, &zero_chunk),
        Err(FullCorpusError::InvalidPodConfig { .. })
    ));

    let empty: Vec<_> = Vec::new();
    assert!(matches!(
        build_commander_set_cover(&empty, &SetCoverConfig::default()),
        Err(FullCorpusError::EmptyCatalog)
    ));

    // Verify constant cap stays sane and strictly above the 28k canonical catalog.
    const {
        assert!(MAX_SET_COVER_CARD_COUNT >= 28_000);
    }
}

#[test]
fn ratio_bps_and_ratchet_guard_zero_denominator_and_overflow() {
    assert_eq!(ratio_bps(10, 0), 0);
    assert_eq!(ratio_bps(usize::MAX, 1), 10_000);
    assert_eq!(ratio_bps(1, 2), 5_000);

    let ratchet = load_committed_commander_ratchet().expect("committed ratchet parses");
    let mut bad = ratchet.clone();
    bad.min_unique_coverage_bps = 10_001;
    let metrics = ef_commander_full_corpus::CommanderRatchetMetrics {
        total_unique_cards_covered: ratchet.total_unique_cards_covered,
        pods_generated: ratchet.pods_generated,
        pairwise_pairs_covered: ratchet.pairwise_pairs_covered,
        layouts_covered: ratchet.layouts_covered,
        families_covered: ratchet.families_covered,
        unique_coverage_bps: 10_000,
        pairwise_coverage_bps: 10_000,
        uncovered_outliers: 0,
    };
    assert!(!evaluate_commander_ratchet(&bad, &metrics).passed);
}
