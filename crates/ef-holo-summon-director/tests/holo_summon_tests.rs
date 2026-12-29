//! Integration tests covering summon tiers, Catmull-Rom camera rails, safe-zone clipping
//! rejection, Boss Phase 2 transformations, hitstop/particle budgets, FNV-1a replay digests,
//! and guaranteed `0 ms` instant tactical skip parity.

#![forbid(unsafe_code)]

use ef_holo_summon_director::{
    AEON_EPIPHANY_STINGER_ID, AnimClipHook, BOSS_PHASE_TWO_STINGER_ID, BoardSnapshot,
    BossPhase2Transition, CameraKeyframe, CameraRailSpline, CameraSafeZone, CompiledHoloSummon,
    CueKeyframe, CueTrack, ExclusionVolume, HoloSummonError, HoloSummonPlayer, MusicStateHook,
    PaceMode, SHADER_AEON_EPIPHANY_VEIL, SHADER_WEAKNESS_BREAK_FLASH, SfxCueHook, StageSlotHook,
    SummonPhase, SummonRequest, SummonTier, TierBudgetSpec, audit_budgets, compile_holo_summon,
    run_holo_summon_director_showcase, run_holo_summon_director_showcase_json,
    validate_holo_summon,
};

fn default_zone() -> CameraSafeZone {
    CameraSafeZone::tabletop_default()
}

fn make_kf(time_norm: f32, pos: [f32; 3], fov: f32, label: &str) -> CameraKeyframe {
    CameraKeyframe {
        time_norm,
        position: pos,
        look_at: [0.0, 1.0, 0.0],
        fov_deg: fov,
        shake_intensity: 0.0,
        phase: SummonPhase::HologramRise,
        hologram_progress: time_norm,
        label: label.to_owned(),
    }
}

#[test]
fn all_five_tiers_compile_and_validate_across_all_slots() {
    let zone = default_zone();
    for (idx, &tier) in SummonTier::ALL.iter().enumerate() {
        let slot = StageSlotHook::ALL[idx % StageSlotHook::ALL.len()];
        let req = SummonRequest::canonical(
            format!("summon_{}", tier.label()),
            format!("actor_{idx}"),
            100 + idx as u64,
            tier,
            PaceMode::Cinematic,
            slot,
        );
        let compiled = compile_holo_summon(&req, &zone).expect("tier must compile");
        validate_holo_summon(&compiled).expect("compiled tier must validate");
        assert!(compiled.clearance_audit.all_clear);
        assert!(compiled.budget_audit.all_within_budget);
    }
}

#[test]
fn tier_durations_and_budgets_escalate_monotonically() {
    for pair in SummonTier::ALL.windows(2) {
        let lo = pair[0];
        let hi = pair[1];
        assert!(lo.cinematic_duration_ms() < hi.cinematic_duration_ms());
        assert!(lo.total_hitstop_budget_ms() < hi.total_hitstop_budget_ms());
        assert!(lo.peak_particle_budget() < hi.peak_particle_budget());
    }
}

#[test]
fn fast_turbo_scales_duration_and_preserves_keyframe_count() {
    let zone = default_zone();
    for &tier in &SummonTier::ALL {
        let cin_req = SummonRequest::canonical(
            "cmp",
            "hero",
            701,
            tier,
            PaceMode::Cinematic,
            StageSlotHook::Center,
        );
        let turbo_req = SummonRequest::canonical(
            "cmp",
            "hero",
            701,
            tier,
            PaceMode::FastTurbo,
            StageSlotHook::Center,
        );
        let cin = compile_holo_summon(&cin_req, &zone).expect("cinematic");
        let turbo = compile_holo_summon(&turbo_req, &zone).expect("turbo");
        assert_eq!(
            turbo.total_duration_ms,
            PaceMode::FastTurbo.scale_duration_ms(cin.total_duration_ms)
        );
        assert_eq!(turbo.keyframes.len(), cin.keyframes.len());
        assert_eq!(turbo.final_board_digest, cin.final_board_digest);
        assert!(turbo.total_duration_ms < cin.total_duration_ms);
    }
}

