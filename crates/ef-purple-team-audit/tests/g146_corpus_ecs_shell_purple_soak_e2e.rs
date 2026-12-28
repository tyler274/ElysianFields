//! G146.61 E2E tests for `ef-purple-team-audit`.
//!
//! Covers purple-team adversarial model checks, NaN/Inf pan gain clamping,
//! closed-visibility non-leakage, WAV overflow protection, and ASCII findings.

#![forbid(unsafe_code)]

use ef_purple_team_audit::{
    BAN_FLAG_DISABLE, BAN_FLAG_HOUSE, KANI_HARNESS_COUNT, WAV_HEADER_BYTES, checked_wav_total_len,
    closed_visibility_non_leaking, model_pan_gains_are_bounded, rule0_card_is_banned_flags,
    run_purple_team_model_summary, weather_audio_findings,
};

#[test]
fn purple_team_audit_invariants_and_bounds_hold() {
    let summary = run_purple_team_model_summary();
    assert_eq!(summary.kani_harness_count, KANI_HARNESS_COUNT);
    assert!(summary.all_model_checks_passed);
    assert_eq!(summary.model_checks_passed, summary.model_checks_total);

    for extreme in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1e25, 1e25] {
        assert!(model_pan_gains_are_bounded(extreme));
    }
    assert!(rule0_card_is_banned_flags(
        BAN_FLAG_DISABLE | BAN_FLAG_HOUSE
    ));
    assert!(closed_visibility_non_leaking(
        [1, 2, 3, 4],
        [9, 8, 7, 6],
        [1, 2],
        [3, 4]
    ));
    assert_eq!(checked_wav_total_len(0), Some(WAV_HEADER_BYTES));
    assert_eq!(checked_wav_total_len(u32::MAX), None);
    assert!(
        weather_audio_findings()
            .iter()
            .all(|f| f.summary.is_ascii())
    );
}
