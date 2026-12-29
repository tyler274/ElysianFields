use ef_holo_summon_director::{
    BeatCueSpec, ChoreographyBoundsError, ClampedCameraPoseInt, MAX_BEAT_CUES,
    MAX_CAMERA_DISTANCE_MM, MAX_CAMERA_FOV_MDEG, MAX_CAMERA_PITCH_MDEG, MAX_CUTIN_MS,
    MIN_CAMERA_DISTANCE_MM, MIN_CAMERA_FOV_MDEG, MIN_CAMERA_PITCH_MDEG, SummonPhase, SummonTier,
    clamp_camera_pose_int_pure, clamp_cutin_duration_ms_pure, default_tier_cutin_ms,
    is_cutin_budget_pair_valid_pure, validate_beat_cue_sequence,
};

#[test]
fn camera_pose_clamping_and_tier_cutin_budgets() {
    assert_eq!(
        clamp_camera_pose_int_pure(0, 0, i32::MIN),
        ClampedCameraPoseInt {
            fov_mdeg: MIN_CAMERA_FOV_MDEG,
            distance_mm: MIN_CAMERA_DISTANCE_MM,
            pitch_mdeg: MIN_CAMERA_PITCH_MDEG,
        }
    );
    assert_eq!(
        clamp_camera_pose_int_pure(u32::MAX, u32::MAX, i32::MAX),
        ClampedCameraPoseInt {
            fov_mdeg: MAX_CAMERA_FOV_MDEG,
            distance_mm: MAX_CAMERA_DISTANCE_MM,
            pitch_mdeg: MAX_CAMERA_PITCH_MDEG,
        }
    );
    let mid = clamp_camera_pose_int_pure(52_000, 8_500, -32_000);
    assert_eq!(mid.fov_mdeg, 52_000);
    assert_eq!(mid.distance_mm, 8_500);
    assert_eq!(mid.pitch_mdeg, -32_000);

    assert_eq!(clamp_cutin_duration_ms_pure(0), 0);
    assert_eq!(clamp_cutin_duration_ms_pure(99_999), MAX_CUTIN_MS);

    let mut prev = 0;
    for tier in SummonTier::ALL {
        let ms = default_tier_cutin_ms(tier);
        assert!(ms >= prev);
        assert!(ms <= MAX_CUTIN_MS);
        prev = ms;
    }
    assert!(is_cutin_budget_pair_valid_pure(100, 400, MAX_CUTIN_MS));
    assert!(!is_cutin_budget_pair_valid_pure(500, 400, MAX_CUTIN_MS));
    assert!(!is_cutin_budget_pair_valid_pure(100, 500, MAX_CUTIN_MS + 1));
}

#[test]
fn beat_cue_ordering_and_cutin_budget_fail_closed() {
    let valid = [
        BeatCueSpec {
            cue_id: 10,
            timestamp_ms: 0,
            phase: SummonPhase::CardZoom,
        },
        BeatCueSpec {
            cue_id: 20,
            timestamp_ms: 900,
            phase: SummonPhase::CircleIgnite,
        },
        BeatCueSpec {
            cue_id: 30,
            timestamp_ms: 2_200,
            phase: SummonPhase::TabletopReturn,
        },
    ];
    let d1 = validate_beat_cue_sequence(&valid, 2_200).expect("valid cues");
    let d2 = validate_beat_cue_sequence(&valid, 2_200).expect("deterministic digest");
    assert_eq!(d1, d2);

    assert_eq!(
        validate_beat_cue_sequence(&valid, MAX_CUTIN_MS + 1),
        Err(ChoreographyBoundsError::CutinBudgetExceeded {
            requested_ms: MAX_CUTIN_MS + 1,
            max_ms: MAX_CUTIN_MS,
        })
    );
    assert_eq!(
        validate_beat_cue_sequence(&valid, 2_000),
        Err(ChoreographyBoundsError::BeatCueExceedsCutinBudget {
            cue_id: 30,
            timestamp_ms: 2_200,
            cutin_ms: 2_000,
        })
    );

    let out_of_order = [valid[0], valid[2], valid[1]];
    assert_eq!(
        validate_beat_cue_sequence(&out_of_order, MAX_CUTIN_MS),
        Err(ChoreographyBoundsError::BeatCueOutOfOrder {
            index: 2,
            prev_ms: 2_200,
            curr_ms: 900,
        })
    );

    let too_many: Vec<BeatCueSpec> = (0..=MAX_BEAT_CUES)
        .map(|i| BeatCueSpec {
            cue_id: i as u32,
            timestamp_ms: i as u32,
            phase: SummonPhase::CardZoom,
        })
        .collect();
    assert_eq!(
        validate_beat_cue_sequence(&too_many, MAX_CUTIN_MS),
        Err(ChoreographyBoundsError::TooManyBeatCues {
            count: MAX_BEAT_CUES + 1,
            max: MAX_BEAT_CUES,
        })
    );
}