#[test]
fn camera_rail_hits_endpoints_and_stays_smooth_and_finite() {
    let zone = default_zone();
    let rail = CameraRailSpline::for_tier(
        SummonTier::AeonEpiphany,
        StageSlotHook::Center.anchor_position(),
    );
    let audit = rail
        .validate(&zone)
        .expect("aeon rail must clear safe zone");
    assert!(audit.all_clear);
    assert!(audit.min_card_clearance_margin >= 0.0);

    let start = rail.sample(0.0);
    let end = rail.sample(1.0);
    assert_eq!(
        start.position,
        rail.keyframes.first().expect("first").position
    );
    assert_eq!(end.position, rail.keyframes.last().expect("last").position);
    assert_eq!(end.phase, SummonPhase::Completed);

    let mut prev = start.position;
    for i in 1..=100 {
        let u = i as f32 / 100.0;
        let pose = rail.sample(u);
        assert!(pose.position.iter().all(|v| v.is_finite()));
        assert!(pose.look_at.iter().all(|v| v.is_finite()));
        assert!(pose.fov_deg.is_finite());
        let step_dist = ((pose.position[0] - prev[0]).powi(2)
            + (pose.position[1] - prev[1]).powi(2)
            + (pose.position[2] - prev[2]).powi(2))
        .sqrt();
        assert!(
            step_dist < 1.2,
            "camera jump too large at u={u}: {step_dist}"
        );
        prev = pose.position;
    }
}

#[test]
fn safe_zone_rejects_low_card_clearance_clip() {
    let zone = default_zone();
    let rail = CameraRailSpline {
        keyframes: vec![
            make_kf(0.0, [0.0, 9.0, 11.0], 50.0, "start"),
            make_kf(1.0, [0.0, 0.8, 4.0], 50.0, "too_low"),
        ],
    };
    let err = rail.validate(&zone).expect_err("must reject low camera");
    assert!(matches!(err, HoloSummonError::SafeZoneClipping { .. }));
}

#[test]
fn safe_zone_rejects_outer_xz_and_fov_violations() {
    let zone = default_zone();
    let bad_x = CameraRailSpline {
        keyframes: vec![
            make_kf(0.0, [0.0, 6.0, 8.0], 50.0, "ok"),
            make_kf(1.0, [11.0, 6.0, 8.0], 50.0, "out_x"),
        ],
    };
    assert!(matches!(
        bad_x.validate(&zone),
        Err(HoloSummonError::SafeZoneClipping { .. })
    ));

    let bad_fov = CameraRailSpline {
        keyframes: vec![
            make_kf(0.0, [0.0, 6.0, 8.0], 50.0, "ok"),
            make_kf(1.0, [0.0, 6.0, 8.0], 85.0, "wide_fov"),
        ],
    };
    assert!(matches!(
        bad_fov.validate(&zone),
        Err(HoloSummonError::SafeZoneClipping { .. })
    ));
}

#[test]
fn safe_zone_rejects_mid_spline_hud_exclusion_volume_clip() {
    let mut zone = default_zone();
    zone.exclusion_volumes.push(ExclusionVolume {
        label: "floating_hud_banner".to_owned(),
        min: [-1.0, 4.0, 5.0],
        max: [1.0, 6.0, 7.0],
    });
    // Both endpoints are safely outside the box, but the midpoint passes right through it.
    let rail = CameraRailSpline {
        keyframes: vec![
            make_kf(0.0, [-3.5, 5.0, 6.0], 48.0, "left"),
            make_kf(1.0, [3.5, 5.0, 6.0], 48.0, "right"),
        ],
    };
    let err = rail
        .validate(&zone)
        .expect_err("mid-spline must clip HUD box");
    assert!(
        matches!(err, HoloSummonError::SafeZoneClipping { ref reason, .. } if reason.contains("floating_hud_banner"))
    );
}

