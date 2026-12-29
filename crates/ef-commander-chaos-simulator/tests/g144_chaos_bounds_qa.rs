#![forbid(unsafe_code)]

use ef_commander_chaos_simulator::{
    BoundedChaosPod, ChaosBoundsError, MAX_CHAOS_POD_PLAYERS, MAX_CHAOS_TURN_CAP,
    MAX_TOKEN_STORM_CAP, MIN_CHAOS_POD_PLAYERS, MIN_CHAOS_TURN_CAP, advance_pod_turn_pure,
    allocate_storm_tokens_pure, clamp_chaos_turn_cap_pure, clamp_pod_player_count_pure,
    clamp_token_storm_cap_pure, derive_chaos_turn_seed,
};

#[test]
fn g144_chaos_pod_caps_token_conservation_and_seed_determinism() {
    assert_eq!(clamp_pod_player_count_pure(0), MIN_CHAOS_POD_PLAYERS);
    assert_eq!(clamp_pod_player_count_pure(u8::MAX), MAX_CHAOS_POD_PLAYERS);
    assert_eq!(clamp_chaos_turn_cap_pure(0), MIN_CHAOS_TURN_CAP);
    assert_eq!(clamp_chaos_turn_cap_pure(u32::MAX), MAX_CHAOS_TURN_CAP);
    assert_eq!(clamp_token_storm_cap_pure(0), 1);
    assert_eq!(clamp_token_storm_cap_pure(u32::MAX), MAX_TOKEN_STORM_CAP);

    let (next, reached) = advance_pod_turn_pure(MAX_CHAOS_TURN_CAP, u32::MAX);
    assert_eq!(next, MAX_CHAOS_TURN_CAP);
    assert!(reached);

    let (new_active, granted, dropped, capped) = allocate_storm_tokens_pure(90, 100, 35);
    assert_eq!(new_active, 100);
    assert_eq!(granted + dropped, 35);
    assert!(capped);

    assert_eq!(
        derive_chaos_turn_seed(42, 3, 7),
        derive_chaos_turn_seed(42, 3, 7)
    );
    assert_ne!(
        derive_chaos_turn_seed(42, 3, 7),
        derive_chaos_turn_seed(42, 3, 8)
    );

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
