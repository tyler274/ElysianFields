#![forbid(unsafe_code)]
//! G143.62 QA suite for `ef-mtg-bulk`: chunk-slicing bounds, disposition accounting
//! overflow guards, deterministic bulk campaign hashes, and fail-closed ratchet checks.

use ef_mtg_bulk::{
    BulkBoundsError, BulkChunkAccounting, BulkChunkDisposition, BulkImportConfig,
    BulkImporterError, CoverageRatchetBaseline, MAX_BULK_CHUNK_SIZE, MIN_BULK_CHUNK_SIZE,
    archetype_100_atomic_json, clamp_bulk_chunk_size_pure, enforce_ratchet,
    generate_synthetic_scale_corpus, manual_swarm_pct, run_bulk_atomic_campaign,
    slice_bulk_catalog_chunk_pure, slice_chunk_checked_pure,
};
use ef_mtg_importer::{ImportFormat, parse_set_import};

#[test]
fn bulk_chunk_slicing_and_accounting_fail_closed_at_extremes() {
    assert_eq!(clamp_bulk_chunk_size_pure(0), MIN_BULK_CHUNK_SIZE);
    assert_eq!(clamp_bulk_chunk_size_pure(usize::MAX), MAX_BULK_CHUNK_SIZE);

    let slice = slice_bulk_catalog_chunk_pure(100, 95, 20);
    assert!(slice.is_within_bounds());
    assert_eq!(slice.offset, 95);
    assert_eq!(slice.len, 5);
    assert_eq!(slice.end_offset(), 100);

    let past_end = slice_bulk_catalog_chunk_pure(100, 500, 20);
    assert!(past_end.is_within_bounds());
    assert_eq!(past_end.offset, 100);
    assert_eq!(past_end.len, 0);

    assert_eq!(
        slice_chunk_checked_pure(100, usize::MAX, 1),
        Err(BulkBoundsError::ChunkOutOfBounds)
    );
    assert_eq!(
        slice_chunk_checked_pure(100, 90, 11),
        Err(BulkBoundsError::ChunkOutOfBounds)
    );

    let mut acct = BulkChunkAccounting::default();
    acct = acct
        .step_checked(BulkChunkDisposition::Processed)
        .expect("processed");
    acct = acct
        .step_checked(BulkChunkDisposition::Skipped)
        .expect("skipped");
    acct = acct
        .step_checked(BulkChunkDisposition::Rejected)
        .expect("rejected");
    assert!(acct.is_conserved(3));

    let full = BulkChunkAccounting {
        processed: u32::MAX,
        skipped: 0,
        rejected: 0,
    };
    assert_eq!(
        full.step_checked(BulkChunkDisposition::Processed),
        Err(BulkBoundsError::CounterOverflow)
    );
}

#[test]
fn bulk_campaign_is_deterministic_and_ratchet_rejects_nan_and_regressions() {
    let raw = archetype_100_atomic_json();
    let import = parse_set_import(ImportFormat::MtgJsonAtomic, &raw).expect("parse archetype 100");
    let cfg = BulkImportConfig {
        batch_size: 25,
        lane_count: 4,
        cr_rules_enabled: false,
    };
    let ok_base = CoverageRatchetBaseline::default();
    let r1 = run_bulk_atomic_campaign(&import, &cfg, &ok_base, None);
    let r2 = run_bulk_atomic_campaign(&import, &cfg, &ok_base, None);
    assert_eq!(r1.campaign_hash, r2.campaign_hash);
    assert_eq!(
        r1.total_cards,
        r1.auto_complete_count + r1.partial_assist_count + r1.manual_swarm_count
    );
    assert!(enforce_ratchet(&r1).is_ok());
    let pct = manual_swarm_pct(&r1);
    assert!((0.0..=100.0).contains(&pct));

    // NaN baseline fails closed.
    let nan_base = CoverageRatchetBaseline {
        min_avg_ir_coverage_pct: f32::NAN,
        min_auto_synthesis_pct: f32::INFINITY,
        max_manual_swarm_pct: f32::NEG_INFINITY,
    };
    let failed = run_bulk_atomic_campaign(&import, &cfg, &nan_base, None);
    assert!(!failed.ratchet_passed);
    assert_eq!(failed.ratchet_violations.len(), 3);
    assert!(matches!(
        enforce_ratchet(&failed),
        Err(BulkImporterError::RatchetViolation { .. })
    ));

    // Empty JSON payload fails closed at parse time; zero-card campaign handles division safely.
    assert!(parse_set_import(ImportFormat::MtgJsonAtomic, r#"{"data":{}}"#).is_err());
    let empty_import = ef_mtg_importer::NormalizedSetImport {
        set_code: "EMPTY".to_owned(),
        set_name: "Empty".to_owned(),
        source_format: ImportFormat::MtgJsonAtomic,
        cards: Vec::new(),
    };
    let empty_report = run_bulk_atomic_campaign(&empty_import, &cfg, &ok_base, None);
    assert_eq!(empty_report.total_cards, 0);
    assert_eq!(manual_swarm_pct(&empty_report), 0.0);
    assert!(empty_report.ratchet_passed);

    // Synthetic corpus scales cleanly within chunk clamping.
    let synthetic = generate_synthetic_scale_corpus(20);
    assert_eq!(synthetic.cards.len(), 20);
}