#[test]
fn safe_zone_rejects_inverted_bounds_and_insufficient_keyframes() {
    let mut bad_zone = default_zone();
    bad_zone.x_bounds = [5.0, -5.0];
    assert!(matches!(
        bad_zone.validate(),
        Err(HoloSummonError::InvalidSafeZone(_))
    ));

    let single = CameraRailSpline {
        keyframes: vec![make_kf(0.0, [0.0, 5.0, 8.0], 50.0, "only_one")],
    };
    assert!(matches!(
        single.validate(&default_zone()),
        Err(HoloSummonError::InsufficientRailKeyframes { count: 1 })
    ));
}

#[test]
fn boss_phase_2_transforms_form_and_emits_mandatory_stinger() {
    let zone = default_zone();
    let req = SummonRequest::canonical(
        "boss_transform",
        "aeon_boss",
        9001,
        SummonTier::BossPhase2,
        PaceMode::Cinematic,
        StageSlotHook::Upstage,
    );
    let compiled = compile_holo_summon(&req, &zone).expect("boss p2 compiles");
    validate_holo_summon(&compiled).expect("boss p2 validates");

    assert_eq!(
        compiled.final_board.active_form_id,
        "boss_form_phase2_awakened"
    );
    assert_eq!(
        compiled.final_board.music_state,
        MusicStateHook::BossPhaseTwoTransition
    );
    assert_eq!(compiled.final_board.rig_clip, AnimClipHook::CastChannel);
    assert_eq!(compiled.final_board.counters, 1);
    assert_eq!(
        compiled.final_board.card_positions[0].form_id,
        "boss_form_phase2_awakened"
    );

    let has_music_stinger = compiled.keyframes.iter().any(|kf| {
        matches!(
            &kf.track,
            CueTrack::MusicTransition {
                target_state: MusicStateHook::BossPhaseTwoTransition,
                stinger_id: Some(id),
                ..
            } if id == BOSS_PHASE_TWO_STINGER_ID
        )
    });
    let has_shatter_flash = compiled.keyframes.iter().any(|kf| {
        matches!(
            &kf.track,
            CueTrack::VfxShader { shader_id, .. } if shader_id == SHADER_WEAKNESS_BREAK_FLASH
        )
    });
    assert!(has_music_stinger);
    assert!(has_shatter_flash);
}

#[test]
fn boss_phase_2_rejects_missing_payload_and_invalid_transitions() {
    let zone = default_zone();
    let mut missing = SummonRequest::canonical(
        "boss_missing",
        "boss",
        10,
        SummonTier::BossPhase2,
        PaceMode::Cinematic,
        StageSlotHook::Upstage,
    );
    missing.boss_phase2 = None;
    assert!(matches!(
        compile_holo_summon(&missing, &zone),
        Err(HoloSummonError::InvalidBossPhase2(_))
    ));

    let mut same_form = missing.clone();
    same_form.boss_phase2 = Some(BossPhase2Transition::canonical("same", "same"));
    assert!(matches!(
        compile_holo_summon(&same_form, &zone),
        Err(HoloSummonError::InvalidBossPhase2(_))
    ));

    let mut empty_stinger = missing.clone();
    let mut p2 = BossPhase2Transition::canonical("f1", "f2");
    p2.stinger_id = "   ".to_owned();
    empty_stinger.boss_phase2 = Some(p2);
    assert!(matches!(
        compile_holo_summon(&empty_stinger, &zone),
        Err(HoloSummonError::InvalidBossPhase2(_))
    ));

    let mut huge_hitstop = missing;
    let mut p2_hs = BossPhase2Transition::canonical("f1", "f2");
    p2_hs.shatter_hitstop_ms = 999;
    huge_hitstop.boss_phase2 = Some(p2_hs);
    assert!(matches!(
        compile_holo_summon(&huge_hitstop, &zone),
        Err(HoloSummonError::HitstopBudgetExceeded { .. })
    ));
}

