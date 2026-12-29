//! Integration QA tests for `ef-holo-summon-director` covering camera pose
//! clamping, beat-cue timeline monotonicity, cut-in duration and budget caps,
//! `0 ms` instant-skip parity, and deterministic showcase digests.

#![forbid(unsafe_code)]

use ef_holo_summon_director::{
    BeatCueSpec, CameraSafeZone, ChoreographyBoundsError, HOLO_BOUNDS_KANI_HARNESS_COUNT,
    HoloSummonDirectorReport, MAX_BEAT_CUES, MAX_CAMERA_DISTANCE_MM, MAX_CAMERA_FOV_MDEG,
    MAX_CAMERA_PITCH_MDEG, MAX_CUTIN_MS, MIN_CAMERA_DISTANCE_MM, MIN_CAMERA_FOV_MDEG,
    MIN_CAMERA_PITCH_MDEG, MIN_CUTIN_MS, PaceMode, StageSlotHook, SummonPhase, SummonRequest,
    SummonTier, clamp_camera_distance_mm_pure, clamp_camera_fov_mdeg_pure,
    clamp_camera_pitch_mdeg_pure, clamp_camera_pose_int_pure, clamp_cutin_duration_ms_pure,
    compile_holo_summon, default_tier_cutin_ms, is_cutin_budget_pair_valid_pure,
    run_holo_summon_director_showcase, run_holo_summon_director_showcase_json,
    validate_beat_cue_sequence, validate_holo_summon,
};

#[test]
fn camera_clamping_idempotency_and_cutin_budget_contracts() {
    const {
        assert!(HOLO_BOUNDS_KANI_HARNESS_COUNT == 2);
        assert!(MIN_CUTIN_MS == 0);
        assert!(MAX_CUTIN_MS == 4_500);
        assert!(MAX_BEAT_CUES == 64);
    }

    for fov in [
        0u32,
        MIN_CAMERA_FOV_MDEG,
        60_000,
        MAX_CAMERA_FOV_MDEG,
        u32::MAX,
    ] {
        let c = clamp_camera_fov_mdeg_pure(fov);
        assert!((MIN_CAMERA_FOV_MDEG..=MAX_CAMERA_FOV_MDEG).contains(&c));
        assert_eq!(clamp_camera_fov_mdeg_pure(c), c);
    }
    for dist in [
        0u32,
        MIN_CAMERA_DISTANCE_MM,
        5_000,
        MAX_CAMERA_DISTANCE_MM,
        u32::MAX,
    ] {
        let c = clamp_camera_distance_mm_pure(dist);
        assert!((MIN_CAMERA_DISTANCE_MM..=MAX_CAMERA_DISTANCE_MM).contains(&c));
        assert_eq!(clamp_camera_distance_mm_pure(c), c);
    }
    for pitch in [
        i32::MIN,
        MIN_CAMERA_PITCH_MDEG,
        0,
        MAX_CAMERA_PITCH_MDEG,
        i32::MAX,
    ] {
        let c = clamp_camera_pitch_mdeg_pure(pitch);
        assert!((MIN_CAMERA_PITCH_MDEG..=MAX_CAMERA_PITCH_MDEG).contains(&c));
        assert_eq!(clamp_camera_pitch_mdeg_pure(c), c);
    }

    let extreme = clamp_camera_pose_int_pure(0, u32::MAX, i32::MIN);
    assert_eq!(extreme.fov_mdeg, MIN_CAMERA_FOV_MDEG);
    assert_eq!(extreme.distance_mm, MAX_CAMERA_DISTANCE_MM);
    assert_eq!(extreme.pitch_mdeg, MIN_CAMERA_PITCH_MDEG);

    let mut prev = 0u32;
    for tier in SummonTier::ALL {
        let ms = default_tier_cutin_ms(tier);
        assert!(ms >= prev && ms <= MAX_CUTIN_MS);
        assert_eq!(clamp_cutin_duration_ms_pure(ms), ms);
        prev = ms;
    }
    assert!(is_cutin_budget_pair_valid_pure(
        MAX_CUTIN_MS,
        MAX_CUTIN_MS,
        MAX_CUTIN_MS
    ));
    assert!(!is_cutin_budget_pair_valid_pure(0, 0, MAX_CUTIN_MS + 1));
    assert!(!is_cutin_budget_pair_valid_pure(1_000, 999, MAX_CUTIN_MS));
}

