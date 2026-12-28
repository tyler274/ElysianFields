#![forbid(unsafe_code)]

use ef_diff_gameplay::{
    AuthoritativeMatchSnapshot, AuthoritativeSeatState, COMMANDER_POD_SEATS, DecklistExposureMode,
    DiffFuzzConfig, DivergenceSeverity, GameplayDiffSuiteReport, MAX_REPLAY_STEPS, MAX_SEAT_INDEX,
    OracleMismatchSeverity, OracleViewer, ReplayStabilityConfig, ReplayStabilityError,
    bounded_replay_digest_pair, check_seed_replay_stability, classify_seat_redaction_leak,
    compare_seat_redacted_parity, diff_json_values, digest_sorted_card_ids,
    escape_json_pointer_token, fnv1a_json_hash, project_redacted_client_view,
    run_gameplay_diff_suite,
};
use serde_json::json;

fn sample_match(decklist_exposure: DecklistExposureMode) -> AuthoritativeMatchSnapshot {
    let seats = (0..COMMANDER_POD_SEATS as u8)
        .map(|seat_id| {
            let base = u32::from(seat_id) * 100;
            AuthoritativeSeatState {
                seat_id,
                life_total: 40,
                commander_tax: 0,
                poison_counters: 0,
                commander_ids: vec![base + 1],
                hand_card_ids: vec![base + 10, base + 11],
                decklist_card_ids: vec![base + 1, base + 10, base + 11, base + 20],
                library_count: 96,
                hidden_library_top_ids: vec![base + 20],
                battlefield_ids: vec![base + 30],
                graveyard_ids: Vec::new(),
                exile_ids: Vec::new(),
                cosmetic_tag_hash: u64::from(seat_id + 10),
            }
        })
        .collect();
    AuthoritativeMatchSnapshot {
        turn_number: 3,
        active_seat: 1,
        stack_count: 0,
        rule0_banlist_hash: 0xDEAD_BEEF_1234_5678,
        decklist_exposure,
        seats,
    }
}

#[test]
fn json_pointer_diff_escaping_and_order_independent_hash() {
    assert_eq!(escape_json_pointer_token("a/b~c/d~"), "a~1b~0c~1d~0");

    let expected = json!({
        "a/b": 1,
        "~meta": { "life": 40, "tags": ["ok", "clean"] },
        "removed": true
    });
    let actual = json!({
        "a/b": 2,
        "~meta": { "life": 40, "tags": ["ok", "drift", "extra"] },
        "added": "x"
    });
    let divs = diff_json_values("qa_oracle", 7, &expected, &actual);
    assert!(divs.iter().all(|d| d.severity == DivergenceSeverity::Error));
    let paths: Vec<&str> = divs.iter().map(|d| d.json_path.as_str()).collect();
    assert!(paths.contains(&"/a~1b"));
    assert!(paths.contains(&"/~0meta/tags"));
    assert!(paths.contains(&"/~0meta/tags/1"));
    assert!(paths.contains(&"/removed"));
    assert!(paths.contains(&"/added"));

    // Object key order must not affect fnv1a_json_hash.
    let v1 = json!({ "z": 1, "a": { "y": true, "b": "hi" } });
    let v2 = json!({ "a": { "b": "hi", "y": true }, "z": 1 });
    assert_eq!(fnv1a_json_hash(&v1), fnv1a_json_hash(&v2));
    assert_ne!(fnv1a_json_hash(&v1), fnv1a_json_hash(&json!({ "z": 2 })));

    assert_eq!(
        digest_sorted_card_ids(&[30, 10, 20]),
        digest_sorted_card_ids(&[20, 30, 10])
    );
    assert_ne!(
        digest_sorted_card_ids(&[10, 20]),
        digest_sorted_card_ids(&[10, 21])
    );
}