#[test]
fn aeon_epiphany_uses_zenith_veil_and_stinger_within_budget() {
    let zone = default_zone();
    let req = SummonRequest::canonical(
        "aeon_zenith",
        "aeon_avatar",
        9999,
        SummonTier::AeonEpiphany,
        PaceMode::Cinematic,
        StageSlotHook::Center,
    );
    let compiled = compile_holo_summon(&req, &zone).expect("aeon compiles");
    validate_holo_summon(&compiled).expect("aeon validates");
    assert!(compiled.keyframes.iter().any(|kf| {
        matches!(
            &kf.track,
            CueTrack::VfxShader { shader_id, .. } if shader_id == SHADER_AEON_EPIPHANY_VEIL
        )
    }));
    assert!(compiled.keyframes.iter().any(|kf| {
        matches!(
            &kf.track,
            CueTrack::AudioSfx { stinger_id: Some(id), .. } if id == AEON_EPIPHANY_STINGER_ID
        )
    }));
}

#[test]
fn budget_auditor_rejects_particle_and_hitstop_overruns() {
    let spec = TierBudgetSpec::for_tier(SummonTier::Standard);
    let over_particles = vec![CueKeyframe {
        time_ms: 100,
        track: CueTrack::ParticleBurst {
            phase: SummonPhase::CardZoom,
            count: spec.peak_particle_budget,
            emitter_id: "too_many".to_owned(),
        },
        label: "overflow".to_owned(),
    }];
    assert!(matches!(
        audit_budgets(&over_particles, &spec),
        Err(HoloSummonError::ParticleBudgetExceeded { .. })
    ));

    let over_hitstop = vec![CueKeyframe {
        time_ms: 200,
        track: CueTrack::HitstopPulse {
            phase: SummonPhase::BossRoar,
            duration_ms: spec.total_hitstop_budget_ms + 25,
            intensity: 1.0,
        },
        label: "freeze_too_long".to_owned(),
    }];
    assert!(matches!(
        audit_budgets(&over_hitstop, &spec),
        Err(HoloSummonError::HitstopBudgetExceeded { .. })
    ));
}

#[test]
fn instant_tactical_skip_mode_has_zero_ms_and_exact_board_parity_all_tiers() {
    let zone = default_zone();
    for &tier in &SummonTier::ALL {
        let cin = compile_holo_summon(
            &SummonRequest::canonical(
                "parity",
                "actor",
                303,
                tier,
                PaceMode::Cinematic,
                StageSlotHook::Center,
            ),
            &zone,
        )
        .expect("cinematic");
        let skip = compile_holo_summon(
            &SummonRequest::canonical(
                "parity",
                "actor",
                303,
                tier,
                PaceMode::InstantTacticalSkip,
                StageSlotHook::Center,
            ),
            &zone,
        )
        .expect("skip");

        assert_eq!(skip.total_duration_ms, 0);
        assert_eq!(skip.blocking_duration_ms, 0);
        assert!(skip.skip_instant);
        assert!(!skip.pace_mode.is_blocking());
        assert_eq!(skip.final_board, cin.final_board);
        assert_eq!(skip.final_board_digest, cin.final_board_digest);
        assert!(skip.keyframes.iter().all(|kf| kf.time_ms == 0));

        let mut player = HoloSummonPlayer::new(skip);
        let emitted = player.step_ms(0);
        assert!(!emitted.is_empty());
        assert!(player.is_finished());
        assert_eq!(player.settled_board(), Some(&cin.final_board));
    }
}

