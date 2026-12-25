//! Integration tests for `ef-mtg-bulk` benchmark corpus, ratchet enforcement, and scale runs.

use std::collections::BTreeSet;

use ef_mtg_bulk::{
    BulkImportConfig, BulkImporterError, BulkSwarmCampaignReport, CoverageRatchetBaseline,
    archetype_100_atomic_json, enforce_ratchet, generate_synthetic_scale_corpus, manual_swarm_pct,
    run_bulk_atomic_campaign,
};
use ef_mtg_importer::{ImportFormat, parse_auto_detect, parse_set_import};
use ef_mtg_oracle::{CardLayout, ingest_atomic_cards_json};

fn assert_disjoint_and_balanced(report: &BulkSwarmCampaignReport, expected_lanes: usize) {
    assert_eq!(report.worklist.lane_count, expected_lanes);
    assert_eq!(report.worklist.lanes.len(), expected_lanes);

    let mut seen_ids = BTreeSet::new();
    let mut min_len = usize::MAX;
    let mut max_len = 0usize;

    for lane in &report.worklist.lanes {
        assert_eq!(lane.task_count, lane.tasks.len());
        min_len = min_len.min(lane.task_count);
        max_len = max_len.max(lane.task_count);
        for task in &lane.tasks {
            assert!(
                seen_ids.insert(task.task_id.clone()),
                "duplicate task_id across swarm lanes: {}",
                task.task_id
            );
        }
    }

    let expected_tasks = report.partial_assist_count + report.manual_swarm_count;
    assert_eq!(seen_ids.len(), expected_tasks);
    assert_eq!(report.worklist.total_tasks, expected_tasks);
    assert!(
        max_len - min_len <= 1,
        "lanes are unbalanced: min={min_len}, max={max_len}"
    );
}

#[test]
fn archetype_100_parses_covers_categories_and_passes_ratchet() {
    let json = archetype_100_atomic_json();

    // Parses cleanly via both ef-mtg-oracle and ef-mtg-importer (explicit & auto-detect).
    let compiled = ingest_atomic_cards_json(&json).expect("AtomicCards corpus must ingest");
    assert_eq!(compiled.len(), 100);

    let parsed = parse_set_import(ImportFormat::MtgJsonAtomic, &json)
        .expect("explicit AtomicCards parse must succeed");
    let auto_parsed = parse_auto_detect(&json).expect("auto-detect parse must succeed");
    assert_eq!(parsed.cards.len(), 100);
    assert_eq!(auto_parsed.cards.len(), 100);
    assert_eq!(parsed.cards, auto_parsed.cards);

    // Ensure key layouts & edge-case archetypes are represented.
    let layouts: BTreeSet<CardLayout> = parsed.cards.iter().map(|c| c.layout).collect();
    for required in [
        CardLayout::Normal,
        CardLayout::Split,
        CardLayout::Fuse,
        CardLayout::TransformDfc,
        CardLayout::ModalDfc,
        CardLayout::Adventure,
        CardLayout::Saga,
        CardLayout::Room,
        CardLayout::Mutate,
        CardLayout::Planeswalker,
        CardLayout::Battle,
    ] {
        assert!(
            layouts.contains(&required),
            "missing required archetype layout: {required:?}"
        );
    }

    let names: BTreeSet<&str> = parsed.cards.iter().map(|c| c.name.as_str()).collect();
    for wild in [
        "Shahrazad",
        "Humility",
        "Opalescence",
        "Blood Moon",
        "Urborg, Tomb of Yawgmoth",
        "Trinisphere",
        "Doubling Season",
        "Panglacial Wurm",
        "Teferi's Protection",
        "Willbender",
        "Cryptic Coat",
        "Pyrotechnic Performer",
        "Vanishing",
        "Lightning Bolt",
        "Counterspell",
        "Wrath of God",
        "Rampant Growth",
    ] {
        assert!(
            names.contains(wild),
            "missing representative archetype card: {wild}"
        );
    }

    let cfg = BulkImportConfig {
        batch_size: 25,
        lane_count: 4,
        cr_rules_enabled: true,
    };
    let baseline = CoverageRatchetBaseline {
        min_avg_ir_coverage_pct: 47.0,
        min_auto_synthesis_pct: 40.0,
        max_manual_swarm_pct: 50.0,
    };
    let report = run_bulk_atomic_campaign(&parsed, &cfg, &baseline, None);

    assert_eq!(report.total_cards, 100);
    assert_eq!(report.batches_processed, 4);
    assert_eq!(
        report.auto_complete_count + report.partial_assist_count + report.manual_swarm_count,
        100
    );
    assert!(
        report.auto_complete_count > 0
            && report.partial_assist_count > 0
            && report.manual_swarm_count > 0,
        "corpus should exercise all three synthesis tiers: auto={}, partial={}, manual={}",
        report.auto_complete_count,
        report.partial_assist_count,
        report.manual_swarm_count
    );
    assert!(
        report.ratchet_passed,
        "expected archetype 100 baseline pass, violations: {:?}",
        report.ratchet_violations
    );
    assert!(report.ratchet_violations.is_empty());
    enforce_ratchet(&report).expect("passing report must pass enforce_ratchet");
    assert_disjoint_and_balanced(&report, 4);

    // Deterministic repeat run yields identical hash independent of elapsed_ms.
    let repeat = run_bulk_atomic_campaign(&parsed, &cfg, &baseline, None);
    assert_eq!(report.campaign_hash, repeat.campaign_hash);
    assert_eq!(report.worklist.worklist_hash, repeat.worklist.worklist_hash);

    println!(
        "ARCHETYPE_100: auto={} partial={} manual={} avg_ir={:.2}% auto_pct={:.2}% manual_pct={:.2}% elapsed={:.2}ms hash={:#018x}",
        report.auto_complete_count,
        report.partial_assist_count,
        report.manual_swarm_count,
        report.avg_ir_coverage_pct,
        report.auto_synthesis_pct,
        manual_swarm_pct(&report),
        report.elapsed_ms,
        report.campaign_hash
    );
}

