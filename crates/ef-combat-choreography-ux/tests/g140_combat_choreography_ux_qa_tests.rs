//! Integration QA contracts for `ef-combat-choreography-ux`:
//! attack/block staging guards, kinetic juice accessibility caps (`ReducedMotion`),
//! `343 m/s` lethal thunder delay, CR 510 damage conservation, and showcase determinism.

#![forbid(unsafe_code)]

use ef_combat_choreography_ux::{
    AttackTarget, BlockerDamageSpec, CombatCreature, CombatDamageError, CombatDamageStrikePhase,
    CombatJuiceRequest, CombatKeywordFlags, CombatMotionMode, CombatUxController, CombatUxError,
    DefenderState, FinisherTier, JUICE_BPS_FULL, Keyword, MAX_CAMERA_SHAKE_BPS,
    MAX_HIT_STOP_FRAMES_REDUCED_MOTION, MAX_HIT_STOP_FRAMES_STANDARD, MAX_ORDERED_BLOCKERS,
    MAX_SLASH_SAMPLES, MAX_THUNDER_DISTANCE_M, MIN_AUDIO_DUCK_FLOOR_BPS,
    REDUCED_MOTION_MAX_FLASH_BPS, REDUCED_MOTION_MIN_COOLDOWN_MS, SPEED_OF_SOUND_M_PER_S,
    STANDARD_MIN_COOLDOWN_MS, SlashStyle, assign_combat_damage_ordered, build_blocker_slash_curve,
    build_combat_juice_plan, build_commander_lightning_cue, build_intaglio_finisher_cue,
    compute_hit_stop_schedule, hit_stop_frame_cap, sample_ducking_gain_bps,
    sample_shake_envelope_bps, showcase_combat_choreography_ux,
    showcase_combat_choreography_ux_json, strike_phase_plan_pure, thunder_delay_ms_from_distance,
    validate_manual_combat_assignment,
};
use ef_combat_choreography_ux::{IllegalBlockReason, ViewportPoint};

#[test]
fn attack_block_staging_and_illegal_declaration_guards() {
    let mut ctrl = CombatUxController::new();
    ctrl.register_defender(DefenderState::new(0, 40, ViewportPoint::new(5_000, 9_000)));
    ctrl.register_defender(DefenderState::new(1, 20, ViewportPoint::new(5_000, 1_000)));

    ctrl.register_creature(
        CombatCreature::new("atk-fly", "Sky Lancer", 0, 3, 3)
            .with_keyword(Keyword::Flying)
            .with_anchor(ViewportPoint::new(3_000, 6_500)),
    );
    ctrl.register_creature(
        CombatCreature::new("blk-ground", "Stone Guard", 1, 2, 4)
            .with_anchor(ViewportPoint::new(3_000, 3_500)),
    );
    ctrl.register_creature(
        CombatCreature::new("atk-own-blk", "Ally Scout", 0, 1, 2)
            .with_anchor(ViewportPoint::new(6_000, 6_500)),
    );

    assert!(matches!(
        ctrl.declare_attacker("missing", AttackTarget::Player { seat: 1 }),
        Err(CombatUxError::UnknownCreature(_))
    ));
    assert!(matches!(
        ctrl.declare_attacker("atk-fly", AttackTarget::Player { seat: 0 }),
        Err(CombatUxError::CannotAttackSelf { seat: 0, .. })
    ));
    assert!(matches!(
        ctrl.declare_attacker("atk-fly", AttackTarget::Player { seat: 9 }),
        Err(CombatUxError::UnknownDefender(9))
    ));

    ctrl.declare_attacker("atk-fly", AttackTarget::Player { seat: 1 })
        .expect("legal attack declaration must succeed");
    assert_eq!(ctrl.attackers().len(), 1);

    assert!(matches!(
        ctrl.declare_blocker("atk-own-blk", "atk-fly"),
        Err(CombatUxError::InvalidBlockerDeclaration { .. })
    ));
    assert!(matches!(
        ctrl.declare_blocker("blk-ground", "atk-own-blk"),
        Err(CombatUxError::NotAnAttacker(_))
    ));

    ctrl.declare_blocker("blk-ground", "atk-fly")
        .expect("structural declaration stores blocker so predictor flags Flying violation");
    let pred = ctrl.predict_combat_outcomes();
    assert!(!pred.illegal_assignments.is_empty());
    assert!(
        pred.illegal_assignments
            .iter()
            .any(|r| r.reason == IllegalBlockReason::AttackerFlyingUnblockable)
    );

    ctrl.remove_attacker("atk-fly")
        .expect("removing attacker succeeds");
    assert!(ctrl.attackers().is_empty());
    assert!(ctrl.blockers().is_empty());
}

