#![forbid(unsafe_code)]

use ef_purple_team_audit::{
    BAN_FLAG_DISABLE, BAN_FLAG_HOUSE, BAN_FLAG_STANDARD, KANI_HARNESS_COUNT, WAV_HEADER_BYTES,
    checked_wav_total_len, closed_visibility_non_leaking, model_pan_gains_are_bounded,
    rule0_card_is_banned_flags, run_purple_team_model_summary, weather_audio_findings,
};

#[test]
fn purple_team_model_summary_and_findings_are_complete_and_bounded() {
    let summary = run_purple_team_model_summary();
    assert_eq!(summary.kani_harness_count, KANI_HARNESS_COUNT);
    assert!(summary.all_model_checks_passed);
    assert_eq!(summary.model_checks_passed, summary.model_checks_total);

    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0, 5.0] {
        assert!(model_pan_gains_are_bounded(bad));
    }
    assert!(rule0_card_is_banned_flags(
        BAN_FLAG_DISABLE | BAN_FLAG_HOUSE
    ));
    assert!(!rule0_card_is_banned_flags(
        BAN_FLAG_DISABLE | BAN_FLAG_STANDARD
    ));
    assert!(closed_visibility_non_leaking(
        [1, 2, 3, 4],
        [9, 8, 7, 6],
        [1, 2],
        [3, 4]
    ));
    assert_eq!(checked_wav_total_len(0), Some(WAV_HEADER_BYTES));
    assert_eq!(checked_wav_total_len(u32::MAX), None);

    let findings = weather_audio_findings();
    assert!(!findings.is_empty());
    assert!(
        findings
            .iter()
            .all(|f| !f.id.is_empty() && f.summary.is_ascii())
    );
}