#[test]
fn impossible_ratchet_fails_closed_with_all_violations() {
    let json = archetype_100_atomic_json();
    let parsed = parse_set_import(ImportFormat::MtgJsonAtomic, &json)
        .expect("AtomicCards corpus must parse");
    let cfg = BulkImportConfig {
        batch_size: 50,
        lane_count: 3,
        cr_rules_enabled: false,
    };
    let impossible = CoverageRatchetBaseline {
        min_avg_ir_coverage_pct: 99.9,
        min_auto_synthesis_pct: 99.0,
        max_manual_swarm_pct: 0.0,
    };

    let report = run_bulk_atomic_campaign(&parsed, &cfg, &impossible, None);
    assert!(!report.ratchet_passed);
    assert_eq!(report.ratchet_violations.len(), 3);

    match enforce_ratchet(&report) {
        Err(BulkImporterError::RatchetViolation { violations }) => {
            assert_eq!(violations, report.ratchet_violations);
        }
        other => panic!("expected RatchetViolation, got {other:?}"),
    }
}

#[test]
fn synthetic_1000_card_scale_benchmark_is_fast_deterministic_and_balanced() {
    let import = generate_synthetic_scale_corpus(1_000);
    assert_eq!(import.cards.len(), 1_000);

    let cfg = BulkImportConfig {
        batch_size: 100,
        lane_count: 8,
        cr_rules_enabled: false,
    };
    let baseline = CoverageRatchetBaseline {
        min_avg_ir_coverage_pct: 50.0,
        min_auto_synthesis_pct: 50.0,
        max_manual_swarm_pct: 35.0,
    };

    let first = run_bulk_atomic_campaign(&import, &cfg, &baseline, None);
    let second = run_bulk_atomic_campaign(&import, &cfg, &baseline, None);

    assert_eq!(first.total_cards, 1_000);
    assert_eq!(first.batches_processed, 10);
    assert_eq!(first.batches.len(), 10);
    assert!(
        first.elapsed_ms < 2_000.0,
        "1,000-card debug campaign exceeded 2s budget: {:.2}ms",
        first.elapsed_ms
    );
    assert_eq!(first.campaign_hash, second.campaign_hash);
    assert_eq!(first.worklist.worklist_hash, second.worklist.worklist_hash);
    assert_eq!(first.batches, second.batches);
    assert!(
        first.ratchet_passed,
        "synthetic 1,000 baseline failed: {:?}",
        first.ratchet_violations
    );
    assert_disjoint_and_balanced(&first, 8);

    // Zero batch_size / lane_count clamp safely to 1 instead of panicking or dividing by zero.
    let clamped_cfg = BulkImportConfig {
        batch_size: 0,
        lane_count: 0,
        cr_rules_enabled: false,
    };
    let tiny = generate_synthetic_scale_corpus(3);
    let clamped_report = run_bulk_atomic_campaign(
        &tiny,
        &clamped_cfg,
        &CoverageRatchetBaseline::default(),
        None,
    );
    assert_eq!(clamped_report.batches_processed, 3);
    assert_eq!(clamped_report.worklist.lane_count, 1);

    println!(
        "SYNTHETIC_1000: auto={} partial={} manual={} avg_ir={:.2}% auto_pct={:.2}% elapsed={:.2}ms hash={:#018x}",
        first.auto_complete_count,
        first.partial_assist_count,
        first.manual_swarm_count,
        first.avg_ir_coverage_pct,
        first.auto_synthesis_pct,
        first.elapsed_ms,
        first.campaign_hash
    );
}

