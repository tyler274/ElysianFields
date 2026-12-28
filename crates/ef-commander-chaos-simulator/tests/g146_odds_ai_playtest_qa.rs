#![forbid(unsafe_code)]
//! G146 bounded chaos pod turn-cap, token-storm conservation, deterministic seed
//! mixing, and showcase parity QA suite for `ef-commander-chaos-simulator`.

use ef_commander_chaos_simulator::{
    BoundedChaosPod, ChaosBoundsError, MAX_CHAOS_POD_PLAYERS, MAX_CHAOS_TURN_CAP,
    MAX_TOKEN_STORM_CAP, MIN_CHAOS_POD_PLAYERS, MIN_CHAOS_TURN_CAP, advance_pod_turn_pure,
    allocate_storm_tokens_pure, clamp_chaos_turn_cap_pure, clamp_pod_player_count_pure,
    clamp_token_storm_cap_pure, mix_turn_seed_pure, run_commander_chaos_sim_showcase,
};

#[test]
fn g146_chaos_bounds_clamp_and_conserve_storm_tokens() {
    assert_eq!(clamp_pod_player_count_pure(0), MIN_CHAOS_POD_PLAYERS);
    assert_eq!(clamp_pod_player_count_pure(u8::MAX), MAX_CHAOS_POD_PLAYERS);
    assert_eq!(clamp_chaos_turn_cap_pure(0), MIN_CHAOS_TURN_CAP);
    assert_eq!(clamp_chaos_turn_cap_pure(u32::MAX), MAX_CHAOS_TURN_CAP);
    assert_eq!(clamp_token_storm_cap_pure(0), 1);
    assert_eq!(clamp_token_storm_cap_pure(u32::MAX), MAX_TOKEN_STORM_CAP);

    let (next_turn, capped) = advance_pod_turn_pure(200, 50);
    assert_eq!(next_turn, 50);
    assert!(capped);

    let (new_active, granted, dropped, hit_cap) = allocate_storm_tokens_pure(80, 100, 45);
    assert_eq!(new_active, 100);
    assert_eq!(granted, 20);
    assert_eq!(dropped, 25);
    assert_eq!(granted + dropped, 45);
    assert!(hit_cap);

    assert_eq!(mix_turn_seed_pure(42, 7, 99), mix_turn_seed_pure(42, 7, 99));
    assert_ne!(mix_turn_seed_pure(42, 7, 99), mix_turn_seed_pure(42, 8, 99));

    assert!(matches!(
        BoundedChaosPod::new(1, 0, 1, 10, 100),
        Err(ChaosBoundsError::InvalidPodPlayerCount { .. })
    ));
    assert!(matches!(
        BoundedChaosPod::new(1, 0, 4, 0, 100),
        Err(ChaosBoundsError::InvalidTurnCap { .. })
    ));
    assert!(matches!(
        BoundedChaosPod::new(1, 0, 4, 10, 0),
        Err(ChaosBoundsError::InvalidTokenStormCap { .. })
    ));
}

#[test]
fn g146_chaos_showcase_is_deterministic_and_passes_all_bridges() {
    let first = run_commander_chaos_sim_showcase().expect("first chaos showcase");
    let second = run_commander_chaos_sim_showcase().expect("second chaos showcase");
    assert_eq!(first, second);
    assert!(first.all_checks_passed);
    assert!(first.bridges.all_bridges_ok);
    assert_ne!(first.report_digest, 0);
}
