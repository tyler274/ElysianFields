//! G141 regression tests documenting `sanitize_set_slug` lossy collision
//! behavior in `ef-set-ingest-cli` (a library-only crate with no `src/main.rs`).

#![forbid(unsafe_code)]

use ef_set_ingest_cli::orchestrator::sanitize_set_slug;
use ef_set_ingest_cli::{
    IngestBatchConfig, MultiSetIngestPlan, SetIngestCheckpoint, run_multi_set_ingest_plan,
};

#[test]
fn slug_normalization_collides_for_distinct_punctuation_and_case() {
    // Punctuation replaced with '-' causes distinct set codes to share one slug.
    assert_eq!(sanitize_set_slug("A/B"), "a-b");
    assert_eq!(sanitize_set_slug("A-B"), "a-b");
    assert_eq!(sanitize_set_slug("A.B"), "a-b");
    assert_eq!(sanitize_set_slug("A/B"), sanitize_set_slug("A-B"));

    // Leading '-', '_', or empty codes receive a "set-" prefix that collides with literals.
    assert_eq!(sanitize_set_slug("_"), "set-_");
    assert_eq!(sanitize_set_slug("set-_"), "set-_");
    assert_eq!(sanitize_set_slug("-"), "set--");
    assert_eq!(sanitize_set_slug("set--"), "set--");
    assert_eq!(sanitize_set_slug(""), "set-");
    assert_eq!(sanitize_set_slug("set-"), "set-");

    // ASCII case folding maps uppercase and lowercase codes to the same slug.
    assert_eq!(sanitize_set_slug("HSR_01"), sanitize_set_slug("hsr_01"));
    assert_eq!(sanitize_set_slug("HSR_01"), "hsr_01");
}

#[test]
fn plan_accepts_colliding_slug_set_codes_as_distinct_entries() {
    // MultiSetIngestPlan deduplicates by raw trimmed set_code, not sanitized slug.
    let mut plan = MultiSetIngestPlan::new(
        "slug-collision-audit",
        0.0,
        vec![
            SetIngestCheckpoint::pending("A/B", 1),
            SetIngestCheckpoint::pending("A-B", 1),
        ],
    )
    .expect("distinct raw set codes pass plan validation despite slug collision");

    let cfg = IngestBatchConfig {
        max_sets_per_run: 2,
        ratchet_min_coverage_pct: 0.0,
        verify_lfs_delta: true,
    };
    let report = run_multi_set_ingest_plan(&mut plan, &cfg)
        .expect("both colliding-slug sets execute under synthetic in-memory LFS audit");
    assert_eq!(report.processed_sets_this_run, 2);
    assert_eq!(report.completed_total, 2);
    assert_eq!(report.set_outcomes[0].set_code, "A/B");
    assert_eq!(report.set_outcomes[1].set_code, "A-B");
    assert!(report.set_outcomes[0].lfs_index_hash.is_some());
    assert!(report.set_outcomes[1].lfs_index_hash.is_some());
    assert_ne!(
        report.set_outcomes[0].lfs_index_hash, report.set_outcomes[1].lfs_index_hash,
        "synthetic card payload embeds raw set_code, masking the shared path slug"
    );
}