#[test]
fn campaign_report_and_types_round_trip_serde_json() {
    let import = generate_synthetic_scale_corpus(30);
    let cfg = BulkImportConfig {
        batch_size: 12,
        lane_count: 3,
        cr_rules_enabled: false,
    };
    let baseline = CoverageRatchetBaseline::default();
    let report = run_bulk_atomic_campaign(&import, &cfg, &baseline, None);

    let json = serde_json::to_string(&report).expect("report serialization must succeed");
    let mut decoded: BulkSwarmCampaignReport =
        serde_json::from_str(&json).expect("report deserialization must succeed");
    assert!(
        (report.elapsed_ms - decoded.elapsed_ms).abs() < 1e-9,
        "elapsed_ms drifted beyond floating-point tolerance: {} vs {}",
        report.elapsed_ms,
        decoded.elapsed_ms
    );
    decoded.elapsed_ms = report.elapsed_ms;
    assert_eq!(report, decoded);

    let cfg_json = serde_json::to_string(&cfg).expect("config serialization must succeed");
    let cfg_decoded: BulkImportConfig =
        serde_json::from_str(&cfg_json).expect("config deserialization must succeed");
    assert_eq!(cfg, cfg_decoded);

    let base_json = serde_json::to_string(&baseline).expect("baseline serialization must succeed");
    let base_decoded: CoverageRatchetBaseline =
        serde_json::from_str(&base_json).expect("baseline deserialization must succeed");
    assert_eq!(baseline, base_decoded);
}

#[test]
fn empty_import_and_non_finite_ratchet_behave_fail_closed() {
    let empty = generate_synthetic_scale_corpus(0);
    let cfg = BulkImportConfig::default();
    let report = run_bulk_atomic_campaign(&empty, &cfg, &CoverageRatchetBaseline::default(), None);
    assert_eq!(report.total_cards, 0);
    assert_eq!(report.batches_processed, 0);
    assert!((report.avg_ir_coverage_pct - 100.0).abs() < f32::EPSILON);
    assert!((report.auto_synthesis_pct - 100.0).abs() < f32::EPSILON);
    assert_eq!(manual_swarm_pct(&report), 0.0);
    assert!(report.ratchet_passed);
    assert_disjoint_and_balanced(&report, cfg.lane_count);

    let nan_baseline = CoverageRatchetBaseline {
        min_avg_ir_coverage_pct: f32::NAN,
        min_auto_synthesis_pct: f32::INFINITY,
        max_manual_swarm_pct: f32::NEG_INFINITY,
    };
    let nan_report = run_bulk_atomic_campaign(&empty, &cfg, &nan_baseline, None);
    assert!(!nan_report.ratchet_passed);
    assert_eq!(nan_report.ratchet_violations.len(), 3);
}
