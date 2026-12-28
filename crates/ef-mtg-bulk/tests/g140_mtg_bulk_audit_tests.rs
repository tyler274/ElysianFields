#![forbid(unsafe_code)]
//! Regression tests for bounded `batch_size` and `lane_count` clamping,
//! `manual_swarm_pct` bounds, and pure-ASCII corpus integrity in `ef-mtg-bulk`.

use ef_mtg_bulk::campaign::MAX_BULK_SWARM_LANES;
use ef_mtg_bulk::{
    BulkImportConfig, CoverageRatchetBaseline, MAX_BULK_CHUNK_SIZE, archetype_100_atomic_json,
    generate_synthetic_scale_corpus, manual_swarm_pct, run_bulk_atomic_campaign,
};

#[test]
fn campaign_clamps_extreme_lane_count_without_oom() {
    let corpus = generate_synthetic_scale_corpus(6);
    let cfg = BulkImportConfig {
        batch_size: 2,
        lane_count: usize::MAX,
        cr_rules_enabled: false,
    };
    let report = run_bulk_atomic_campaign(&corpus, &cfg, &CoverageRatchetBaseline::default(), None);

    assert_eq!(report.total_cards, 6);
    assert_eq!(report.batches_processed, 3);
    assert_eq!(report.worklist.lane_count, MAX_BULK_SWARM_LANES);
    assert_eq!(report.worklist.lanes.len(), MAX_BULK_SWARM_LANES);
}

#[test]
fn campaign_clamps_batch_size_to_max_bulk_chunk_size() {
    let corpus = generate_synthetic_scale_corpus(MAX_BULK_CHUNK_SIZE + 5);
    let cfg = BulkImportConfig {
        batch_size: usize::MAX,
        lane_count: 2,
        cr_rules_enabled: false,
    };
    let report = run_bulk_atomic_campaign(&corpus, &cfg, &CoverageRatchetBaseline::default(), None);

    assert_eq!(report.total_cards, MAX_BULK_CHUNK_SIZE + 5);
    assert_eq!(report.batches_processed, 2);
    assert_eq!(report.batches[0].cards_in_batch, MAX_BULK_CHUNK_SIZE);
    assert_eq!(report.batches[1].cards_in_batch, 5);
}

#[test]
fn manual_swarm_pct_clamps_tampered_counts() {
    let corpus = generate_synthetic_scale_corpus(4);
    let mut report = run_bulk_atomic_campaign(
        &corpus,
        &BulkImportConfig::default(),
        &CoverageRatchetBaseline::default(),
        None,
    );
    report.manual_swarm_count = usize::MAX;
    let pct = manual_swarm_pct(&report);
    assert!(pct.is_finite());
    assert!((pct - 100.0).abs() < f32::EPSILON);
}

#[test]
fn archetype_corpus_json_preserves_unicode_runtime_escapes() {
    let json = archetype_100_atomic_json();
    assert!(json.contains("Sorcery \\u2014 Arcane") || json.contains("Sorcery \u{2014} Arcane"));
    assert!(json.contains("\u{2022} Counter target spell."));
    assert!(json.contains("\u{2212}2: Target player sacrifices a creature."));
}
