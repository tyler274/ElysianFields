//! Integration tests for the 11-axis extended QA soak harness and readiness scorecard.

use ef_qa_corpus_extended::{
    ExtendedQaSoakReport, ReleaseReadinessScorecard, SoakAxisKind, VERIFIED_GAME_CRATES_COUNT,
    compute_release_readiness_scorecard, run_extended_qa_soak,
};

const SEED_PRIMARY: u64 = 0x2026_1225_CAFE_0001;
const SEED_ALTERNATE: u64 = 0xDEAD_BEEF_1337_0042;

fn find_axis(
    report: &ExtendedQaSoakReport,
    axis: SoakAxisKind,
) -> &ef_qa_corpus_extended::SoakAxisResult {
    report
        .results
        .iter()
        .find(|r| r.axis == axis)
        .expect("axis must be present in soak report")
}

#[test]
fn all_eleven_axes_pass_with_zero_violations() {
    let report = run_extended_qa_soak(SEED_PRIMARY);
    assert_eq!(report.total_axes, SoakAxisKind::ALL.len());
    assert_eq!(report.passed_axes, SoakAxisKind::ALL.len());
    assert_eq!(report.total_violations, 0);
    assert!(report.all_passed);
    assert_eq!(report.results.len(), SoakAxisKind::ALL.len());
    for axis in SoakAxisKind::ALL {
        let result = find_axis(&report, axis);
        assert!(result.passed, "axis {axis:?} failed: {}", result.detail);
        assert_eq!(result.violations, 0, "axis {axis:?} had violations");
        assert!(result.checks_run > 0, "axis {axis:?} ran zero checks");
    }
}

#[test]
fn tournament_multi_format_axis_passes() {
    let report = run_extended_qa_soak(SEED_PRIMARY);
    let result = find_axis(&report, SoakAxisKind::TournamentMultiFormat);
    assert!(result.passed);
    assert_eq!(result.violations, 0);
    assert!(result.detail.contains("formats=14/14"));
    assert!(result.detail.contains("corpus_violations=0"));
}

#[test]
fn extended_mechanics_axis_passes() {
    let report = run_extended_qa_soak(SEED_PRIMARY);
    let result = find_axis(&report, SoakAxisKind::ExtendedMechanics);
    assert!(result.passed);
    assert_eq!(result.violations, 0);
    assert!(result.detail.contains("mechanics=7/7"));
    assert!(result.detail.contains("rules_engine_ok=true"));
}

#[test]
fn bevy_3d_swarm_axis_enforces_budgets_and_zero_orphans() {
    let report = run_extended_qa_soak(SEED_PRIMARY);
    let result = find_axis(&report, SoakAxisKind::Bevy3dSwarm1000Tokens);
    assert!(result.passed);
    assert_eq!(result.violations, 0);
    assert!(result.detail.contains("orphans=0"));
    assert!(result.detail.contains("parity_ok=true"));
}

#[test]
fn commander_lobby_redaction_axis_has_zero_leaks() {
    let report = run_extended_qa_soak(SEED_PRIMARY);
    let result = find_axis(&report, SoakAxisKind::CommanderLobbyRedaction);
    assert!(result.passed);
    assert_eq!(result.violations, 0);
    assert!(result.detail.contains("opp_leaks=0"));
    assert!(result.detail.contains("spectator_leaks=0"));
}

#[test]
fn story_campaign_five_worlds_axis_passes() {
    let report = run_extended_qa_soak(SEED_PRIMARY);
    let result = find_axis(&report, SoakAxisKind::StoryCampaign5Worlds);
    assert!(result.passed);
    assert_eq!(result.violations, 0);
    assert!(result.detail.contains("encounters=5/5"));
    assert!(result.detail.contains("boss_phase2=5/5"));
}

#[test]
fn audio_commercial_gate_axis_fails_closed_on_unbacked_clones() {
    let report = run_extended_qa_soak(SEED_PRIMARY);
    let result = find_axis(&report, SoakAxisKind::AudioCommercialGate);
    assert!(result.passed);
    assert_eq!(result.violations, 0);
    assert!(result.detail.contains("commercial_resolved_blocked=0"));
}

#[test]
fn roguelike_run_and_daily_axis_completes_boss() {
    let report = run_extended_qa_soak(SEED_PRIMARY);
    let result = find_axis(&report, SoakAxisKind::RoguelikeRunAndDaily);
    assert!(result.passed);
    assert_eq!(result.violations, 0);
    assert!(result.detail.contains("boss_defeated=true"));
}

#[test]
fn pvpve_raccoon_betrayal_axis_conserves_economy() {
    let report = run_extended_qa_soak(SEED_PRIMARY);
    let result = find_axis(&report, SoakAxisKind::PvPvERaccoonBetrayal);
    assert!(result.passed);
    assert_eq!(result.violations, 0);
    assert!(result.detail.contains("economy_conserved=true"));
}

#[test]
fn meta_progression_and_save_axis_rejects_tampering() {
    let report = run_extended_qa_soak(SEED_PRIMARY);
    let result = find_axis(&report, SoakAxisKind::MetaProgressionAndSave);
    assert!(result.passed);
    assert_eq!(result.violations, 0);
    assert!(result.detail.contains("roundtrip=true"));
    assert!(result.detail.contains("tamper_rejected=true"));
}

