//! Integration tests for kinetic combat choreography hit-stop schedules,
//! blocker slash curves, weather/lightning `343 m/s` sync, and Intaglio finisher cues.

use ef_combat_choreography_ux::{
    CombatJuicePlan, CombatJuiceRequest, CombatKeywordFlags, CombatMotionMode, FinisherTier,
    HitStopPhaseKind, JUICE_BPS_FULL, Keyword, MAX_CAMERA_SHAKE_BPS,
    MAX_HIT_STOP_FRAMES_REDUCED_MOTION, MAX_HIT_STOP_FRAMES_STANDARD, REDUCED_MOTION_MAX_FLASH_BPS,
    REDUCED_MOTION_MIN_COOLDOWN_MS, STANDARD_MIN_COOLDOWN_MS, SlashStyle, ViewportPoint,
    build_blocker_slash_curve, build_combat_juice_plan, build_commander_lightning_cue,
    build_intaglio_finisher_cue, compute_hit_stop_schedule, primary_slash_style,
    sample_ducking_gain_bps, sample_shake_envelope_bps, thunder_delay_ms_from_distance,
};

#[test]
fn slash_curves_stay_in_viewport_and_reflect_keyword_styles() {
    let start = ViewportPoint::new(2_000, 7_500);
    let end = ViewportPoint::new(6_800, 2_500);

    assert_eq!(
        primary_slash_style(&[Keyword::DoubleStrike, Keyword::Trample]),
        SlashStyle::DoubleStrikeTwin
    );
    assert_eq!(
        primary_slash_style(&[Keyword::FirstStrike]),
        SlashStyle::FirstStrikeFlash
    );
    assert_eq!(
        primary_slash_style(&[Keyword::Deathtouch]),
        SlashStyle::DeathtouchVenom
    );
    assert_eq!(
        primary_slash_style(&[Keyword::Trample]),
        SlashStyle::TrampleBreakthrough
    );
    assert_eq!(
        primary_slash_style(&[Keyword::Lifelink]),
        SlashStyle::LifelinkSiphon
    );

    let curve = build_blocker_slash_curve(
        start,
        end,
        SlashStyle::DoubleStrikeTwin,
        11,
        CombatMotionMode::Standard,
    );
    assert!(curve.twin_trail);
    assert_eq!(curve.samples.len(), 11);
    assert_eq!(curve.samples.first().unwrap().point, start);
    assert_eq!(curve.samples.last().unwrap().point, end);
    assert!(curve.samples[5].width_scale_bps > curve.samples[0].width_scale_bps);
    for wp in &curve.samples {
        assert!(wp.point.x_bps <= JUICE_BPS_FULL);
        assert!(wp.point.y_bps <= JUICE_BPS_FULL);
        assert!(wp.width_scale_bps <= JUICE_BPS_FULL);
    }

    let reduced = build_blocker_slash_curve(
        start,
        end,
        SlashStyle::DoubleStrikeTwin,
        11,
        CombatMotionMode::ReducedMotion,
    );
    assert!(reduced.duration_ms < curve.duration_ms);
}

#[test]
fn hit_stop_schedules_model_keywords_and_cap_under_reduced_motion() {
    let flags = CombatKeywordFlags::from_keywords(&[
        Keyword::DoubleStrike,
        Keyword::Trample,
        Keyword::Deathtouch,
        Keyword::Lifelink,
    ]);

    let standard = compute_hit_stop_schedule(flags, true, 9, CombatMotionMode::Standard);
    assert!(standard.total_frames_60hz <= MAX_HIT_STOP_FRAMES_STANDARD);
    assert!(standard.total_ms == u32::from(standard.total_frames_60hz) * 16);
    assert!(
        standard
            .phases
            .iter()
            .any(|p| p.kind == HitStopPhaseKind::FirstStrikeFreeze)
    );
    assert!(
        standard
            .phases
            .iter()
            .any(|p| p.kind == HitStopPhaseKind::RegularStrikeFreeze)
    );
    assert!(
        standard
            .phases
            .iter()
            .any(|p| p.kind == HitStopPhaseKind::DeathtouchLethalFreeze)
    );
    assert!(
        standard
            .phases
            .iter()
            .any(|p| p.kind == HitStopPhaseKind::TrampleBreakFreeze)
    );

    let reduced = compute_hit_stop_schedule(flags, true, 9, CombatMotionMode::ReducedMotion);
    assert!(reduced.capped);
    assert!(reduced.total_frames_60hz <= MAX_HIT_STOP_FRAMES_REDUCED_MOTION);
    assert!(reduced.phases.iter().all(|p| p.time_scale_bps >= 2_500));
}

