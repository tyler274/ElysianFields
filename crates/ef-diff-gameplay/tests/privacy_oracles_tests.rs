//! Integration tests for seat-redacted parity oracles, severity gating,
//! and bounded deterministic seed-replay stability checks.

use ef_diff_gameplay::{
    AuthoritativeMatchSnapshot, AuthoritativeSeatState, DecklistExposureMode, MAX_REPLAY_STEPS,
    OracleMismatch, OracleMismatchSeverity, OracleViewer, ReplayStabilityConfig,
    ReplayStabilityError, check_seed_replay_stability, classify_seat_redaction_leak,
    compare_seat_redacted_parity, evaluate_parity_gate, field_code, project_redacted_client_view,
};

fn sample_snapshot(decklist_exposure: DecklistExposureMode) -> AuthoritativeMatchSnapshot {
    let mut seats = Vec::new();
    for i in 0_u8..4 {
        let base = u32::from(i) * 100;
        seats.push(AuthoritativeSeatState {
            seat_id: i,
            life_total: 40,
            commander_tax: 0,
            poison_counters: 0,
            commander_ids: vec![base + 1],
            hand_card_ids: vec![base + 10, base + 11],
            decklist_card_ids: vec![base + 1, base + 10, base + 11, base + 20, base + 21],
            library_count: 94,
            hidden_library_top_ids: vec![base + 20],
            battlefield_ids: vec![base + 30],
            graveyard_ids: vec![],
            exile_ids: vec![],
            cosmetic_tag_hash: u64::from(base + 99),
        });
    }
    AuthoritativeMatchSnapshot {
        turn_number: 3,
        active_seat: 1,
        stack_count: 0,
        rule0_banlist_hash: 0xDEAD_BEEF_CAFE_0001,
        decklist_exposure,
        seats,
    }
}

#[test]
fn clean_redacted_projections_pass_for_all_viewers_and_modes() {
    let modes = [
        DecklistExposureMode::Closed,
        DecklistExposureMode::CommandersOnly,
        DecklistExposureMode::Open,
    ];
    let viewers = [
        OracleViewer::Seat(0),
        OracleViewer::Seat(1),
        OracleViewer::Seat(2),
        OracleViewer::Seat(3),
        OracleViewer::Spectator,
        OracleViewer::HostValidator,
    ];
    for mode in modes {
        let auth = sample_snapshot(mode);
        for viewer in viewers {
            let proj = project_redacted_client_view(&auth, viewer);
            let report = compare_seat_redacted_parity(&auth, &proj, false);
            assert!(
                report.verdict.passed,
                "expected clean pass for mode={mode:?}, viewer={viewer:?}, mismatches={:?}",
                report.mismatches
            );
            assert_eq!(report.verdict.mismatch_count, 0);
            assert_eq!(report.verdict.max_severity, None);
        }
    }
}

#[test]
fn detects_hidden_hand_closed_decklist_and_library_leaks_as_critical() {
    let auth = sample_snapshot(DecklistExposureMode::Closed);
    let mut proj = project_redacted_client_view(&auth, OracleViewer::Seat(0));

    // Inject hidden-hand, closed-decklist, and unrevealed-library leaks for seat 1.
    proj.seats[1].visible_hand_card_ids.push(110);
    proj.seats[1].visible_decklist_card_ids.push(120);
    proj.seats[1].exposed_library_top_ids.push(120);

    // Even with allow_cosmetic = true, CriticalPrivacyLeak must fail closed.
    let report = compare_seat_redacted_parity(&auth, &proj, true);
    assert!(!report.verdict.passed);
    assert_eq!(
        report.verdict.max_severity,
        Some(OracleMismatchSeverity::CriticalPrivacyLeak)
    );
    assert_eq!(report.verdict.privacy_leak_count, 3);
    assert!(
        report
            .mismatches
            .iter()
            .any(|m| m.field_code == field_code::HAND_CARDS_EXPOSED)
    );
    assert!(
        report
            .mismatches
            .iter()
            .any(|m| m.field_code == field_code::DECKLIST_CLOSED_EXPOSED)
    );
    assert!(
        report
            .mismatches
            .iter()
            .any(|m| m.field_code == field_code::LIBRARY_HIDDEN_EXPOSED)
    );

    // CommandersOnly leak check.
    let cmd_auth = sample_snapshot(DecklistExposureMode::CommandersOnly);
    let mut cmd_proj = project_redacted_client_view(&cmd_auth, OracleViewer::Spectator);
    cmd_proj.seats[2].visible_non_commander_ids.push(220);
    let cmd_report = compare_seat_redacted_parity(&cmd_auth, &cmd_proj, true);
    assert!(!cmd_report.verdict.passed);
    assert_eq!(cmd_report.verdict.privacy_leak_count, 1);
    assert_eq!(
        classify_seat_redaction_leak(false, 0, 2, DecklistExposureMode::CommandersOnly, 0, 0, 1),
        Some(OracleMismatchSeverity::CriticalPrivacyLeak)
    );
}