#[test]
fn mid_playback_instant_skip_settles_bit_exact_final_board() {
    let zone = default_zone();
    let compiled = compile_holo_summon(
        &SummonRequest::canonical(
            "mid_skip",
            "boss",
            8080,
            SummonTier::BossPhase2,
            PaceMode::Cinematic,
            StageSlotHook::Upstage,
        ),
        &zone,
    )
    .expect("compile");
    let expected_board = compiled.final_board.clone();
    let expected_digest = compiled.final_board_digest;

    let mut player = HoloSummonPlayer::new(compiled);
    let _ = player.step_ms(1_800);
    assert!(!player.is_finished());
    assert!(player.settled_board().is_none());

    let settlement = player.trigger_instant_skip();
    assert_eq!(settlement.elapsed_before_skip_ms, 1_800);
    assert_eq!(settlement.blocking_after_skip_ms, 0);
    assert_eq!(settlement.compact_sfx, SfxCueHook::PhaseShift);
    assert_eq!(settlement.final_board, expected_board);
    assert_eq!(settlement.final_board_digest, expected_digest);
    assert!(player.is_finished());
    assert!(player.was_skipped_instantly());
    assert_eq!(player.hitstop_remaining_ms(), 0);
    assert!((player.progress() - 1.0).abs() < f32::EPSILON);
    assert!(player.step_ms(500).is_empty());
}

#[test]
fn player_emits_every_keyframe_exactly_once_and_tracks_hitstop() {
    let zone = default_zone();
    let compiled = compile_holo_summon(
        &SummonRequest::canonical(
            "playback",
            "ult_hero",
            555,
            SummonTier::Ultimate,
            PaceMode::Cinematic,
            StageSlotHook::StageLeft,
        ),
        &zone,
    )
    .expect("compile");
    let expected = compiled.keyframes.clone();
    let expected_digest = compiled.final_board_digest;
    let mut player = HoloSummonPlayer::new(compiled);
    let mut emitted = player.step_ms(0);
    let mut saw_hitstop = false;
    for _ in 0..500 {
        if player.is_finished() {
            break;
        }
        emitted.extend(player.step_ms(16));
        if player.hitstop_remaining_ms() > 0 {
            saw_hitstop = true;
        }
    }
    assert!(player.is_finished());
    assert!(saw_hitstop);
    assert_eq!(emitted, expected);
    assert_eq!(
        player.settled_board().expect("settled").digest(),
        expected_digest
    );
}

#[test]
fn fnv1a_digests_are_deterministic_sensitive_and_normalize_negative_zero() {
    let zone = default_zone();
    let a = compile_holo_summon(
        &SummonRequest::canonical(
            "replay",
            "hero",
            42,
            SummonTier::Signature,
            PaceMode::Cinematic,
            StageSlotHook::Center,
        ),
        &zone,
    )
    .expect("a");
    let b = compile_holo_summon(
        &SummonRequest::canonical(
            "replay",
            "hero",
            42,
            SummonTier::Signature,
            PaceMode::Cinematic,
            StageSlotHook::Center,
        ),
        &zone,
    )
    .expect("b");
    let diff_slot = compile_holo_summon(
        &SummonRequest::canonical(
            "replay",
            "hero",
            42,
            SummonTier::Signature,
            PaceMode::Cinematic,
            StageSlotHook::StageRight,
        ),
        &zone,
    )
    .expect("diff_slot");
    let diff_tier = compile_holo_summon(
        &SummonRequest::canonical(
            "replay",
            "hero",
            42,
            SummonTier::Ultimate,
            PaceMode::Cinematic,
            StageSlotHook::Center,
        ),
        &zone,
    )
    .expect("diff_tier");

    assert_eq!(a.digest, b.digest);
    assert_eq!(a.final_board_digest, b.final_board_digest);
    assert_ne!(a.digest, diff_slot.digest);
    assert_ne!(a.digest, diff_tier.digest);

    let mut pos_zero = BoardSnapshot::baseline(1, StageSlotHook::Center, "f");
    pos_zero.card_positions[0].position = [0.0, 0.0, 0.0];
    let mut neg_zero = BoardSnapshot::baseline(1, StageSlotHook::Center, "f");
    neg_zero.card_positions[0].position = [-0.0, -0.0, -0.0];
    assert_eq!(pos_zero.digest(), neg_zero.digest());
}