#[test]
fn beat_cue_monotonicity_and_choreography_skip_parity() {
    assert!(validate_beat_cue_sequence(&[], 0).is_ok());

    let equal_ts: Vec<BeatCueSpec> = (0..MAX_BEAT_CUES)
        .map(|i| BeatCueSpec {
            cue_id: i as u32,
            timestamp_ms: 500,
            phase: SummonPhase::CircleIgnite,
        })
        .collect();
    let d1 = validate_beat_cue_sequence(&equal_ts, 500).expect("max beat cues valid");
    let d2 = validate_beat_cue_sequence(&equal_ts, 500).expect("repeat digest");
    assert_eq!(d1, d2);

    let mut too_many = equal_ts;
    too_many.push(BeatCueSpec {
        cue_id: 999,
        timestamp_ms: 500,
        phase: SummonPhase::TabletopReturn,
    });
    assert!(matches!(
        validate_beat_cue_sequence(&too_many, MAX_CUTIN_MS),
        Err(ChoreographyBoundsError::TooManyBeatCues { .. })
    ));

    let unordered = [
        BeatCueSpec {
            cue_id: 1,
            timestamp_ms: 300,
            phase: SummonPhase::CardZoom,
        },
        BeatCueSpec {
            cue_id: 2,
            timestamp_ms: 100,
            phase: SummonPhase::CircleIgnite,
        },
    ];
    assert!(matches!(
        validate_beat_cue_sequence(&unordered, MAX_CUTIN_MS),
        Err(ChoreographyBoundsError::BeatCueOutOfOrder { .. })
    ));

    let safe_zone = CameraSafeZone::tabletop_default();
    for &tier in &SummonTier::ALL {
        let mut baseline_digest = None;
        for &pace_mode in &PaceMode::ALL {
            let req = SummonRequest::canonical(
                format!("qa.{tier:?}.{pace_mode:?}"),
                "actor.qa",
                77,
                tier,
                pace_mode,
                StageSlotHook::Center,
            );
            let compiled = compile_holo_summon(&req, &safe_zone).expect("compile summon");
            validate_holo_summon(&compiled).expect("validate summon");
            if pace_mode == PaceMode::InstantTacticalSkip {
                assert_eq!(compiled.total_duration_ms, 0);
                assert_eq!(compiled.blocking_duration_ms, 0);
            }
            match baseline_digest {
                None => baseline_digest = Some(compiled.final_board_digest),
                Some(expected) => assert_eq!(compiled.final_board_digest, expected),
            }
        }
    }
}

#[test]
fn showcase_report_all_invariants_and_json_roundtrip_determinism() {
    let a = run_holo_summon_director_showcase();
    let b = run_holo_summon_director_showcase();
    assert_eq!(a, b);
    assert!(a.all_invariants_passed);
    assert!(a.all_sorted_chronologically);
    assert!(a.all_skip_modes_zero_ms);
    assert!(a.all_safe_zones_clear);
    assert!(a.all_budgets_within_cap);
    assert!(a.all_final_board_digests_match);
    assert!(a.boss_phase2_verified);
    assert!(a.aeon_epiphany_verified);
    assert!(a.rejected_clipping_verified);

    let json = run_holo_summon_director_showcase_json();
    assert!(json.is_ascii());
    let decoded: HoloSummonDirectorReport =
        serde_json::from_str(&json).expect("deserialize report");
    assert_eq!(decoded.suite_digest, a.suite_digest);
    assert_eq!(decoded.total_entries, a.total_entries);
}
