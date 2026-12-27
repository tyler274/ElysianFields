use ef_stage3d_core::{
    DEFAULT_STEM_GAIN_BPS, MAX_ACTIVE_STEMS, MAX_STEM_GAIN_BPS, MIN_ACTIVE_STEM_CAP,
    MIN_STEM_GAIN_BPS, STAGE3D_BOUNDS_KANI_HARNESS_COUNT, StageCueWindow, StageTimelineBoundsError,
    StemPolyphonyState, clamp_active_stem_cap_pure, clamp_stem_gain_bps_pure,
    validate_cue_pair_monotonic_pure, validate_cue_timeline_slice, validate_cue_window_pure,
};

#[test]
fn cue_window_and_timeline_enforce_monotonic_starts() {
    assert_eq!(STAGE3D_BOUNDS_KANI_HARNESS_COUNT, 2);
    let c1 = StageCueWindow {
        start_ms: 100,
        end_ms: 500,
    };
    let c2 = StageCueWindow {
        start_ms: 100,
        end_ms: 800,
    };
    let c3 = StageCueWindow {
        start_ms: 400,
        end_ms: 900,
    };
    assert_eq!(validate_cue_window_pure(c1), Ok(400));
    assert_eq!(validate_cue_pair_monotonic_pure(c1, c2), Ok(700));
    assert_eq!(validate_cue_timeline_slice(&[c1, c2, c3]), Ok(3));
    assert_eq!(validate_cue_timeline_slice(&[]), Ok(0));

    let inverted = StageCueWindow {
        start_ms: 900,
        end_ms: 100,
    };
    assert_eq!(
        validate_cue_window_pure(inverted),
        Err(StageTimelineBoundsError::InvertedCueWindow {
            start_ms: 900,
            end_ms: 100,
        })
    );
    assert_eq!(
        validate_cue_pair_monotonic_pure(c3, c1),
        Err(StageTimelineBoundsError::NonMonotonicCueStart {
            prev_start_ms: 400,
            next_start_ms: 100,
        })
    );
}

#[test]
fn stem_gain_and_polyphony_cap_enforce_limits() {
    assert_eq!(clamp_stem_gain_bps_pure(MIN_STEM_GAIN_BPS), 0);
    assert_eq!(
        clamp_stem_gain_bps_pure(DEFAULT_STEM_GAIN_BPS),
        DEFAULT_STEM_GAIN_BPS
    );
    assert_eq!(clamp_stem_gain_bps_pure(u16::MAX), MAX_STEM_GAIN_BPS);
    assert_eq!(clamp_active_stem_cap_pure(0), MIN_ACTIVE_STEM_CAP);
    assert_eq!(clamp_active_stem_cap_pure(999), MAX_ACTIVE_STEMS);

    let mut state = StemPolyphonyState::new(2);
    assert_eq!(
        state.release_one_checked(),
        Err(StageTimelineBoundsError::StemReleaseUnderflow)
    );
    state = state.acquire_one_checked().expect("slot 1");
    state = state.acquire_one_checked().expect("slot 2");
    assert_eq!(
        state.acquire_one_checked(),
        Err(StageTimelineBoundsError::StemPolyphonyExceeded { active: 2, cap: 2 })
    );
    state = state.release_one_checked().expect("release 1");
    assert_eq!(state.active, 1);
}
