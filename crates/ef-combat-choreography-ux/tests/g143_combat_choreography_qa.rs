//! G143.32 QA suite for `ef-combat-choreography-ux`.
//!
//! Covers kinetic combat juice reduced-motion safety caps, thunder-delay
//! speed-of-sound clamping, pure-integer slash viewport bounds, ordered
//! combat damage/trample conservation, and deterministic showcase digests.

#![forbid(unsafe_code)]

use ef_combat_choreography_ux::{
    CombatKeywordFlags, CombatMotionMode, JUICE_BPS_FULL, Keyword,
    MAX_HIT_STOP_FRAMES_REDUCED_MOTION, MAX_HIT_STOP_FRAMES_STANDARD, MAX_SLASH_SAMPLES,
    MAX_THUNDER_DISTANCE_M, REDUCED_MOTION_MAX_FLASH_BPS, REDUCED_MOTION_MIN_COOLDOWN_MS,
    SPEED_OF_SOUND_M_PER_S, STANDARD_MIN_COOLDOWN_MS, SlashStyle, ViewportPoint,
    assign_damage_pair_pure, build_blocker_slash_curve, build_commander_lightning_cue,
    compute_hit_stop_schedule, lethal_damage_threshold_pure, showcase_combat_choreography_ux,
    thunder_delay_ms_from_distance,
};

#[test]
fn combat_juice_reduced_motion_caps_hitstop_shake_and_flash_rate() {
    let flags = CombatKeywordFlags::from_keywords(&[
        Keyword::DoubleStrike,
        Keyword::FirstStrike,
        Keyword::Deathtouch,
        Keyword::Trample,
        Keyword::Lifelink,
    ]);

    let std_hs = compute_hit_stop_schedule(flags, true, 99, CombatMotionMode::Standard);
    let red_hs = compute_hit_stop_schedule(flags, true, 99, CombatMotionMode::ReducedMotion);
    assert!(std_hs.total_frames_60hz <= MAX_HIT_STOP_FRAMES_STANDARD);
    assert!(red_hs.total_frames_60hz <= MAX_HIT_STOP_FRAMES_REDUCED_MOTION);

    // Extreme sample count clamps to MAX_SLASH_SAMPLES and coordinates stay in 0..=10_000 BPS.
    let curve = build_blocker_slash_curve(
        ViewportPoint::new(0, 0),
        ViewportPoint::new(JUICE_BPS_FULL, JUICE_BPS_FULL),
        SlashStyle::TrampleBreakthrough,
        999,
        CombatMotionMode::ReducedMotion,
    );
    assert_eq!(curve.samples.len(), MAX_SLASH_SAMPLES);
    for s in &curve.samples {
        assert!(s.point.x_bps <= JUICE_BPS_FULL);
        assert!(s.point.y_bps <= JUICE_BPS_FULL);
        assert!(s.progress_bps <= JUICE_BPS_FULL);
        assert!(s.width_scale_bps <= JUICE_BPS_FULL);
    }

    // Thunder delay matches speed of sound and saturates at MAX_THUNDER_DISTANCE_M.
    assert_eq!(thunder_delay_ms_from_distance(0), 0);
    assert_eq!(
        thunder_delay_ms_from_distance(SPEED_OF_SOUND_M_PER_S),
        1_000
    );
    assert_eq!(
        thunder_delay_ms_from_distance(u32::MAX),
        thunder_delay_ms_from_distance(MAX_THUNDER_DISTANCE_M)
    );

    let std_cue = build_commander_lightning_cue(true, 1_000, 10_000, CombatMotionMode::Standard);
    let red_cue =
        build_commander_lightning_cue(true, 1_000, 10_000, CombatMotionMode::ReducedMotion);
    assert!(std_cue.min_cooldown_ms >= STANDARD_MIN_COOLDOWN_MS);
    assert!(red_cue.min_cooldown_ms >= REDUCED_MOTION_MIN_COOLDOWN_MS);
    assert!(red_cue.flash_intensity_bps <= REDUCED_MOTION_MAX_FLASH_BPS);
}

#[test]
fn combat_damage_ordered_trample_bounds_and_showcase_determinism() {
    // Deathtouch reduces lethal threshold to 1 for any undamaged creature.
    assert_eq!(lethal_damage_threshold_pure(5, 0, true), 1);
    assert_eq!(lethal_damage_threshold_pure(5, 2, false), 3);
    assert_eq!(lethal_damage_threshold_pure(5, 9, false), 0);

    // Trample + Deathtouch assigns 1 to each blocker and spills rest to player.
    let dt_trample = CombatKeywordFlags::from_keywords(&[Keyword::Deathtouch, Keyword::Trample]);
    let (d0, d1, player) = assign_damage_pair_pure(7, 5, 0, 6, 0, dt_trample);
    assert_eq!((d0, d1, player), (1, 1, 5));
    assert_eq!(d0 + d1 + player, 7);

    // Without trample, excess damage stays on blocker 0 and player takes 0.
    let plain = CombatKeywordFlags::from_keywords(&[]);
    let (p0, p1, p_player) = assign_damage_pair_pure(7, 2, 0, 2, 0, plain);
    assert_eq!(p0 + p1 + p_player, 7);
    assert_eq!(p_player, 0);

    let show_a = showcase_combat_choreography_ux();
    let show_b = showcase_combat_choreography_ux();
    assert_eq!(show_a.prediction_digest, show_b.prediction_digest);
}
