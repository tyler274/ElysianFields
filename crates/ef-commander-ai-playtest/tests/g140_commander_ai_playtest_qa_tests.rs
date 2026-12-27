//! Integration QA contracts for `ef-commander-ai-playtest`:
//! config validation guards, seeded reproducibility, basis-point fairness
//! conservation, bounded auto-pass soak invariants, and complex pod QA contracts.

#![forbid(unsafe_code)]

use ef_commander_ai_playtest::{
    COMMANDER_TAX_STEP, ComplexPodQaConfig, LETHAL_COMMANDER_DAMAGE, POD_SEAT_COUNT, PlaytestError,
    PlaytestFairnessReport, PlaytestInvariantsConfig, PlaytestInvariantsReport, PodOutcomeKind,
    PodPlaytestConfig, SCORE_MAX_BPS, SoakAssetKind, SoakAssetOutcome, TOTAL_BASIS_POINTS,
    add_commander_damage_pure, clamp_bps, compute_commander_tax, is_lethal_commander_damage,
    run_commander_ai_playtest, run_commander_ai_pods, run_complex_pod_qa_suite,
    run_playtest_invariants_soak, should_forfeit_asset, simulate_single_pod,
    step_autopass_cycle_passes, validate_config,
};
use ef_mtg_bot_ai::DeckArchetype;

#[test]
fn config_validation_and_zero_limit_guards_fail_closed() {
    assert!(validate_config(&PodPlaytestConfig::default()).is_ok());

    let bad_pods = PodPlaytestConfig {
        pods_count: 0,
        ..PodPlaytestConfig::default()
    };
    assert!(matches!(
        run_commander_ai_playtest(&bad_pods),
        Err(PlaytestError::InvalidConfig { .. })
    ));
    assert!(matches!(
        run_commander_ai_pods(&bad_pods),
        Err(PlaytestError::InvalidConfig { .. })
    ));

    let bad_turns = PodPlaytestConfig {
        max_turns_per_pod: 0,
        ..PodPlaytestConfig::default()
    };
    assert!(matches!(
        validate_config(&bad_turns),
        Err(PlaytestError::InvalidConfig { .. })
    ));

    let bad_actions = PodPlaytestConfig {
        max_actions_per_turn: 0,
        ..PodPlaytestConfig::default()
    };
    assert!(matches!(
        validate_config(&bad_actions),
        Err(PlaytestError::InvalidConfig { .. })
    ));

    let pod_arch = [
        DeckArchetype::CedhMidrangeValue,
        DeckArchetype::GroupHugPolitics,
        DeckArchetype::AristocratsTokens,
        DeckArchetype::VoltronCommanderDamage,
    ];
    assert!(simulate_single_pod(0, 77, pod_arch, 0, 4).is_err());
    assert!(simulate_single_pod(0, 77, pod_arch, 4, 0).is_err());

    let bad_soak_matches = PlaytestInvariantsConfig {
        matches_count: 0,
        ..PlaytestInvariantsConfig::default()
    };
    assert!(matches!(
        run_playtest_invariants_soak(&bad_soak_matches),
        Err(PlaytestError::InvalidConfig { .. })
    ));

    let bad_soak_cycles = PlaytestInvariantsConfig {
        cycles_per_match: 0,
        ..PlaytestInvariantsConfig::default()
    };
    assert!(matches!(
        run_playtest_invariants_soak(&bad_soak_cycles),
        Err(PlaytestError::InvalidConfig { .. })
    ));
}

