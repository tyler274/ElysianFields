use ef_commander_chaos_simulator::{
    BoundedChaosPod, ChaosBoundsError, ChaosTerminationReason, DEFAULT_CHAOS_SEED,
    MAX_CHAOS_POD_PLAYERS, MAX_CHAOS_TURN_CAP, MAX_TOKEN_STORM_CAP, MIN_CHAOS_POD_PLAYERS,
    MIN_CHAOS_TURN_CAP, clamp_chaos_turn_cap_pure, clamp_pod_player_count_pure,
    clamp_token_storm_cap_pure, derive_chaos_turn_seed, derive_deterministic_rng,
};

#[test]
fn pod_validation_turn_cap_and_deterministic_seed_derivation() {
    assert_eq!(clamp_pod_player_count_pure(0), MIN_CHAOS_POD_PLAYERS);
    assert_eq!(clamp_pod_player_count_pure(99), MAX_CHAOS_POD_PLAYERS);
    assert_eq!(clamp_chaos_turn_cap_pure(0), MIN_CHAOS_TURN_CAP);
    assert_eq!(clamp_chaos_turn_cap_pure(9_999), MAX_CHAOS_TURN_CAP);
    assert_eq!(clamp_token_storm_cap_pure(0), 1);
    assert_eq!(clamp_token_storm_cap_pure(u32::MAX), MAX_TOKEN_STORM_CAP);

    assert_eq!(
        BoundedChaosPod::new(DEFAULT_CHAOS_SEED, 0, 1, 10, 100),
        Err(ChaosBoundsError::InvalidPodPlayerCount { players: 1 })
    );
    assert_eq!(
        BoundedChaosPod::new(DEFAULT_CHAOS_SEED, 0, 7, 10, 100),
        Err(ChaosBoundsError::InvalidPodPlayerCount { players: 7 })
    );
    assert_eq!(
        BoundedChaosPod::new(DEFAULT_CHAOS_SEED, 0, 4, 0, 100),
        Err(ChaosBoundsError::InvalidTurnCap { turn_cap: 0 })
    );
    assert_eq!(
        BoundedChaosPod::new(DEFAULT_CHAOS_SEED, 0, 4, 201, 100),
        Err(ChaosBoundsError::InvalidTurnCap { turn_cap: 201 })
    );
    assert_eq!(
        BoundedChaosPod::new(DEFAULT_CHAOS_SEED, 0, 4, 10, 0),
        Err(ChaosBoundsError::InvalidTokenStormCap { cap: 0 })
    );

    // Deterministic seed derivation is strictly reproducible across invocations.
    let s1 = derive_chaos_turn_seed(DEFAULT_CHAOS_SEED, 7, 3);
    let s2 = derive_chaos_turn_seed(DEFAULT_CHAOS_SEED, 7, 3);
    let s3 = derive_chaos_turn_seed(DEFAULT_CHAOS_SEED, 7, 4);
    assert_eq!(s1, s2);
    assert_ne!(s1, s3);
    let mut r1 = derive_deterministic_rng(DEFAULT_CHAOS_SEED, 7, 3);
    let mut r2 = derive_deterministic_rng(DEFAULT_CHAOS_SEED, 7, 3);
    assert_eq!(r1.next_u64(), r2.next_u64());

    // Advance turns until hitting turn cap, then verify fail-closed rejection.
    let mut pod = BoundedChaosPod::new(DEFAULT_CHAOS_SEED, 1, 4, 2, 50).expect("valid pod");
    assert_eq!(pod.advance_turn(), Ok(ChaosTerminationReason::Active));
    assert_eq!(pod.turn(), 1);
    assert_eq!(
        pod.advance_turn(),
        Ok(ChaosTerminationReason::TurnCapReached)
    );
    assert_eq!(pod.turn(), 2);
    assert_eq!(
        pod.advance_turn(),
        Err(ChaosBoundsError::PodAlreadyTerminated {
            reason: ChaosTerminationReason::TurnCapReached
        })
    );
}

#[test]
fn token_storm_conservation_and_fail_closed_termination() {
    let mut pod = BoundedChaosPod::new(DEFAULT_CHAOS_SEED, 2, 4, 10, 100).expect("valid pod");
    let d0 = pod.digest_u64();

    assert_eq!(
        pod.spawn_tokens(0),
        Err(ChaosBoundsError::ZeroTokenSpawnRequest)
    );
    assert_eq!(pod.spawn_tokens(70), Ok((70, 0)));
    assert_eq!(pod.active_tokens(), 70);
    assert_eq!(pod.destroy_tokens(20), 20);
    assert_eq!(pod.active_tokens(), 50);
    assert!(pod.is_token_conserved());
    assert_ne!(pod.digest_u64(), d0);

    // Overflowing remaining headroom (50) drops excess and terminates fail-closed.
    assert_eq!(pod.spawn_tokens(80), Ok((50, 30)));
    assert_eq!(pod.active_tokens(), 100);
    assert_eq!(pod.total_tokens_granted(), 120);
    assert_eq!(pod.total_tokens_dropped(), 30);
    assert_eq!(pod.total_tokens_destroyed(), 20);
    assert!(pod.is_token_conserved());
    assert_eq!(
        pod.termination(),
        ChaosTerminationReason::TokenStormCapExceeded
    );
    assert_eq!(
        pod.spawn_tokens(1),
        Err(ChaosBoundsError::PodAlreadyTerminated {
            reason: ChaosTerminationReason::TokenStormCapExceeded
        })
    );

    // Single-survivor elimination check on a fresh pod.
    let mut duel = BoundedChaosPod::new(DEFAULT_CHAOS_SEED, 3, 2, 10, 100).expect("valid 2p pod");
    assert_eq!(
        duel.eliminate_player(),
        Ok(ChaosTerminationReason::SingleSurvivor)
    );
    assert_eq!(
        duel.eliminate_player(),
        Err(ChaosBoundsError::PodAlreadyTerminated {
            reason: ChaosTerminationReason::SingleSurvivor
        })
    );
}
