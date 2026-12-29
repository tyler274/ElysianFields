#![forbid(unsafe_code)]
//! G145 zero-escape, finding coverage, and adversarial bounds QA suite for `ef-purple-team-audit`.

use std::collections::BTreeSet;

use ef_purple_team_audit::{
    BAN_FLAG_DISABLE, BAN_FLAG_HOUSE, BAN_FLAG_STANDARD, BAN_FLAG_UNBANNED, KANI_HARNESS_COUNT,
    WAV_HEADER_BYTES, WEATHER_AUDIO_KANI_HARNESS_COUNT, checked_wav_total_len,
    closed_visibility_non_leaking, model_hypergeom_bounds_u8, model_pan_gains_are_bounded,
    rule0_card_is_banned_flags, run_purple_team_model_summary, weather_audio_findings,
};

#[test]
fn g145_purple_team_summary_passes_all_model_checks() {
    let summary = run_purple_team_model_summary();
    assert!(summary.all_model_checks_passed);
    assert_eq!(summary.model_checks_passed, summary.model_checks_total);
    assert_eq!(summary.kani_harness_count, KANI_HARNESS_COUNT);
    const {
        assert!(WEATHER_AUDIO_KANI_HARNESS_COUNT > 0);
    }
}

#[test]
fn g145_adversarial_bounds_wav_pan_rule0_and_visibility() {
    assert_eq!(checked_wav_total_len(0), Some(WAV_HEADER_BYTES));
    assert_eq!(checked_wav_total_len(u32::MAX), None);

    for raw in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -1.0e12,
        1.0e12,
        -1.0,
        0.0,
        1.0,
    ] {
        assert!(model_pan_gains_are_bounded(raw), "pan failed for {raw}");
    }

    assert!(model_hypergeom_bounds_u8(12, 6, 4, 2));
    assert!(model_hypergeom_bounds_u8(255, 200, 100, 50));

    // House ban always wins over disable and explicit unban.
    assert!(rule0_card_is_banned_flags(
        BAN_FLAG_HOUSE | BAN_FLAG_DISABLE | BAN_FLAG_UNBANNED | BAN_FLAG_STANDARD
    ));
    assert!(!rule0_card_is_banned_flags(
        BAN_FLAG_DISABLE | BAN_FLAG_STANDARD
    ));
    assert!(!rule0_card_is_banned_flags(
        BAN_FLAG_UNBANNED | BAN_FLAG_STANDARD
    ));
    assert!(rule0_card_is_banned_flags(BAN_FLAG_STANDARD));

    assert!(closed_visibility_non_leaking(
        [10, 20, 30, 40],
        [50, 60, 70, 80],
        [90, 91],
        [92, 93]
    ));
}

#[test]
fn g145_weather_audio_findings_have_unique_ascii_records() {
    let findings = weather_audio_findings();
    assert!(!findings.is_empty());
    let mut ids = BTreeSet::new();
    for finding in &findings {
        assert!(
            ids.insert(finding.id.clone()),
            "duplicate id {}",
            finding.id
        );
        assert!(finding.id.is_ascii());
        assert!(finding.target.is_ascii());
        assert!(finding.summary.is_ascii());
        assert!(!finding.summary.is_empty());
    }
}