#[test]
fn kinetic_juice_hit_stop_reduced_motion_and_thunder_sync_bounds() {
    assert_eq!(
        hit_stop_frame_cap(CombatMotionMode::Standard),
        MAX_HIT_STOP_FRAMES_STANDARD
    );
    assert_eq!(
        hit_stop_frame_cap(CombatMotionMode::ReducedMotion),
        MAX_HIT_STOP_FRAMES_REDUCED_MOTION
    );

    let all_kw_flags = CombatKeywordFlags {
        bits: CombatKeywordFlags::DOUBLE_STRIKE
            | CombatKeywordFlags::DEATHTOUCH
            | CombatKeywordFlags::TRAMPLE
            | CombatKeywordFlags::LIFELINK,
    };
    let std_sched = compute_hit_stop_schedule(all_kw_flags, true, 12, CombatMotionMode::Standard);
    let red_sched =
        compute_hit_stop_schedule(all_kw_flags, true, 12, CombatMotionMode::ReducedMotion);
    assert!(std_sched.total_frames_60hz <= MAX_HIT_STOP_FRAMES_STANDARD);
    assert!(red_sched.total_frames_60hz <= MAX_HIT_STOP_FRAMES_REDUCED_MOTION);
    assert!(red_sched.capped);
    assert!(
        red_sched
            .phases
            .iter()
            .all(|phase| phase.time_scale_bps >= 2_500)
    );

    let curve = build_blocker_slash_curve(
        ViewportPoint::new(1_000, 8_000),
        ViewportPoint::new(9_000, 2_000),
        SlashStyle::DoubleStrikeTwin,
        999,
        CombatMotionMode::ReducedMotion,
    );
    assert_eq!(curve.samples.len(), MAX_SLASH_SAMPLES);
    assert!(curve.twin_trail);
    for s in &curve.samples {
        assert!(s.point.x_bps <= JUICE_BPS_FULL);
        assert!(s.point.y_bps <= JUICE_BPS_FULL);
        assert!(s.progress_bps <= JUICE_BPS_FULL);
        assert!(s.width_scale_bps <= JUICE_BPS_FULL);
    }

    assert_eq!(
        thunder_delay_ms_from_distance(SPEED_OF_SOUND_M_PER_S),
        1_000
    );
    assert_eq!(
        thunder_delay_ms_from_distance(MAX_THUNDER_DISTANCE_M.saturating_add(5_000)),
        thunder_delay_ms_from_distance(MAX_THUNDER_DISTANCE_M)
    );

    let std_bolt = build_commander_lightning_cue(true, 343, 8_000, CombatMotionMode::Standard);
    let red_bolt =
        build_commander_lightning_cue(true, 343, u16::MAX, CombatMotionMode::ReducedMotion);
    assert!(std_bolt.triggered && red_bolt.triggered);
    assert!(std_bolt.min_cooldown_ms >= STANDARD_MIN_COOLDOWN_MS);
    assert!(red_bolt.min_cooldown_ms >= REDUCED_MOTION_MIN_COOLDOWN_MS);
    assert!(red_bolt.flash_intensity_bps <= REDUCED_MOTION_MAX_FLASH_BPS);
    assert_eq!(red_bolt.rain_muffle_bps, JUICE_BPS_FULL / 2);

    let std_fin = build_intaglio_finisher_cue(
        FinisherTier::EssexCrystalMasterwork,
        CombatMotionMode::Standard,
    );
    let red_fin = build_intaglio_finisher_cue(
        FinisherTier::EssexCrystalMasterwork,
        CombatMotionMode::ReducedMotion,
    );
    assert!(std_fin.camera_shake.peak_amplitude_bps <= MAX_CAMERA_SHAKE_BPS);
    assert_eq!(red_fin.camera_shake.peak_amplitude_bps, 0);
    assert_eq!(red_fin.camera_shake.duration_ms, 0);
    assert!(red_fin.camera_shake.disabled_by_motion_mode);
    assert_eq!(sample_shake_envelope_bps(&red_fin.camera_shake, 0), 0);
    assert_eq!(
        sample_shake_envelope_bps(&std_fin.camera_shake, u32::MAX),
        0
    );

    for t in [0, 15, 30, 100, 400, 600, 10_000] {
        let gain = sample_ducking_gain_bps(&std_fin.audio_ducking, t);
        assert!((MIN_AUDIO_DUCK_FLOOR_BPS..=JUICE_BPS_FULL).contains(&gain));
    }

    let req = CombatJuiceRequest {
        attacker_pos: ViewportPoint::new(3_000, 7_000),
        target_positions: vec![ViewportPoint::new(5_000, 3_000)],
        keywords: vec![Keyword::Trample, Keyword::Deathtouch],
        impact_damage: 8,
        is_commander_lethal: true,
        rain_intensity_bps: 6_000,
        thunder_distance_m: 686,
        finisher_tier: FinisherTier::ReversePavilion,
        motion_mode: CombatMotionMode::ReducedMotion,
    };
    let plan_a = build_combat_juice_plan(&req);
    let plan_b = build_combat_juice_plan(&req);
    assert_eq!(plan_a, plan_b);
    assert_eq!(plan_a.lightning_cue.thunder_delay_ms, 2_000);
}

