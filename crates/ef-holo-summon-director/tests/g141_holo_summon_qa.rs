//! G141 integration QA tests for `ef-holo-summon-director` covering sequence
//! bounds, Boss Phase 2 validation, non-finite transform/parameter rejection,
//! mid-playback `0 ms` instant-skip parity, and deterministic digest sealing.

#![forbid(unsafe_code)]

use ef_holo_summon_director::{
    AnimClipHook, BeatCueSpec, BoardSnapshot, BossPhase2Transition, CameraRailSpline,
    CameraSafeZone, CardTransform, ChoreographyBoundsError, CueKeyframe, CueTrack, HoloSummonError,
    HoloSummonPlayer, MAX_CUTIN_MS, PaceMode, SHADER_HOLOGRAM_AVATAR, SfxCueHook,
    SpeakingStateHook, StageSlotHook, SummonPhase, SummonRequest, SummonTier, compile_holo_summon,
    validate_beat_cue_sequence, validate_holo_summon,
};

#[test]
fn summon_sequence_bounds_and_boss_phase2_payload_fail_closed() {
    let safe_zone = CameraSafeZone::tabletop_default();

    let empty_id = SummonRequest::canonical(
        "   ",
        "actor.qa",
        10,
        SummonTier::Standard,
        PaceMode::Cinematic,
        StageSlotHook::Center,
    );
    assert!(matches!(
        compile_holo_summon(&empty_id, &safe_zone),
        Err(HoloSummonError::EmptyIdentifier { field: "summon_id" })
    ));

    let empty_actor = SummonRequest::canonical(
        "qa.empty_actor",
        "",
        10,
        SummonTier::Standard,
        PaceMode::Cinematic,
        StageSlotHook::Center,
    );
    assert!(matches!(
        compile_holo_summon(&empty_actor, &safe_zone),
        Err(HoloSummonError::EmptyIdentifier { field: "actor_id" })
    ));

    let mut missing_p2 = SummonRequest::canonical(
        "qa.missing_p2",
        "actor.boss",
        11,
        SummonTier::BossPhase2,
        PaceMode::Cinematic,
        StageSlotHook::Upstage,
    );
    missing_p2.boss_phase2 = None;
    assert!(matches!(
        compile_holo_summon(&missing_p2, &safe_zone),
        Err(HoloSummonError::InvalidBossPhase2(_))
    ));

    for bad_hp in [0_u8, 100_u8] {
        let mut p2 = BossPhase2Transition::canonical("p1", "p2");
        p2.trigger_hp_pct = bad_hp;
        assert!(matches!(
            p2.validate(SummonTier::BossPhase2),
            Err(HoloSummonError::InvalidBossPhase2(_))
        ));
    }
    let mut bad_stinger = BossPhase2Transition::canonical("p1", "p2");
    bad_stinger.stinger_id = "  ".to_owned();
    assert!(matches!(
        bad_stinger.validate(SummonTier::BossPhase2),
        Err(HoloSummonError::InvalidBossPhase2(_))
    ));
    for bad_scale in [f32::NAN, f32::INFINITY, 0.49, 2.51] {
        let mut p2 = BossPhase2Transition::canonical("p1", "p2");
        p2.rematerialize_scale = bad_scale;
        assert!(matches!(
            p2.validate(SummonTier::BossPhase2),
            Err(HoloSummonError::InvalidBossPhase2(_))
        ));
    }
    let mut over_hitstop = BossPhase2Transition::canonical("p1", "p2");
    over_hitstop.shatter_hitstop_ms = SummonTier::BossPhase2.total_hitstop_budget_ms() + 1;
    assert!(matches!(
        over_hitstop.validate(SummonTier::BossPhase2),
        Err(HoloSummonError::HitstopBudgetExceeded { .. })
    ));

    assert!(matches!(
        validate_beat_cue_sequence(&[], MAX_CUTIN_MS + 1),
        Err(ChoreographyBoundsError::CutinBudgetExceeded { .. })
    ));
    let past_budget = [BeatCueSpec {
        cue_id: 7,
        timestamp_ms: 801,
        phase: SummonPhase::HologramRise,
    }];
    assert!(matches!(
        validate_beat_cue_sequence(&past_budget, 800),
        Err(ChoreographyBoundsError::BeatCueExceedsCutinBudget { cue_id: 7, .. })
    ));

    let skip_req = SummonRequest::canonical(
        "qa.skip_tamper",
        "actor.qa",
        12,
        SummonTier::Signature,
        PaceMode::InstantTacticalSkip,
        StageSlotHook::Center,
    );
    let mut skip_plan = compile_holo_summon(&skip_req, &safe_zone).expect("compile skip");
    skip_plan.blocking_duration_ms = 5;
    assert!(matches!(
        validate_holo_summon(&skip_plan),
        Err(HoloSummonError::SkipModeBlocks { actual_ms: 5 })
    ));

    let cin_req = SummonRequest::canonical(
        "qa.order_tamper",
        "actor.qa",
        13,
        SummonTier::Standard,
        PaceMode::Cinematic,
        StageSlotHook::Center,
    );
    let mut out_of_order = compile_holo_summon(&cin_req, &safe_zone).expect("compile cinematic");
    out_of_order.keyframes.push(CueKeyframe {
        time_ms: 0,
        track: CueTrack::CameraBeat {
            focus: ef_holo_summon_director::CameraFocusHook::Overview,
            shake_intensity: 0.0,
        },
        label: "late_zero".to_owned(),
    });
    assert!(matches!(
        validate_holo_summon(&out_of_order),
        Err(HoloSummonError::OutOfOrder { .. })
    ));

    let mut past_end = compile_holo_summon(&cin_req, &safe_zone).expect("compile cinematic");
    past_end.keyframes.push(CueKeyframe {
        time_ms: past_end.total_duration_ms + 1,
        track: CueTrack::CameraBeat {
            focus: ef_holo_summon_director::CameraFocusHook::Overview,
            shake_intensity: 0.0,
        },
        label: "past_end".to_owned(),
    });
    assert!(matches!(
        validate_holo_summon(&past_end),
        Err(HoloSummonError::TimestampPastEnd { .. })
    ));
}

