//! G147.17 E2E tests for `ef-divergent-roguelike-session`: deterministic
//! 3-act progression loop, invariant checks, and bounded floor/curio clamping.

#![forbid(unsafe_code)]

use ef_divergent_roguelike_session::{
    HARD_MAX_RUN_FLOOR, MAX_CURIO_INVENTORY_CAP, advance_run_floor_pure, clamp_curio_cap_pure,
    clamp_max_run_floor_pure, grant_curios_bounded_pure, showcase_divergent_roguelike,
};

#[test]
fn divergent_roguelike_showcase_is_deterministic_and_preserves_invariants() {
    let run_a = showcase_divergent_roguelike();
    let run_b = showcase_divergent_roguelike();
    assert!(run_a.invariants_verified);
    assert!(run_a.nodes_cleared > 0);
    assert!(run_a.duels_won > 0);
    assert_eq!(run_a.replay_digest, run_b.replay_digest);
    assert_eq!(run_a.fragments_remaining, run_b.fragments_remaining);
}

#[test]
fn floor_and_curio_bounds_clamp_adversarial_extremes() {
    let max_floor = clamp_max_run_floor_pure(u16::MAX);
    assert_eq!(max_floor, HARD_MAX_RUN_FLOOR);
    assert_eq!(
        advance_run_floor_pure(max_floor, max_floor, u16::MAX),
        max_floor
    );

    let cap = clamp_curio_cap_pure(u16::MAX);
    assert_eq!(cap, MAX_CURIO_INVENTORY_CAP);
    let outcome = grant_curios_bounded_pure(cap - 2, cap, 10);
    assert_eq!(outcome.count_after, cap);
    assert_eq!(outcome.granted, 2);
    assert_eq!(outcome.rejected, 8);
}
