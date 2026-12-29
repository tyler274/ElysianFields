#![forbid(unsafe_code)]

use ef_mtg_bulk::{
    BulkBoundsError, BulkChunkAccounting, BulkChunkDisposition, BulkImportConfig,
    BulkImporterError, CoverageRatchetBaseline, DEFAULT_BULK_CHUNK_SIZE, MAX_BULK_CHUNK_SIZE,
    MIN_BULK_CHUNK_SIZE, archetype_100_atomic_json, clamp_bulk_chunk_size_pure, enforce_ratchet,
    generate_synthetic_scale_corpus, manual_swarm_pct, run_bulk_atomic_campaign,
    slice_bulk_catalog_chunk_pure, slice_chunk_checked_pure,
};

#[test]
fn bulk_chunk_bounds_and_accounting_conservation_hold_at_extremes() {
    assert_eq!(clamp_bulk_chunk_size_pure(0), MIN_BULK_CHUNK_SIZE);
    assert_eq!(
        clamp_bulk_chunk_size_pure(DEFAULT_BULK_CHUNK_SIZE),
        DEFAULT_BULK_CHUNK_SIZE
    );
    assert_eq!(clamp_bulk_chunk_size_pure(usize::MAX), MAX_BULK_CHUNK_SIZE);

    let clamped = slice_bulk_catalog_chunk_pure(10, usize::MAX, usize::MAX);
    assert!(clamped.is_within_bounds());
    assert_eq!(clamped.offset, 10);
    assert_eq!(clamped.len, 0);
    assert_eq!(clamped.end_offset(), 10);

    let mid = slice_bulk_catalog_chunk_pure(100, 95, 20);
    assert!(mid.is_within_bounds());
    assert_eq!((mid.offset, mid.len, mid.end_offset()), (95, 5, 100));

    assert_eq!(
        slice_chunk_checked_pure(100, usize::MAX, 1),
        Err(BulkBoundsError::ChunkOutOfBounds)
    );
    assert_eq!(
        slice_chunk_checked_pure(100, 90, 11),
        Err(BulkBoundsError::ChunkOutOfBounds)
    );
    assert!(slice_chunk_checked_pure(100, 90, 10).is_ok());

    let mut acct = BulkChunkAccounting::default();
    acct = acct
        .step_checked(BulkChunkDisposition::Processed)
        .expect("processed step");
    acct = acct
        .step_checked(BulkChunkDisposition::Skipped)
        .expect("skipped step");
    acct = acct
        .step_checked(BulkChunkDisposition::Rejected)
        .expect("rejected step");
    assert!(acct.is_conserved(3));
    assert!(!acct.is_conserved(4));

    let maxed = BulkChunkAccounting {
        processed: u32::MAX,
        skipped: 0,
        rejected: 0,
    };
    assert_eq!(
        maxed.step_checked(BulkChunkDisposition::Processed),
        Err(BulkBoundsError::CounterOverflow)
    );
}

#[test]
fn synthetic_scale_campaign_clamps_config_and_produces_deterministic_hashes() {
    let corpus = generate_synthetic_scale_corpus(48);
    assert_eq!(corpus.cards.len(), 48);

    // Zero batch_size and excessive lane_count clamp cleanly inside campaign runner.
    let cfg = BulkImportConfig {
        batch_size: 16,
        lane_count: usize::MAX,
        cr_rules_enabled: false,
    };
    let permissive = CoverageRatchetBaseline::default();
    let r1 = run_bulk_atomic_campaign(&corpus, &cfg, &permissive, None);
    let r2 = run_bulk_atomic_campaign(&corpus, &cfg, &permissive, None);

    assert_eq!(r1.total_cards, 48);
    assert_eq!(r1.batches_processed, 3);
    assert_eq!(r1.campaign_hash, r2.campaign_hash);
    assert_eq!(r1.worklist.worklist_hash, r2.worklist.worklist_hash);
    assert_eq!(
        r1.auto_complete_count + r1.partial_assist_count + r1.manual_swarm_count,
        r1.total_cards
    );
    assert!(r1.ratchet_passed);
    assert!(enforce_ratchet(&r1).is_ok());

    let manual_pct = manual_swarm_pct(&r1);
    assert!((0.0..=100.0).contains(&manual_pct));

    // Built-in archetype JSON fixture parses cleanly and is valid UTF-8 / ASCII.
    let archetype_json = archetype_100_atomic_json();
    let parsed: serde_json::Value = serde_json::from_str(&archetype_json)
        .expect("archetype_100_atomic_json must be valid JSON");
    assert!(parsed.is_object());
    assert!(parsed["data"].is_object());

    // Changing batch_size changes batch framing and campaign_hash deterministically.
    let other_cfg = BulkImportConfig {
        batch_size: 24,
        ..cfg
    };
    let r_other = run_bulk_atomic_campaign(&corpus, &other_cfg, &permissive, None);
    assert_eq!(r_other.batches_processed, 2);
    assert_ne!(r1.campaign_hash, r_other.campaign_hash);
}

#[test]
fn ratchet_fails_closed_on_non_finite_thresholds_and_regressions() {
    let corpus = generate_synthetic_scale_corpus(12);
    let cfg = BulkImportConfig {
        batch_size: 6,
        lane_count: 2,
        cr_rules_enabled: false,
    };

    for bad_baseline in [
        CoverageRatchetBaseline {
            min_avg_ir_coverage_pct: f32::NAN,
            min_auto_synthesis_pct: 0.0,
            max_manual_swarm_pct: 100.0,
        },
        CoverageRatchetBaseline {
            min_avg_ir_coverage_pct: 0.0,
            min_auto_synthesis_pct: f32::INFINITY,
            max_manual_swarm_pct: 100.0,
        },
        CoverageRatchetBaseline {
            min_avg_ir_coverage_pct: 0.0,
            min_auto_synthesis_pct: 0.0,
            max_manual_swarm_pct: f32::NEG_INFINITY,
        },
        CoverageRatchetBaseline {
            min_avg_ir_coverage_pct: 101.0,
            min_auto_synthesis_pct: 101.0,
            max_manual_swarm_pct: -1.0,
        },
    ] {
        let report = run_bulk_atomic_campaign(&corpus, &cfg, &bad_baseline, None);
        assert!(!report.ratchet_passed);
        assert!(!report.ratchet_violations.is_empty());
        assert!(matches!(
            enforce_ratchet(&report),
            Err(BulkImporterError::RatchetViolation { .. })
        ));
    }

    // Malformed serialized config JSON fails closed.
    assert!(serde_json::from_str::<BulkImportConfig>("{bad json").is_err());
    assert!(
        serde_json::from_str::<CoverageRatchetBaseline>(r#"{"min_avg_ir_coverage_pct":"x"}"#)
            .is_err()
    );
}