#[test]
fn lethal_commander_lightning_cue_matches_343_mps_thunder_delay() {
    assert_eq!(thunder_delay_ms_from_distance(0), 0);
    assert_eq!(thunder_delay_ms_from_distance(343), 1_000);
    assert_eq!(thunder_delay_ms_from_distance(686), 2_000);

    let idle = build_commander_lightning_cue(false, 343, 6_000, CombatMotionMode::Standard);
    assert!(!idle.triggered);
    assert_eq!(idle.thunder_delay_ms, 0);
    assert_eq!(idle.flash_intensity_bps, 0);

    let std_strike = build_commander_lightning_cue(true, 343, 6_000, CombatMotionMode::Standard);
    assert!(std_strike.triggered);
    assert_eq!(std_strike.thunder_delay_ms, 1_000);
    assert!(std_strike.min_cooldown_ms >= STANDARD_MIN_COOLDOWN_MS);
    assert_eq!(std_strike.rain_muffle_bps, 3_000);

    let reduced_strike =
        build_commander_lightning_cue(true, 343, 6_000, CombatMotionMode::ReducedMotion);
    assert!(reduced_strike.triggered);
    assert_eq!(reduced_strike.thunder_delay_ms, 1_000);
    assert!(reduced_strike.flash_intensity_bps <= REDUCED_MOTION_MAX_FLASH_BPS);
    assert!(reduced_strike.min_cooldown_ms >= REDUCED_MOTION_MIN_COOLDOWN_MS);
}

#[test]
fn intaglio_finisher_shake_and_ducking_envelopes_and_serde_plan() {
    let std_cue = build_intaglio_finisher_cue(
        FinisherTier::EssexCrystalMasterwork,
        CombatMotionMode::Standard,
    );
    assert!(std_cue.camera_shake.peak_amplitude_bps > 0);
    assert!(std_cue.camera_shake.peak_amplitude_bps <= MAX_CAMERA_SHAKE_BPS);
    assert_eq!(
        sample_shake_envelope_bps(&std_cue.camera_shake, 0),
        std_cue.camera_shake.peak_amplitude_bps
    );
    assert_eq!(
        sample_shake_envelope_bps(
            &std_cue.camera_shake,
            u32::from(std_cue.camera_shake.duration_ms) + 10
        ),
        0
    );

    // Ducking starts at 10_000, dips during hold, recovers cleanly to 10_000.
    let g_start = sample_ducking_gain_bps(&std_cue.audio_ducking, 0);
    let g_hold = sample_ducking_gain_bps(&std_cue.audio_ducking, 100);
    let g_end = sample_ducking_gain_bps(&std_cue.audio_ducking, 2_000);
    assert_eq!(g_start, JUICE_BPS_FULL);
    assert!(g_hold < g_start);
    assert!(g_hold >= std_cue.audio_ducking.master_floor_bps);
    assert_eq!(g_end, JUICE_BPS_FULL);

    let reduced_cue = build_intaglio_finisher_cue(
        FinisherTier::EssexCrystalMasterwork,
        CombatMotionMode::ReducedMotion,
    );
    assert!(reduced_cue.camera_shake.disabled_by_motion_mode);
    assert_eq!(reduced_cue.camera_shake.peak_amplitude_bps, 0);
    assert_eq!(sample_shake_envelope_bps(&reduced_cue.camera_shake, 50), 0);

    let plan = build_combat_juice_plan(&CombatJuiceRequest {
        attacker_pos: ViewportPoint::new(3_000, 8_000),
        target_positions: vec![
            ViewportPoint::new(5_000, 3_000),
            ViewportPoint::new(7_000, 2_000),
        ],
        keywords: vec![Keyword::FirstStrike, Keyword::Trample, Keyword::Lifelink],
        impact_damage: 7,
        is_commander_lethal: true,
        rain_intensity_bps: 8_000,
        thunder_distance_m: 172,
        finisher_tier: FinisherTier::EssexCrystalMasterwork,
        motion_mode: CombatMotionMode::Standard,
    });
    assert_eq!(plan.slash_curves.len(), 2);
    assert!(plan.lightning_cue.triggered);

    let json_1 = serde_json::to_string(&plan).expect("serialize CombatJuicePlan");
    let decoded: CombatJuicePlan =
        serde_json::from_str(&json_1).expect("deserialize CombatJuicePlan");
    let json_2 = serde_json::to_string(&decoded).expect("reserialize CombatJuicePlan");
    assert_eq!(json_1, json_2);
    assert_eq!(plan, decoded);
}