#[test]
fn card_factory_twelve_families_axis_covers_all_families() {
    let report = run_extended_qa_soak(SEED_PRIMARY);
    let result = find_axis(&report, SoakAxisKind::CardFactory12Families);
    assert!(result.passed);
    assert_eq!(result.violations, 0);
    assert!(result.detail.contains("families=12/12"));
    assert!(result.detail.contains("health_ok=true"));
}

#[test]
fn render_viewport_multi_platform_axis_passes_all_budgets() {
    let report = run_extended_qa_soak(SEED_PRIMARY);
    let result = find_axis(&report, SoakAxisKind::RenderViewportMultiPlatform);
    assert!(result.passed);
    assert_eq!(result.violations, 0);
    assert!(result.detail.contains("budgets_ok=true"));
    assert!(result.detail.contains("hosiery_ok=true"));
}

#[test]
fn soak_is_bit_for_bit_deterministic_for_identical_seeds() {
    let first = run_extended_qa_soak(SEED_PRIMARY);
    let second = run_extended_qa_soak(SEED_PRIMARY);
    assert_eq!(first, second);
    assert_eq!(first.soak_digest, second.soak_digest);
}

#[test]
fn soak_diverges_across_different_seeds() {
    let a = run_extended_qa_soak(SEED_PRIMARY);
    let b = run_extended_qa_soak(SEED_ALTERNATE);
    assert_ne!(a.soak_digest, b.soak_digest);
    // Confirm real simulation output divergence, not only outer-seed hashing.
    let rogue_a = find_axis(&a, SoakAxisKind::RoguelikeRunAndDaily);
    let rogue_b = find_axis(&b, SoakAxisKind::RoguelikeRunAndDaily);
    assert_ne!(rogue_a.digest, rogue_b.digest);
    let raid_a = find_axis(&a, SoakAxisKind::PvPvERaccoonBetrayal);
    let raid_b = find_axis(&b, SoakAxisKind::PvPvERaccoonBetrayal);
    assert_ne!(raid_a.digest, raid_b.digest);
    let tour_a = find_axis(&a, SoakAxisKind::TournamentMultiFormat);
    let tour_b = find_axis(&b, SoakAxisKind::TournamentMultiFormat);
    assert_ne!(tour_a.digest, tour_b.digest);
}

#[test]
fn scorecard_reports_ready_on_clean_soak_and_roundtrips_json() {
    let report = run_extended_qa_soak(SEED_PRIMARY);
    let scorecard = compute_release_readiness_scorecard(&report);
    assert_eq!(scorecard.game_crates_count, VERIFIED_GAME_CRATES_COUNT);
    assert_eq!(scorecard.soak_axes_passed, SoakAxisKind::ALL.len());
    assert_eq!(scorecard.soak_axes_total, SoakAxisKind::ALL.len());
    assert!((scorecard.overall_score_pct - 100.0).abs() < f64::EPSILON);
    assert!(scorecard.ready_for_playtest);
    assert!(scorecard.blocking_issues.is_empty());

    let report_json = serde_json::to_string(&report).expect("serialize report");
    let report_back: ExtendedQaSoakReport =
        serde_json::from_str(&report_json).expect("deserialize report");
    assert_eq!(report, report_back);

    let card_json = serde_json::to_string(&scorecard).expect("serialize scorecard");
    let card_back: ReleaseReadinessScorecard =
        serde_json::from_str(&card_json).expect("deserialize scorecard");
    assert_eq!(scorecard, card_back);
}

#[test]
fn scorecard_fails_closed_on_violation_missing_axis_and_empty_report() {
    let clean = run_extended_qa_soak(SEED_PRIMARY);

    // Case 1: Single axis failure with violation.
    let mut failed = clean.clone();
    failed.results[2].passed = false;
    failed.results[2].violations = 3;
    failed.passed_axes -= 1;
    failed.total_violations = 3;
    failed.all_passed = false;
    let card_failed = compute_release_readiness_scorecard(&failed);
    assert!(!card_failed.ready_for_playtest);
    assert!(!card_failed.blocking_issues.is_empty());
    assert!(card_failed.overall_score_pct < 100.0);

    // Case 2: Missing axis even if caller claims all_passed = true.
    let mut missing = clean;
    missing.results.pop();
    missing.total_axes = missing.results.len();
    missing.passed_axes = missing.results.len();
    missing.all_passed = true;
    let card_missing = compute_release_readiness_scorecard(&missing);
    assert!(!card_missing.ready_for_playtest);
    assert!(
        card_missing
            .blocking_issues
            .iter()
            .any(|msg| msg.contains("missing soak axis"))
    );

    // Case 3: Empty report.
    let empty = ExtendedQaSoakReport {
        total_axes: 0,
        passed_axes: 0,
        total_violations: 0,
        all_passed: false,
        results: Vec::new(),
        soak_digest: 0,
    };
    let card_empty = compute_release_readiness_scorecard(&empty);
    assert!(!card_empty.ready_for_playtest);
    assert!((card_empty.overall_score_pct - 0.0).abs() < f64::EPSILON);
    assert!(!card_empty.blocking_issues.is_empty());
}
