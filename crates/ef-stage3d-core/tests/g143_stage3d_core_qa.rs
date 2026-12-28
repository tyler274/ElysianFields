#![forbid(unsafe_code)]

use ef_stage3d_core::{
    MAX_ACTIVE_STEMS, MAX_STEM_GAIN_BPS, MIN_ACTIVE_STEM_CAP, StageCueWindow,
    StageTimelineBoundsError, StemPolyphonyState, clamp_active_stem_cap_pure,
    clamp_stem_gain_bps_pure, validate_cue_pair_monotonic_pure, validate_cue_timeline_slice,
    validate_cue_window_pure,
};

#[test]
fn g143_stage3d_cue_window_and_timeline_monotonic_bounds() {
    assert_eq!(validate_cue_timeline_slice(&[]), Ok(0));
    assert_eq!(
        validate_cue_window_pure(StageCueWindow {
            start_ms: 500,
            end_ms: 500,
        }),
        Ok(0)
    );
    assert_eq!(
        validate_cue_window_pure(StageCueWindow {
            start_ms: 501,
            end_ms: 500,
        }),
        Err(StageTimelineBoundsError::InvertedCueWindow {
            start_ms: 501,
            end_ms: 500,
        })
    );
    assert_eq!(
        validate_cue_pair_monotonic_pure(
            StageCueWindow {
                start_ms: 200,
                end_ms: 400,
            },
            StageCueWindow {
                start_ms: 199,
                end_ms: 500,
            }
        ),
        Err(StageTimelineBoundsError::NonMonotonicCueStart {
            prev_start_ms: 200,
            next_start_ms: 199,
        })
    );

    let timeline = [
        StageCueWindow {
            start_ms: 0,
            end_ms: 250,
        },
        StageCueWindow {
            start_ms: 250,
            end_ms: 600,
        },
        StageCueWindow {
            start_ms: 600,
            end_ms: 900,
        },
    ];
    assert_eq!(validate_cue_timeline_slice(&timeline), Ok(3));
}

#[test]
fn g143_stage3d_stem_gain_and_polyphony_cap_bounds() {
    assert_eq!(clamp_stem_gain_bps_pure(0), 0);
    assert_eq!(clamp_stem_gain_bps_pure(u16::MAX), MAX_STEM_GAIN_BPS);
    assert_eq!(clamp_active_stem_cap_pure(0), MIN_ACTIVE_STEM_CAP);
    assert_eq!(clamp_active_stem_cap_pure(u16::MAX), MAX_ACTIVE_STEMS);

    let mut poly = StemPolyphonyState::new(2);
    assert_eq!(
        poly.release_one_checked(),
        Err(StageTimelineBoundsError::StemReleaseUnderflow)
    );
    poly = poly.acquire_one_checked().expect("stem 1");
    poly = poly.acquire_one_checked().expect("stem 2");
    assert_eq!(
        poly.acquire_one_checked(),
        Err(StageTimelineBoundsError::StemPolyphonyExceeded { active: 2, cap: 2 })
    );
    poly = poly.release_one_checked().expect("release 1");
    assert_eq!(poly.active, 1);
}