#[test]
fn cr510_damage_conservation_and_showcase_determinism() {
    let dt_trample_lifelink = CombatKeywordFlags {
        bits: CombatKeywordFlags::DEATHTOUCH
            | CombatKeywordFlags::TRAMPLE
            | CombatKeywordFlags::LIFELINK,
    };
    let blockers = [
        BlockerDamageSpec {
            blocker_id: 10,
            toughness: 6,
            already_marked_damage: 0,
            indestructible: true,
        },
        BlockerDamageSpec {
            blocker_id: 11,
            toughness: 4,
            already_marked_damage: 0,
            indestructible: false,
        },
    ];
    let plan = assign_combat_damage_ordered(
        7,
        &blockers,
        dt_trample_lifelink,
        CombatDamageStrikePhase::Regular,
    )
    .expect("valid ordered assignment must succeed");
    assert_eq!(plan.total_assigned, 7);
    assert_eq!(plan.lifelink_gain, 7);
    assert_eq!(plan.blocker_results[0].assigned_damage, 1);
    assert!(!plan.blocker_results[0].is_destroyed);
    assert_eq!(plan.blocker_results[1].assigned_damage, 1);
    assert!(plan.blocker_results[1].is_destroyed);
    assert_eq!(plan.damage_to_defending_player, 5);

    assert!(
        validate_manual_combat_assignment(7, &blockers, &[1, 1], 5, dt_trample_lifelink).is_ok()
    );
    assert!(matches!(
        validate_manual_combat_assignment(7, &blockers, &[1, 1], 4, dt_trample_lifelink),
        Err(CombatDamageError::TotalMismatch {
            assigned_sum: 6,
            attacker_power: 7
        })
    ));
    assert!(matches!(
        validate_manual_combat_assignment(7, &blockers, &[0, 2], 5, dt_trample_lifelink),
        Err(CombatDamageError::NonLethalBeforeNextBlocker {
            blocker_index: 0,
            ..
        })
    ));
    assert!(matches!(
        validate_manual_combat_assignment(7, &blockers, &[1, 0], 6, dt_trample_lifelink),
        Err(CombatDamageError::TrampleWithoutLethalBlockers {
            blocker_index: 1,
            ..
        })
    ));
    assert!(matches!(
        validate_manual_combat_assignment(7, &blockers, &[1, 1], 5, CombatKeywordFlags::default()),
        Err(CombatDamageError::ExcessToPlayerWithoutTrample { excess: 5 })
    ));

    let too_many = vec![blockers[0]; MAX_ORDERED_BLOCKERS + 1];
    assert!(matches!(
        assign_combat_damage_ordered(
            5,
            &too_many,
            CombatKeywordFlags::default(),
            CombatDamageStrikePhase::Regular,
        ),
        Err(CombatDamageError::BlockerCountExceedsCap { .. })
    ));

    let ds_plan = strike_phase_plan_pure(
        11,
        CombatKeywordFlags {
            bits: CombatKeywordFlags::DOUBLE_STRIKE,
        },
    );
    assert!(ds_plan.first_strike_active && ds_plan.regular_strike_active);
    assert_eq!(ds_plan.total_combat_damage, 22);
    assert!(ds_plan.lethal_commander_hit);

    let show_a = showcase_combat_choreography_ux();
    let show_b = showcase_combat_choreography_ux();
    assert_eq!(show_a, show_b);
    assert!(show_a.lethal_commander_warning_present);
    assert!(show_a.trample_arrow_present);
    assert_eq!(
        showcase_combat_choreography_ux_json(),
        showcase_combat_choreography_ux_json()
    );
}
