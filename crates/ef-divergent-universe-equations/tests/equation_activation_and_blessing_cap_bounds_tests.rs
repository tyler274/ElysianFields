use ef_divergent_universe_equations::equation_activation_and_blessing_cap_bounds::{
    DEFAULT_PATH_BLESSING_CAP, EQUATION_BOUNDS_KANI_HARNESS_COUNT, HARD_PATH_BLESSING_CAP,
    add_blessing_clamped_pure, clamp_blessing_count_pure, compute_equation_synergy_bps_pure,
    evaluate_equation_bounds, highest_equation_tier_pure,
};
use ef_divergent_universe_equations::extraction_scaling_and_retention::{
    BASE_BPS, MAX_REWARD_MULTIPLIER_BPS,
};

#[test]
fn equation_tiers_and_blessing_caps_hold_across_boundaries() {
    assert_eq!(EQUATION_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_blessing_count_pure(255, 255), HARD_PATH_BLESSING_CAP);
    assert_eq!(
        add_blessing_clamped_pure(15, 10, DEFAULT_PATH_BLESSING_CAP),
        (16, 1)
    );
    assert_eq!(
        add_blessing_clamped_pure(16, 5, DEFAULT_PATH_BLESSING_CAP),
        (16, 0)
    );

    assert_eq!(highest_equation_tier_pure(1, 1), 0);
    assert_eq!(highest_equation_tier_pure(2, 0), 0);
    assert_eq!(highest_equation_tier_pure(2, 1), 1);
    assert_eq!(highest_equation_tier_pure(4, 2), 2);
    assert_eq!(highest_equation_tier_pure(6, 3), 3);
}

#[test]
fn synergy_multiplier_is_bounded_monotonic_and_digest_deterministic() {
    let r0 = evaluate_equation_bounds(0, 0, DEFAULT_PATH_BLESSING_CAP);
    let r1 = evaluate_equation_bounds(2, 1, DEFAULT_PATH_BLESSING_CAP);
    let r2 = evaluate_equation_bounds(4, 2, DEFAULT_PATH_BLESSING_CAP);
    let r3 = evaluate_equation_bounds(6, 3, DEFAULT_PATH_BLESSING_CAP);
    let rmax = evaluate_equation_bounds(255, 255, HARD_PATH_BLESSING_CAP);

    assert_eq!(r0.synergy_multiplier_bps, BASE_BPS);
    assert!(r1.synergy_multiplier_bps > r0.synergy_multiplier_bps);
    assert!(r2.synergy_multiplier_bps > r1.synergy_multiplier_bps);
    assert!(r3.synergy_multiplier_bps > r2.synergy_multiplier_bps);
    assert!(rmax.synergy_multiplier_bps <= MAX_REWARD_MULTIPLIER_BPS);
    assert_eq!(
        compute_equation_synergy_bps_pure(255, 255, HARD_PATH_BLESSING_CAP),
        rmax.synergy_multiplier_bps
    );
    assert_eq!(
        r3.digest,
        evaluate_equation_bounds(6, 3, DEFAULT_PATH_BLESSING_CAP).digest
    );
    assert_ne!(r2.digest, r3.digest);
}