#[test]
fn validation_rejects_tampered_digest_blocking_skip_out_of_order_and_nan() {
    let zone = default_zone();
    let mut tampered = compile_holo_summon(
        &SummonRequest::canonical(
            "v",
            "a",
            1,
            SummonTier::Standard,
            PaceMode::Cinematic,
            StageSlotHook::Center,
        ),
        &zone,
    )
    .expect("compile");
    tampered.digest ^= 0x1;
    assert!(matches!(
        validate_holo_summon(&tampered),
        Err(HoloSummonError::DigestMismatch {
            scope: "compiled_holo_summon",
            ..
        })
    ));

    let mut tampered_board = compile_holo_summon(
        &SummonRequest::canonical(
            "v",
            "a",
            1,
            SummonTier::Standard,
            PaceMode::Cinematic,
            StageSlotHook::Center,
        ),
        &zone,
    )
    .expect("compile");
    tampered_board.final_board.life_totals[0] = 1;
    assert!(matches!(
        validate_holo_summon(&tampered_board),
        Err(HoloSummonError::DigestMismatch {
            scope: "final_board",
            ..
        })
    ));

    let mut blocking_skip = compile_holo_summon(
        &SummonRequest::canonical(
            "v",
            "a",
            1,
            SummonTier::Standard,
            PaceMode::InstantTacticalSkip,
            StageSlotHook::Center,
        ),
        &zone,
    )
    .expect("compile");
    blocking_skip.blocking_duration_ms = 12;
    assert!(matches!(
        validate_holo_summon(&blocking_skip),
        Err(HoloSummonError::SkipModeBlocks { actual_ms: 12 })
    ));

    let mut ooo = compile_holo_summon(
        &SummonRequest::canonical(
            "v",
            "a",
            1,
            SummonTier::Standard,
            PaceMode::Cinematic,
            StageSlotHook::Center,
        ),
        &zone,
    )
    .expect("compile");
    let last = ooo.keyframes.len() - 1;
    ooo.keyframes.swap(0, last);
    assert!(matches!(
        validate_holo_summon(&ooo),
        Err(HoloSummonError::OutOfOrder { .. })
    ));

    let mut nan_track = compile_holo_summon(
        &SummonRequest::canonical(
            "v",
            "a",
            1,
            SummonTier::Standard,
            PaceMode::Cinematic,
            StageSlotHook::Center,
        ),
        &zone,
    )
    .expect("compile");
    nan_track.keyframes[0].track = CueTrack::CameraBeat {
        focus: ef_holo_summon_director::CameraFocusHook::Overview,
        shake_intensity: f32::NAN,
    };
    assert!(matches!(
        validate_holo_summon(&nan_track),
        Err(HoloSummonError::NonFiniteParameter {
            field: "shake_intensity",
            ..
        })
    ));
}

#[test]
fn serde_json_round_trip_and_workspace_cue_compatibility() {
    let zone = default_zone();
    let compiled = compile_holo_summon(
        &SummonRequest::canonical(
            "serde_check",
            "commander",
            777,
            SummonTier::BossPhase2,
            PaceMode::FastTurbo,
            StageSlotHook::Upstage,
        ),
        &zone,
    )
    .expect("compile");
    let json = serde_json::to_string(&compiled).expect("serialize");
    assert!(json.contains("\"track_type\":\"music_transition\""));
    assert!(json.contains("\"track_type\":\"audio_sfx\""));
    assert!(json.contains("\"boss_phase_two_transition\""));
    let restored: CompiledHoloSummon = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(restored, compiled);
    validate_holo_summon(&restored).expect("restored must validate");
}