#[test]
fn seed_reproducibility_fairness_conservation_and_soak_bounds() {
    let cfg = PodPlaytestConfig {
        seed: 2026_1227,
        pods_count: 10,
        max_turns_per_pod: 35,
        max_actions_per_turn: 8,
    };
    let rep_a = run_commander_ai_playtest(&cfg).expect("seed run A succeeds");
    let rep_b = run_commander_ai_playtest(&cfg).expect("seed run B succeeds");
    assert_eq!(rep_a, rep_b);
    assert_eq!(rep_a.pods_played, cfg.pods_count);
    assert!(rep_a.replay_determinism_ok);
    assert_eq!(rep_a.hidden_info_leaks, 0);
    assert!(rep_a.all_checks_passed);

    let alt_cfg = PodPlaytestConfig {
        seed: cfg.seed + 1,
        ..cfg
    };
    let rep_alt = run_commander_ai_playtest(&alt_cfg).expect("alternate seed succeeds");
    assert_ne!(rep_a.report_digest, rep_alt.report_digest);

    let wins_sum: usize = rep_a.seat_stats.iter().map(|s| s.wins).sum();
    let bps_sum: u32 = rep_a.seat_stats.iter().map(|s| s.win_rate_bps).sum();
    assert_eq!(wins_sum, rep_a.winners_decided);
    if rep_a.winners_decided > 0 {
        assert_eq!(bps_sum, TOTAL_BASIS_POINTS);
    } else {
        assert_eq!(bps_sum, 0);
    }

    let rep_json = serde_json::to_string(&rep_a).expect("report serializes");
    let rep_back: PlaytestFairnessReport =
        serde_json::from_str(&rep_json).expect("report deserializes");
    assert_eq!(rep_back, rep_a);

    let records = run_commander_ai_pods(&cfg).expect("pods run succeeds");
    for rec in records {
        assert!(rec.turns_played <= cfg.max_turns_per_pod);
        if rec.outcome == PodOutcomeKind::WinnerDecided {
            assert!(rec.winner_seat.is_some_and(|s| s < 4));
        } else {
            assert_eq!(rec.winner_seat, None);
        }
    }

    for cur in 0..=u8::MAX {
        let (next_pass, resolved) = step_autopass_cycle_passes(cur, true);
        assert!(next_pass <= POD_SEAT_COUNT);
        assert_eq!(resolved, next_pass == POD_SEAT_COUNT);

        let (reset, reset_resolved) = step_autopass_cycle_passes(cur, false);
        assert_eq!(reset, 0);
        assert!(!reset_resolved);
    }

    for lost in [false, true] {
        assert!(!should_forfeit_asset(SoakAssetOutcome {
            kind: SoakAssetKind::StarterDeck,
            match_lost: lost,
        }));
        assert!(!should_forfeit_asset(SoakAssetOutcome {
            kind: SoakAssetKind::LearnedDesign,
            match_lost: lost,
        }));
        assert_eq!(
            should_forfeit_asset(SoakAssetOutcome {
                kind: SoakAssetKind::PendingSatchel,
                match_lost: lost,
            }),
            lost
        );
    }

    let soak_cfg = PlaytestInvariantsConfig {
        seed: 0xABCD_1234_5678_90EF,
        matches_count: 8,
        cycles_per_match: 10,
        decklists_visible: false,
        initial_starters_per_seat: 2,
        initial_designs_per_seat: 3,
    };
    let soak_a = run_playtest_invariants_soak(&soak_cfg).expect("soak A succeeds");
    let soak_b = run_playtest_invariants_soak(&soak_cfg).expect("soak B succeeds");
    assert_eq!(soak_a, soak_b);
    assert!(soak_a.all_invariants_passed);
    assert!(soak_a.max_consecutive_passes <= POD_SEAT_COUNT);
    assert_eq!(soak_a.hidden_decklist_leaks, 0);
    assert_eq!(soak_a.starter_losses, 0);
    assert_eq!(soak_a.learned_design_losses, 0);
    assert_eq!(soak_a.digest_hex.len(), 16);

    let soak_json = serde_json::to_string(&soak_a).expect("soak report serializes");
    let soak_back: PlaytestInvariantsReport =
        serde_json::from_str(&soak_json).expect("soak report deserializes");
    assert_eq!(soak_back, soak_a);
}

#[test]
fn complex_pod_qa_damage_tax_and_redaction_contracts() {
    assert_eq!(compute_commander_tax(0), 0);
    assert_eq!(compute_commander_tax(1), COMMANDER_TAX_STEP);
    assert_eq!(compute_commander_tax(3), 3 * COMMANDER_TAX_STEP);

    assert_eq!(clamp_bps(u16::MAX), SCORE_MAX_BPS);
    assert!(!is_lethal_commander_damage(LETHAL_COMMANDER_DAMAGE - 1));
    assert!(is_lethal_commander_damage(LETHAL_COMMANDER_DAMAGE));
    assert!(is_lethal_commander_damage(u32::MAX));

    let total = add_commander_damage_pure(15, 6);
    assert_eq!(total, LETHAL_COMMANDER_DAMAGE);
    assert!(is_lethal_commander_damage(total));
    assert_eq!(add_commander_damage_pure(u32::MAX, 5), u32::MAX);

    let suite_cfg = ComplexPodQaConfig::default();
    let suite_a = run_complex_pod_qa_suite(&suite_cfg);
    let suite_b = run_complex_pod_qa_suite(&suite_cfg);
    assert_eq!(suite_a, suite_b);
    assert!(suite_a.all_checks_passed);
    assert_eq!(suite_a.closed_visibility_leaks, 0);
}
