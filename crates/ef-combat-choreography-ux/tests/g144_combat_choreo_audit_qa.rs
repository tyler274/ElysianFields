#![forbid(unsafe_code)]

use ef_combat_choreography_ux::{
    BlockerDamageSpec, CombatDamageError, CombatDamageStrikePhase, CombatJuiceRequest,
    CombatKeywordFlags, CombatMotionMode, FinisherTier, Keyword, MAX_CAMERA_SHAKE_BPS,
    MAX_HIT_STOP_FRAMES_REDUCED_MOTION, MAX_HIT_STOP_FRAMES_STANDARD, MAX_ORDERED_BLOCKERS,
    MIN_AUDIO_DUCK_FLOOR_BPS, REDUCED_MOTION_MAX_FLASH_BPS, REDUCED_MOTION_MIN_COOLDOWN_MS,
    STANDARD_MIN_COOLDOWN_MS, ViewportPoint, assign_combat_damage_ordered, build_combat_juice_plan,
    build_commander_lightning_cue, build_intaglio_finisher_cue, compute_hit_stop_schedule,
    sample_ducking_gain_bps, sample_shake_envelope_bps, thunder_delay_ms_from_distance,
};

#[test]
fn reduced_motion_enforces_hit_stop_flash_cooldown_and_zero_shake() {
    let all_keywords = CombatKeywordFlags { bits: 0b0001_1111 };

    let hs = compute_hit_stop_schedule(
        all_keywords,
        true,
        u32::MAX,
        CombatMotionMode::ReducedMotion,
    );
    assert!(hs.total_frames_60hz <= MAX_HIT_STOP_FRAMES_REDUCED_MOTION);

    let std_hs =
        compute_hit_stop_schedule(all_keywords, true, u32::MAX, CombatMotionMode::Standard);
    assert!(std_hs.total_frames_60hz <= MAX_HIT_STOP_FRAMES_STANDARD);

    let cue =
        build_commander_lightning_cue(true, 10_000, u16::MAX, CombatMotionMode::ReducedMotion);
    assert!(cue.flash_intensity_bps <= REDUCED_MOTION_MAX_FLASH_BPS);
    assert!(cue.min_cooldown_ms >= REDUCED_MOTION_MIN_COOLDOWN_MS);
    assert_eq!(cue.thunder_delay_ms, thunder_delay_ms_from_distance(10_000));

    let std_cue = build_commander_lightning_cue(true, 1_000, 5_000, CombatMotionMode::Standard);
    assert!(std_cue.min_cooldown_ms >= STANDARD_MIN_COOLDOWN_MS);

    let finisher = build_intaglio_finisher_cue(
        FinisherTier::EssexCrystalMasterwork,
        CombatMotionMode::ReducedMotion,
    );
    assert_eq!(finisher.camera_shake.peak_amplitude_bps, 0);
    assert_eq!(sample_shake_envelope_bps(&finisher.camera_shake, 100), 0);
    assert!(sample_ducking_gain_bps(&finisher.audio_ducking, 100) >= MIN_AUDIO_DUCK_FLOOR_BPS);

    let std_finisher = build_intaglio_finisher_cue(
        FinisherTier::EssexCrystalMasterwork,
        CombatMotionMode::Standard,
    );
    assert!(std_finisher.camera_shake.peak_amplitude_bps <= MAX_CAMERA_SHAKE_BPS);
}

#[test]
fn combat_juice_plan_and_damage_conservation_clamp_extremes() {
    let plan = build_combat_juice_plan(&CombatJuiceRequest {
        attacker_pos: ViewportPoint::from_clamped_i64(-500, 20_000),
        target_positions: vec![ViewportPoint::from_clamped_i64(5_000, 5_000); 32],
        keywords: vec![
            Keyword::FirstStrike,
            Keyword::Deathtouch,
            Keyword::Trample,
            Keyword::Lifelink,
        ],
        impact_damage: 999,
        is_commander_lethal: true,
        rain_intensity_bps: u16::MAX,
        thunder_distance_m: 99_999,
        finisher_tier: FinisherTier::EssexCrystalMasterwork,
        motion_mode: CombatMotionMode::ReducedMotion,
    });
    assert!(plan.hit_stop.total_frames_60hz <= MAX_HIT_STOP_FRAMES_REDUCED_MOTION);
    assert_eq!(plan.finisher_cue.camera_shake.peak_amplitude_bps, 0);
    assert!(plan.lightning_cue.flash_intensity_bps <= REDUCED_MOTION_MAX_FLASH_BPS);

    let trample_flags = CombatKeywordFlags {
        bits: CombatKeywordFlags::TRAMPLE,
    };
    let blockers: Vec<BlockerDamageSpec> = (0..=MAX_ORDERED_BLOCKERS)
        .map(|idx| BlockerDamageSpec {
            blocker_id: idx as u32 + 1,
            toughness: 2,
            already_marked_damage: 0,
            indestructible: false,
        })
        .collect();
    let err = assign_combat_damage_ordered(
        10,
        &blockers,
        trample_flags,
        CombatDamageStrikePhase::Regular,
    )
    .unwrap_err();
    assert!(matches!(
        err,
        CombatDamageError::BlockerCountExceedsCap { .. }
    ));

    let valid_blockers = [
        BlockerDamageSpec {
            blocker_id: 1,
            toughness: 3,
            already_marked_damage: 1,
            indestructible: false,
        },
        BlockerDamageSpec {
            blocker_id: 2,
            toughness: 4,
            already_marked_damage: 0,
            indestructible: true,
        },
    ];
    let assigned = assign_combat_damage_ordered(
        7,
        &valid_blockers,
        trample_flags,
        CombatDamageStrikePhase::Regular,
    )
    .expect("valid assignment");
    let blocker_total: u32 = assigned
        .blocker_results
        .iter()
        .map(|b| b.assigned_damage)
        .sum();
    assert_eq!(blocker_total + assigned.damage_to_defending_player, 7);
    assert_eq!(assigned.total_assigned, 7);
}
