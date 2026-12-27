//! Integration tests for rotated 4-seat AI playtest invariant soak.

use ef_commander_ai_playtest::{
    POD_SEAT_COUNT, PlaytestError, PlaytestInvariantsConfig, SoakAssetKind, SoakAssetOutcome,
    run_playtest_invariants_soak, should_forfeit_asset, step_autopass_cycle_passes,
};

#[test]
fn soak_passes_all_invariants_and_is_deterministic() {
    let cfg = PlaytestInvariantsConfig::default();
    let r1 = run_playtest_invariants_soak(&cfg).expect("first soak succeeds");
    let r2 = run_playtest_invariants_soak(&cfg).expect("second soak succeeds");
    assert_eq!(r1, r2);
    assert!(r1.all_invariants_passed);
    assert_eq!(r1.matches_simulated, 16);
    assert_eq!(r1.total_apnap_cycles, 192);
    assert!(r1.resolved_pass_cycles > 0);
    assert!(r1.max_consecutive_passes <= POD_SEAT_COUNT);
    assert_eq!(r1.hidden_decklist_leaks, 0);
    assert_eq!(r1.starter_losses, 0);
    assert_eq!(r1.learned_design_losses, 0);
    assert_eq!(r1.pending_satchel_forfeits, 48);
    assert_eq!(r1.final_starters_total, 8);
    assert_eq!(r1.final_designs_total, 12);
    assert_eq!(r1.digest_hex.len(), 16);

    let different = run_playtest_invariants_soak(&PlaytestInvariantsConfig {
        seed: cfg.seed ^ 0xFFFF,
        ..cfg
    })
    .expect("alternate seed soak succeeds");
    assert_ne!(r1.digest_hex, different.digest_hex);
}

#[test]
fn soak_rejects_zero_limits_and_bounds_pass_counter() {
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

    let mut passes = 0u8;
    for expected in 1..=POD_SEAT_COUNT {
        let (next, resolved) = step_autopass_cycle_passes(passes, true);
        assert_eq!(next, expected);
        assert_eq!(resolved, expected == POD_SEAT_COUNT);
        passes = next;
    }
    assert_eq!(
        step_autopass_cycle_passes(u8::MAX, true),
        (POD_SEAT_COUNT, true)
    );
    assert_eq!(step_autopass_cycle_passes(3, false), (0, false));
}

#[test]
fn asset_forfeit_predicate_protects_starters_and_designs() {
    assert!(!should_forfeit_asset(SoakAssetOutcome {
        kind: SoakAssetKind::StarterDeck,
        match_lost: true,
    }));
    assert!(!should_forfeit_asset(SoakAssetOutcome {
        kind: SoakAssetKind::LearnedDesign,
        match_lost: true,
    }));
    assert!(!should_forfeit_asset(SoakAssetOutcome {
        kind: SoakAssetKind::PendingSatchel,
        match_lost: false,
    }));
    assert!(should_forfeit_asset(SoakAssetOutcome {
        kind: SoakAssetKind::PendingSatchel,
        match_lost: true,
    }));
}