#[test]
fn non_finite_track_and_camera_parameters_rejected_cleanly() {
    let safe_zone = CameraSafeZone::tabletop_default();
    let rail = CameraRailSpline::for_tier(
        SummonTier::Signature,
        StageSlotHook::Center.anchor_position(),
    );
    for bad_u in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let pose = rail.sample(bad_u);
        assert!(pose.position.iter().all(|c| c.is_finite()));
        assert!(pose.look_at.iter().all(|c| c.is_finite()));
        assert!(pose.fov_deg.is_finite());
        assert!(pose.hologram_progress.is_finite());
        assert!(pose.shake_intensity.is_finite());
    }

    assert!(matches!(
        safe_zone.check_pose("nan_pos", [0.0, f32::NAN, 4.0], 50.0),
        Err(HoloSummonError::SafeZoneClipping { .. })
    ));
    assert!(matches!(
        safe_zone.check_pose("inf_fov", [0.0, 5.0, 5.0], f32::INFINITY),
        Err(HoloSummonError::SafeZoneClipping { .. })
    ));
    assert!(matches!(
        safe_zone.check_pose("center_slab", [0.0, 1.0, 0.0], 50.0),
        Err(HoloSummonError::SafeZoneClipping { .. })
    ));

    let req = SummonRequest::canonical(
        "qa.nonfinite_tracks",
        "actor.qa",
        14,
        SummonTier::Standard,
        PaceMode::Cinematic,
        StageSlotHook::Center,
    );
    let base = compile_holo_summon(&req, &safe_zone).expect("compile base");

    let bad_tracks = [
        (
            CueTrack::VfxShader {
                phase: SummonPhase::CardZoom,
                shader_id: SHADER_HOLOGRAM_AVATAR.to_owned(),
                intensity: f32::NAN,
                target_object_id: 14,
            },
            "intensity",
        ),
        (
            CueTrack::CameraBeat {
                focus: ef_holo_summon_director::CameraFocusHook::Overview,
                shake_intensity: f32::INFINITY,
            },
            "shake_intensity",
        ),
        (
            CueTrack::AudioSfx {
                cue: SfxCueHook::TriggerChime,
                duck_music_db: f32::NEG_INFINITY,
                stinger_id: None,
            },
            "duck_music_db",
        ),
        (
            CueTrack::StageRigCue {
                actor_id: "actor.qa".to_owned(),
                slot: StageSlotHook::Center,
                speaking_state: SpeakingStateHook::Idle,
                scale: f32::NAN,
            },
            "scale",
        ),
        (
            CueTrack::HitstopPulse {
                phase: SummonPhase::CardZoom,
                duration_ms: 0,
                intensity: f32::INFINITY,
            },
            "intensity",
        ),
    ];

    for (track, expected_field) in bad_tracks {
        let mut tampered = base.clone();
        tampered.keyframes.insert(
            0,
            CueKeyframe {
                time_ms: 0,
                track,
                label: "bad_track".to_owned(),
            },
        );
        assert!(matches!(
            validate_holo_summon(&tampered),
            Err(HoloSummonError::NonFiniteParameter { field, .. }) if field == expected_field
        ));
    }
}

