#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_bulk::{
    BULK_BOUNDS_KANI_HARNESS_COUNT, BulkBoundsError, BulkChunkAccounting, BulkChunkDisposition,
    BulkImportConfig, BulkImporterError, CoverageRatchetBaseline, DEFAULT_BULK_CHUNK_SIZE,
    MAX_BULK_CHUNK_SIZE, MIN_BULK_CHUNK_SIZE, archetype_100_atomic_json,
    clamp_bulk_chunk_size_pure, enforce_ratchet, generate_synthetic_scale_corpus, manual_swarm_pct,
    run_bulk_atomic_campaign, slice_bulk_catalog_chunk_pure, slice_chunk_checked_pure,
};
use ef_mtg_importer::{ImportFormat, parse_set_import};

#[test]
fn bulk_chunk_bounds_overflow_safety_and_accounting_conservation() {
    assert_eq!(BULK_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(MIN_BULK_CHUNK_SIZE, 1);
    assert_eq!(DEFAULT_BULK_CHUNK_SIZE, 256);
    assert_eq!(MAX_BULK_CHUNK_SIZE, 4_096);

    assert_eq!(clamp_bulk_chunk_size_pure(0), MIN_BULK_CHUNK_SIZE);
    assert_eq!(clamp_bulk_chunk_size_pure(1), 1);
    assert_eq!(clamp_bulk_chunk_size_pure(512), 512);
    assert_eq!(
        clamp_bulk_chunk_size_pure(MAX_BULK_CHUNK_SIZE + 1),
        MAX_BULK_CHUNK_SIZE
    );
    assert_eq!(clamp_bulk_chunk_size_pure(usize::MAX), MAX_BULK_CHUNK_SIZE);

    let clamped = slice_bulk_catalog_chunk_pure(100, 150, usize::MAX);
    assert!(clamped.is_within_bounds());
    assert_eq!(clamped.offset, 100);
    assert_eq!(clamped.len, 0);
    assert_eq!(clamped.end_offset(), 100);

    let capped = slice_bulk_catalog_chunk_pure(10_000, 100, MAX_BULK_CHUNK_SIZE + 999);
    assert!(capped.is_within_bounds());
    assert_eq!(capped.len, MAX_BULK_CHUNK_SIZE);
    assert_eq!(capped.end_offset(), 100 + MAX_BULK_CHUNK_SIZE);

    assert_eq!(
        slice_chunk_checked_pure(100, 90, 10).map(|s| s.end_offset()),
        Ok(100)
    );
    assert_eq!(
        slice_chunk_checked_pure(100, 90, 11),
        Err(BulkBoundsError::ChunkOutOfBounds)
    );
    assert_eq!(
        slice_chunk_checked_pure(100, usize::MAX, 1),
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
    assert_eq!(acct.total_accounted(), 3);
    assert!(acct.is_conserved(3));
    assert!(!acct.is_conserved(2));

    for (maxed, disp) in [
        (
            BulkChunkAccounting {
                processed: u32::MAX,
                ..BulkChunkAccounting::default()
            },
            BulkChunkDisposition::Processed,
        ),
        (
            BulkChunkAccounting {
                skipped: u32::MAX,
                ..BulkChunkAccounting::default()
            },
            BulkChunkDisposition::Skipped,
        ),
        (
            BulkChunkAccounting {
                rejected: u32::MAX,
                ..BulkChunkAccounting::default()
            },
            BulkChunkDisposition::Rejected,
        ),
    ] {
        assert_eq!(
            maxed.step_checked(disp),
            Err(BulkBoundsError::CounterOverflow)
        );
    }
}

#[test]
fn atomic_dedup_and_campaign_tier_conservation() {
    let json = archetype_100_atomic_json();
    let parsed = parse_set_import(ImportFormat::MtgJsonAtomic, &json).expect("archetype 100");
    assert_eq!(parsed.cards.len(), 100);

    let unique_names: BTreeSet<&str> = parsed.cards.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(unique_names.len(), 100);

    // Duplicate JSON object key for the same card coalesces cleanly during parse.
    let dup_json = r#"{
        "meta": {"version": "5.2.2", "date": "2026-01-01"},
        "data": {
            "Alpha Strike": [{
                "name": "Alpha Strike",
                "layout": "normal",
                "manaCost": "{R}",
                "type": "Instant",
                "text": "Alpha Strike deals 2 damage to any target.",
                "colorIdentity": ["R"]
            }],
            "Alpha Strike": [{
                "name": "Alpha Strike",
                "layout": "normal",
                "manaCost": "{R}",
                "type": "Instant",
                "text": "Alpha Strike deals 3 damage to any target.",
                "colorIdentity": ["R"]
            }]
        }
    }"#;
    let dup_parsed = parse_set_import(ImportFormat::MtgJsonAtomic, dup_json).expect("dup parse");
    assert_eq!(dup_parsed.cards.len(), 1);
    assert_eq!(dup_parsed.cards[0].name, "Alpha Strike");
    assert!(
        dup_parsed.cards[0].faces[0]
            .oracle_text
            .contains("3 damage")
    );

    // Duplicate cards passed explicitly into NormalizedSetImport are accounted deterministically.
    let mut dup_corpus = generate_synthetic_scale_corpus(4);
    let extra = dup_corpus.cards[0].clone();
    dup_corpus.cards.push(extra);
    let report = run_bulk_atomic_campaign(
        &dup_corpus,
        &BulkImportConfig {
            batch_size: 2,
            lane_count: 2,
            cr_rules_enabled: false,
        },
        &CoverageRatchetBaseline::default(),
        None,
    );
    assert_eq!(report.total_cards, 5);
    assert_eq!(report.batches_processed, 3);
    assert_eq!(
        report.auto_complete_count + report.partial_assist_count + report.manual_swarm_count,
        5
    );
    let mut task_ids = BTreeSet::new();
    for lane in &report.worklist.lanes {
        for task in &lane.tasks {
            assert!(
                task_ids.insert(task.task_id.clone()),
                "worklist task_id must remain unique: {}",
                task.task_id
            );
        }
    }
    assert_eq!(
        task_ids.len(),
        report.partial_assist_count + report.manual_swarm_count
    );
}

#[test]
fn campaign_digest_determinism_sensitivity_and_ratchet_fail_closed() {
    let corpus = generate_synthetic_scale_corpus(20);
    let cfg_a = BulkImportConfig {
        batch_size: 5,
        lane_count: 4,
        cr_rules_enabled: false,
    };
    let cfg_b = BulkImportConfig {
        batch_size: 10,
        lane_count: 4,
        cr_rules_enabled: false,
    };
    let cfg_c = BulkImportConfig {
        batch_size: 5,
        lane_count: 2,
        cr_rules_enabled: false,
    };
    let cfg_d = BulkImportConfig {
        batch_size: 5,
        lane_count: 4,
        cr_rules_enabled: true,
    };
    let baseline = CoverageRatchetBaseline::default();

    let r1 = run_bulk_atomic_campaign(&corpus, &cfg_a, &baseline, None);
    let r2 = run_bulk_atomic_campaign(&corpus, &cfg_a, &baseline, None);
    assert_eq!(r1.campaign_hash, r2.campaign_hash);
    assert_eq!(r1.worklist.worklist_hash, r2.worklist.worklist_hash);
    assert_eq!(r1.batches, r2.batches);
    assert!(manual_swarm_pct(&r1).is_finite());

    // Changing batch_size, lane_count, or cr_rules_enabled must alter campaign_hash.
    let rb = run_bulk_atomic_campaign(&corpus, &cfg_b, &baseline, None);
    let rc = run_bulk_atomic_campaign(&corpus, &cfg_c, &baseline, None);
    let rd = run_bulk_atomic_campaign(&corpus, &cfg_d, &baseline, None);
    assert_ne!(r1.campaign_hash, rb.campaign_hash);
    assert_ne!(r1.campaign_hash, rc.campaign_hash);
    assert_ne!(r1.campaign_hash, rd.campaign_hash);

    // Non-finite baseline fails closed through enforce_ratchet.
    let bad_baseline = CoverageRatchetBaseline {
        min_avg_ir_coverage_pct: f32::NAN,
        min_auto_synthesis_pct: f32::INFINITY,
        max_manual_swarm_pct: -1.0,
    };
    let failed = run_bulk_atomic_campaign(&corpus, &cfg_a, &bad_baseline, None);
    assert!(!failed.ratchet_passed);
    assert_eq!(failed.ratchet_violations.len(), 3);
    assert!(matches!(
        enforce_ratchet(&failed),
        Err(BulkImporterError::RatchetViolation { .. })
    ));
}