#[test]
fn severity_classification_and_fail_closed_gate_order_correctly() {
    assert!(OracleMismatchSeverity::CosmeticOnly < OracleMismatchSeverity::StateCountDrift);
    assert!(OracleMismatchSeverity::StateCountDrift < OracleMismatchSeverity::FatalRulesMismatch);
    assert!(
        OracleMismatchSeverity::FatalRulesMismatch < OracleMismatchSeverity::CriticalPrivacyLeak
    );

    let auth = sample_snapshot(DecklistExposureMode::Open);
    let mut proj = project_redacted_client_view(&auth, OracleViewer::Seat(0));
    proj.seats[0].cosmetic_tag_hash = 0x1234;

    // Strict mode blocks CosmeticOnly.
    let strict_report = compare_seat_redacted_parity(&auth, &proj, false);
    assert!(!strict_report.verdict.passed);
    assert_eq!(strict_report.verdict.cosmetic_count, 1);
    assert_eq!(
        strict_report.verdict.max_severity,
        Some(OracleMismatchSeverity::CosmeticOnly)
    );

    // Cosmetic-tolerant mode allows CosmeticOnly only.
    let lenient_report = compare_seat_redacted_parity(&auth, &proj, true);
    assert!(lenient_report.verdict.passed);
    assert_eq!(lenient_report.verdict.cosmetic_count, 1);

    // StateCountDrift and FatalRulesMismatch always block.
    proj.stack_count = 2;
    let drift_report = compare_seat_redacted_parity(&auth, &proj, true);
    assert!(!drift_report.verdict.passed);
    assert_eq!(drift_report.verdict.state_count_drift_count, 1);

    proj.seats[1].life_total = 35;
    let fatal_report = compare_seat_redacted_parity(&auth, &proj, true);
    assert!(!fatal_report.verdict.passed);
    assert_eq!(fatal_report.verdict.fatal_rules_count, 1);
    assert_eq!(
        fatal_report.verdict.max_severity,
        Some(OracleMismatchSeverity::FatalRulesMismatch)
    );

    // Empty mismatch slice passes unconditionally.
    let empty: Vec<OracleMismatch> = Vec::new();
    let ok = evaluate_parity_gate(&empty, false);
    assert!(ok.passed);
    assert_eq!(ok.max_severity, None);
}

#[test]
fn bounded_seed_replay_stability_is_deterministic_and_enforces_bounds() {
    let report = check_seed_replay_stability(ReplayStabilityConfig {
        seed: 0x00C0_FFEE_2026_1227,
        step_count: 32,
    })
    .expect("valid step budget");
    assert!(report.passed);
    assert_eq!(report.steps_executed, 32);
    assert_eq!(report.first_digest, report.second_digest);
    assert_eq!(report.mismatch_count, 0);

    // Different seed must produce a distinct digest.
    let other = check_seed_replay_stability(ReplayStabilityConfig {
        seed: 0x00C0_FFEE_2026_1228,
        step_count: 32,
    })
    .expect("valid step budget");
    assert!(other.passed);
    assert_ne!(report.combined_digest, other.combined_digest);

    // Zero steps and over-budget steps fail closed.
    assert_eq!(
        check_seed_replay_stability(ReplayStabilityConfig {
            seed: 1,
            step_count: 0,
        }),
        Err(ReplayStabilityError::ZeroSteps)
    );
    assert_eq!(
        check_seed_replay_stability(ReplayStabilityConfig {
            seed: 1,
            step_count: MAX_REPLAY_STEPS + 1,
        }),
        Err(ReplayStabilityError::StepBudgetExceeded {
            requested: MAX_REPLAY_STEPS + 1,
            max_allowed: MAX_REPLAY_STEPS,
        })
    );
}
