#![forbid(unsafe_code)]

//! G141.43 QA suite for `ef-commander-ai-playtest`:
//! hypergeometric draw-odds BPS bounds, config validation, Smart Auto-Pass
//! cycle termination, hidden-decklist privacy and starter/design retention
//! soak invariants, and deterministic seeded pod playtests.

use ef_commander_ai_playtest::{
    COMMANDER_TAX_STEP, ComplexPodQaConfig, LETHAL_COMMANDER_DAMAGE, POD_SEAT_COUNT, PlaytestError,
    PlaytestInvariantsConfig, PodPlaytestConfig, SCORE_MAX_BPS, SoakAssetKind, SoakAssetOutcome,
    TOTAL_BASIS_POINTS, clamp_bps, compute_commander_tax, hypergeom_at_least_one_bps,
    is_lethal_commander_damage, run_commander_ai_playtest, run_complex_pod_qa_suite,
    run_playtest_invariants_soak, should_forfeit_asset, step_autopass_cycle_passes,
};

#[test]
fn playtest_config_validation_and_hypergeom_bps_bounds() {
    for bad in [
        PodPlaytestConfig {
            pods_count: 0,
            ..PodPlaytestConfig::default()
        },
        PodPlaytestConfig {
            max_turns_per_pod: 0,
            ..PodPlaytestConfig::default()
        },
        PodPlaytestConfig {
            max_actions_per_turn: 0,
            ..PodPlaytestConfig::default()
        },
    ] {
        assert!(matches!(
            run_commander_ai_playtest(&bad),
            Err(PlaytestError::InvalidConfig { .. })
        ));
    }

    assert_eq!(hypergeom_at_least_one_bps(0, 0, 0), 0);
    assert_eq!(hypergeom_at_least_one_bps(0, 5, 3), 0);
    assert_eq!(hypergeom_at_least_one_bps(99, 0, 7), 0);
    assert_eq!(hypergeom_at_least_one_bps(99, 10, 0), 0);
    assert_eq!(hypergeom_at_least_one_bps(99, 99, 1), SCORE_MAX_BPS);
    assert_eq!(hypergeom_at_least_one_bps(99, 200, 1), SCORE_MAX_BPS);
    assert_eq!(hypergeom_at_least_one_bps(10, 4, 7), SCORE_MAX_BPS);
    assert_eq!(
        hypergeom_at_least_one_bps(u32::MAX, u32::MAX, u32::MAX),
        SCORE_MAX_BPS
    );
    assert!(hypergeom_at_least_one_bps(u32::MAX, 1, 1) <= SCORE_MAX_BPS);

    assert_eq!(clamp_bps(u16::MAX), SCORE_MAX_BPS);
    assert_eq!(clamp_bps(0), 0);
    assert_eq!(compute_commander_tax(0), 0);
    assert_eq!(compute_commander_tax(3), COMMANDER_TAX_STEP * 3);
    assert!(!is_lethal_commander_damage(LETHAL_COMMANDER_DAMAGE - 1));
    assert!(is_lethal_commander_damage(LETHAL_COMMANDER_DAMAGE));
    assert!(is_lethal_commander_damage(u32::MAX));
}

#[test]
fn playtest_invariants_soak_autopass_privacy_and_asset_retention() {
    assert!(matches!(
        run_playtest_invariants_soak(&PlaytestInvariantsConfig {
            matches_count: 0,
            ..PlaytestInvariantsConfig::default()
        }),
        Err(PlaytestError::InvalidConfig { .. })
    ));
    assert!(matches!(
        run_playtest_invariants_soak(&PlaytestInvariantsConfig {
            cycles_per_match: 0,
            ..PlaytestInvariantsConfig::default()
        }),
        Err(PlaytestError::InvalidConfig { .. })
    ));

    // Auto-pass counter saturates at POD_SEAT_COUNT (4) and resets on action.
    let mut passes = 0_u8;
    for step in 1..=6_u8 {
        let (next, resolved) = step_autopass_cycle_passes(passes, true);
        assert!(next <= POD_SEAT_COUNT);
        assert_eq!(resolved, step >= POD_SEAT_COUNT);
        passes = next;
    }
    assert_eq!(step_autopass_cycle_passes(passes, false), (0, false));

    // Starter decks and permanent learned designs never forfeit even on defeat.
    for match_lost in [false, true] {
        assert!(!should_forfeit_asset(SoakAssetOutcome {
            kind: SoakAssetKind::StarterDeck,
            match_lost,
        }));
        assert!(!should_forfeit_asset(SoakAssetOutcome {
            kind: SoakAssetKind::LearnedDesign,
            match_lost,
        }));
        assert_eq!(
            should_forfeit_asset(SoakAssetOutcome {
                kind: SoakAssetKind::PendingSatchel,
                match_lost,
            }),
            match_lost
        );
    }

    let cfg = PlaytestInvariantsConfig {
        seed: 0x2026_1414,
        matches_count: 8,
        cycles_per_match: 8,
        decklists_visible: false,
        initial_starters_per_seat: 2,
        initial_designs_per_seat: 3,
    };
    let s1 = run_playtest_invariants_soak(&cfg).expect("soak 1 ok");
    let s2 = run_playtest_invariants_soak(&cfg).expect("soak 2 ok");
    assert_eq!(s1, s2);
    assert!(s1.all_invariants_passed);
    assert!(s1.max_consecutive_passes <= POD_SEAT_COUNT);
    assert_eq!(s1.hidden_decklist_leaks, 0);
    assert_eq!(s1.starter_losses, 0);
    assert_eq!(s1.learned_design_losses, 0);
}

#[test]
fn seeded_pod_fairness_and_complex_pod_qa_determinism() {
    let cfg = PodPlaytestConfig {
        seed: 0xF00D_CAFE,
        pods_count: 6,
        max_turns_per_pod: 30,
        max_actions_per_turn: 6,
    };
    let r1 = run_commander_ai_playtest(&cfg).expect("playtest 1 ok");
    let r2 = run_commander_ai_playtest(&cfg).expect("playtest 2 ok");
    assert_eq!(r1, r2);
    assert!(r1.all_checks_passed);
    assert!(r1.replay_determinism_ok);
    assert_eq!(r1.hidden_info_leaks, 0);
    let bps_sum: u32 = r1.seat_stats.iter().map(|s| s.win_rate_bps).sum();
    if r1.winners_decided > 0 {
        assert_eq!(bps_sum, TOTAL_BASIS_POINTS);
    } else {
        assert_eq!(bps_sum, 0);
    }

    let r_diff = run_commander_ai_playtest(&PodPlaytestConfig {
        seed: 0xF00D_CAFF,
        ..cfg
    })
    .expect("playtest diff seed ok");
    assert_ne!(r1.report_digest, r_diff.report_digest);

    let c1 = run_complex_pod_qa_suite(&ComplexPodQaConfig::default());
    let c2 = run_complex_pod_qa_suite(&ComplexPodQaConfig::default());
    assert_eq!(c1, c2);
    assert!(c1.all_checks_passed);
}