#[test]
fn mid_playback_instant_skip_matches_full_playback_and_digests_are_deterministic() {
    let safe_zone = CameraSafeZone::tabletop_default();

    for tier in [SummonTier::BossPhase2, SummonTier::AeonEpiphany] {
        let req = SummonRequest::canonical(
            format!("qa.parity.{tier:?}"),
            "actor.parity",
            42,
            tier,
            PaceMode::Cinematic,
            StageSlotHook::Upstage,
        );
        let compiled = compile_holo_summon(&req, &safe_zone).expect("compile cinematic");
        validate_holo_summon(&compiled).expect("valid compiled plan");

        let mut full = HoloSummonPlayer::new(compiled.clone());
        let mut steps = 0_u32;
        while !full.is_finished() && steps < 1_000 {
            let _ = full.step_ms(50);
            steps += 1;
        }
        assert!(full.is_finished());
        let full_board = full.settled_board().expect("settled board").clone();

        let mut mid = HoloSummonPlayer::new(compiled.clone());
        let _ = mid.step_ms(compiled.total_duration_ms / 2);
        assert!(!mid.is_finished());
        assert!(mid.settled_board().is_none());

        let settled = mid.trigger_instant_skip();
        assert_eq!(settled.blocking_after_skip_ms, 0);
        assert_eq!(mid.hitstop_remaining_ms(), 0);
        assert!(mid.is_finished());
        assert!(mid.was_skipped_instantly());
        assert_eq!(settled.final_board, full_board);
        assert_eq!(settled.final_board_digest, full_board.digest());
        assert!(mid.step_ms(100).is_empty());

        let mut bad_digest = compiled.clone();
        bad_digest.digest ^= 1;
        assert!(matches!(
            validate_holo_summon(&bad_digest),
            Err(HoloSummonError::DigestMismatch {
                scope: "compiled_holo_summon",
                ..
            })
        ));

        let mut bad_board_digest = compiled;
        bad_board_digest.final_board_digest ^= 1;
        assert!(matches!(
            validate_holo_summon(&bad_board_digest),
            Err(HoloSummonError::DigestMismatch {
                scope: "final_board",
                ..
            })
        ));
    }

    let make_board = |pos: [f32; 3]| BoardSnapshot {
        turn_number: 3,
        phase_label: "main_1".to_owned(),
        active_card_id: 99,
        active_form_id: "base".to_owned(),
        summoned_slot: StageSlotHook::Center,
        hologram_materialized: true,
        music_state: ef_holo_summon_director::MusicStateHook::DuelCalm,
        rig_clip: AnimClipHook::Idle,
        speaking_state: SpeakingStateHook::Idle,
        camera_focus: ef_holo_summon_director::CameraFocusHook::Overview,
        life_totals: [40, 40, 40, 40],
        counters: 0,
        card_positions: vec![CardTransform {
            object_id: 99,
            owner_seat: 0,
            position: pos,
            tapped: false,
            form_id: "base".to_owned(),
        }],
    };
    assert_eq!(
        make_board([0.0, -0.0, 0.0]).digest(),
        make_board([-0.0, 0.0, -0.0]).digest()
    );
}