#[test]
fn redaction_privacy_oracles_and_severity_gating() {
    assert_eq!(COMMANDER_POD_SEATS, 4);
    assert_eq!(MAX_SEAT_INDEX, 3);
    assert!(OracleMismatchSeverity::CosmeticOnly < OracleMismatchSeverity::StateCountDrift);
    assert!(OracleMismatchSeverity::StateCountDrift < OracleMismatchSeverity::FatalRulesMismatch);
    assert!(
        OracleMismatchSeverity::FatalRulesMismatch < OracleMismatchSeverity::CriticalPrivacyLeak
    );
    assert!(!OracleMismatchSeverity::CosmeticOnly.is_always_blocking());
    assert!(OracleMismatchSeverity::StateCountDrift.is_always_blocking());

    for mode in [
        DecklistExposureMode::Closed,
        DecklistExposureMode::CommandersOnly,
        DecklistExposureMode::Open,
    ] {
        let auth = sample_match(mode);
        for viewer in [
            OracleViewer::Seat(0),
            OracleViewer::Seat(2),
            OracleViewer::Spectator,
            OracleViewer::HostValidator,
        ] {
            let proj = project_redacted_client_view(&auth, viewer);
            let report = compare_seat_redacted_parity(&auth, &proj, false);
            assert!(report.verdict.passed, "mode={mode:?} viewer={viewer:?}");
            assert_eq!(report.verdict.privacy_leak_count, 0);
        }
    }

    // Tampering a non-owner projection triggers CriticalPrivacyLeak fail-closed.
    let auth = sample_match(DecklistExposureMode::CommandersOnly);
    let mut leaked = project_redacted_client_view(&auth, OracleViewer::Seat(1));
    leaked.seats[0].visible_hand_card_ids.push(10);
    leaked.seats[0].visible_non_commander_ids.push(20);
    leaked.seats[0].exposed_library_top_ids.push(20);
    let leak_report = compare_seat_redacted_parity(&auth, &leaked, true);
    assert!(!leak_report.verdict.passed);
    assert_eq!(
        leak_report.verdict.max_severity,
        Some(OracleMismatchSeverity::CriticalPrivacyLeak)
    );
    assert!(leak_report.verdict.privacy_leak_count >= 3);

    // Cosmetic drift only passes when allow_cosmetic == true.
    let mut cosmetic = project_redacted_client_view(&auth, OracleViewer::Spectator);
    cosmetic.seats[0].cosmetic_tag_hash ^= 1;
    assert!(
        !compare_seat_redacted_parity(&auth, &cosmetic, false)
            .verdict
            .passed
    );
    assert!(
        compare_seat_redacted_parity(&auth, &cosmetic, true)
            .verdict
            .passed
    );

    assert_eq!(
        classify_seat_redaction_leak(false, 1, 0, DecklistExposureMode::Closed, 0, 1, 0),
        Some(OracleMismatchSeverity::CriticalPrivacyLeak)
    );
    assert_eq!(
        classify_seat_redaction_leak(true, 0, 1, DecklistExposureMode::Closed, 5, 5, 5),
        None
    );
}

#[test]
fn replay_stability_bounds_and_suite_report_determinism() {
    assert_eq!(bounded_replay_digest_pair(42, 0), None);
    assert_eq!(bounded_replay_digest_pair(42, MAX_REPLAY_STEPS + 1), None);
    let (d1, d2) = bounded_replay_digest_pair(42, 16).expect("valid bounded replay");
    assert_eq!(d1, d2);

    assert_eq!(
        check_seed_replay_stability(ReplayStabilityConfig {
            seed: 7,
            step_count: 0,
        }),
        Err(ReplayStabilityError::ZeroSteps)
    );
    assert_eq!(
        check_seed_replay_stability(ReplayStabilityConfig {
            seed: 7,
            step_count: MAX_REPLAY_STEPS + 1,
        }),
        Err(ReplayStabilityError::StepBudgetExceeded {
            requested: MAX_REPLAY_STEPS + 1,
            max_allowed: MAX_REPLAY_STEPS,
        })
    );
    let rep_a = check_seed_replay_stability(ReplayStabilityConfig {
        seed: 99,
        step_count: 24,
    })
    .expect("valid stability check");
    let rep_b = check_seed_replay_stability(ReplayStabilityConfig {
        seed: 99,
        step_count: 24,
    })
    .expect("repeat stability check");
    assert!(rep_a.passed);
    assert_eq!(rep_a, rep_b);

    let cfg = DiffFuzzConfig {
        base_seed: 0xC0FF_EE42,
        seed_count: 16,
        steps_per_seed: 12,
    };
    let s1 = run_gameplay_diff_suite(&cfg);
    let s2 = run_gameplay_diff_suite(&cfg);
    assert!(s1.passed);
    assert_eq!(s1.total_divergences, 0);
    assert_eq!(s1.oracles.len(), 5);
    assert_eq!(s1, s2);

    let json = serde_json::to_string(&s1).expect("serialize suite report");
    let decoded: GameplayDiffSuiteReport =
        serde_json::from_str(&json).expect("deserialize suite report");
    assert_eq!(decoded, s1);
}
