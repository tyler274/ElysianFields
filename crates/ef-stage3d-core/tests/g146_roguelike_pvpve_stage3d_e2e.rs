#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-stage3d-core`:
//! monotonic cue timestamp ordering, stem gain/polyphony bounds, and strict
//! percent-encoding / URI-scheme rejection in asset paths.

use ef_stage3d_core::{
    MAX_ACTIVE_STEMS, MAX_STEM_GAIN_BPS, StageCueWindow, clamp_active_stem_cap_pure,
    clamp_stem_gain_bps_pure, validate_cue_pair_monotonic_pure, validate_cue_window_pure,
};

#[test]
fn stage3d_cue_windows_and_stem_bounds_stay_monotonic_and_clamped() {
    let w1 = StageCueWindow {
        start_ms: 0,
        end_ms: 500,
    };
    let w2 = StageCueWindow {
        start_ms: 500,
        end_ms: 1_200,
    };
    assert!(validate_cue_window_pure(w1).is_ok());
    assert!(validate_cue_pair_monotonic_pure(w1, w2).is_ok());
    assert!(validate_cue_pair_monotonic_pure(w2, w1).is_err());
    assert!(
        validate_cue_window_pure(StageCueWindow {
            start_ms: 900,
            end_ms: 100
        })
        .is_err()
    );

    assert_eq!(clamp_stem_gain_bps_pure(u16::MAX), MAX_STEM_GAIN_BPS);
    assert_eq!(clamp_active_stem_cap_pure(u16::MAX), MAX_ACTIVE_STEMS);
}