#[test]
fn showcase_api_and_json_report_pass_all_invariants_deterministically() {
    let r1 = run_holo_summon_director_showcase();
    let r2 = run_holo_summon_director_showcase();
    assert_eq!(r1, r2);
    assert_eq!(r1.total_entries, 15);
    assert_eq!(r1.tier_count, 5);
    assert_eq!(r1.pace_mode_count, 3);
    assert!(r1.all_sorted_chronologically);
    assert!(r1.all_skip_modes_zero_ms);
    assert!(r1.all_safe_zones_clear);
    assert!(r1.all_budgets_within_cap);
    assert!(r1.all_final_board_digests_match);
    assert!(r1.boss_phase2_verified);
    assert!(r1.aeon_epiphany_verified);
    assert!(r1.rejected_clipping_verified);
    assert!(r1.all_invariants_passed);

    let json = run_holo_summon_director_showcase_json();
    let parsed: ef_holo_summon_director::HoloSummonDirectorReport =
        serde_json::from_str(&json).expect("valid showcase json");
    assert_eq!(parsed, r1);
}

#[test]
fn empty_identifiers_and_timestamp_past_end_are_rejected() {
    let zone = default_zone();
    let empty_id = SummonRequest::canonical(
        "  ",
        "actor",
        1,
        SummonTier::Standard,
        PaceMode::Cinematic,
        StageSlotHook::Center,
    );
    assert!(matches!(
        compile_holo_summon(&empty_id, &zone),
        Err(HoloSummonError::EmptyIdentifier { field: "summon_id" })
    ));

    let mut past_end = compile_holo_summon(
        &SummonRequest::canonical(
            "ok",
            "actor",
            1,
            SummonTier::Standard,
            PaceMode::Cinematic,
            StageSlotHook::Center,
        ),
        &zone,
    )
    .expect("compile");
    let last_idx = past_end.keyframes.len() - 1;
    past_end.keyframes[last_idx].time_ms = past_end.total_duration_ms + 50;
    assert!(matches!(
        validate_holo_summon(&past_end),
        Err(HoloSummonError::TimestampPastEnd { .. })
    ));
}

#[test]
fn deterministic_snapshot_and_ascii_safe_labels_and_errors() {
    let json1 = run_holo_summon_director_showcase_json();
    let json2 = run_holo_summon_director_showcase_json();
    assert_eq!(json1, json2);
    assert!(json1.is_ascii(), "showcase JSON must be strictly ASCII");

    let report: ef_holo_summon_director::HoloSummonDirectorReport =
        serde_json::from_str(&json1).expect("parse showcase report");
    assert_eq!(report.total_entries, 15);
    assert_eq!(report.tier_count, 5);
    assert_eq!(report.pace_mode_count, 3);
    assert!(report.all_invariants_passed);
    assert_eq!(
        report.suite_digest,
        run_holo_summon_director_showcase().suite_digest
    );

    for tier in SummonTier::ALL {
        assert!(tier.label().is_ascii());
    }
    for pace in PaceMode::ALL {
        assert!(pace.label().is_ascii());
    }
    for slot in StageSlotHook::ALL {
        assert!(slot.label().is_ascii());
    }

    let zone = default_zone();
    let compiled = compile_holo_summon(
        &SummonRequest::canonical(
            "ascii_check",
            "cocolia",
            777,
            SummonTier::BossPhase2,
            PaceMode::Cinematic,
            StageSlotHook::Upstage,
        ),
        &zone,
    )
    .expect("compile boss phase 2");
    for kf in &compiled.keyframes {
        assert!(
            kf.label.is_ascii(),
            "keyframe label not ASCII: {}",
            kf.label
        );
    }
    let compiled_json = serde_json::to_string(&compiled).expect("serialize compiled summon");
    assert!(
        compiled_json.is_ascii(),
        "compiled summon JSON must be strictly ASCII"
    );
}
