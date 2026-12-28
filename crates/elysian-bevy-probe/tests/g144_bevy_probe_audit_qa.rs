#![forbid(unsafe_code)]

use elysian_bevy_probe::{
    MAX_CUMULATIVE_RUNTIME_US, MAX_FRAME_DELTA_US, MAX_PROBE_TICKS, MIN_FRAME_DELTA_US,
    checked_accumulate_runtime_us_pure, clamp_frame_delta_us_pure, clamp_probe_tick_cap_pure,
    is_valid_probe_route, validate_frame_delta_us_pure, validate_probe_tick_count_pure,
};

#[test]
fn probe_route_rejects_encoded_traversal_nul_double_encoding_and_bidi_chars() {
    assert!(is_valid_probe_route("/elysianfields/probe"));
    for bad in [
        "/elysianfields/a%2eb",
        "/elysianfields/a%2fb",
        "/elysianfields/a%5cb",
        "/elysianfields/a%00b",
        "/elysianfields/%252e%252e/x",
        "/elysianfields/pr\u{00AD}obe",
        "/elysianfields/pr\u{061C}obe",
        "/elysianfields/pr\u{180E}obe",
        "/elysianfields/pr\u{2064}obe",
        "/elysianfields/pr\u{202E}obe",
        "/elysianfields/pr\u{FEFF}obe",
    ] {
        assert!(!is_valid_probe_route(bad), "expected rejection for {bad:?}");
    }
}

#[test]
fn probe_tick_and_delta_bounds_prevent_overflow() {
    assert_eq!(clamp_frame_delta_us_pure(0), MIN_FRAME_DELTA_US);
    assert_eq!(clamp_frame_delta_us_pure(u32::MAX), MAX_FRAME_DELTA_US);
    assert!(validate_frame_delta_us_pure(0).is_err());
    assert!(validate_frame_delta_us_pure(MAX_FRAME_DELTA_US + 1).is_err());
    assert_eq!(clamp_probe_tick_cap_pure(0), 1);
    assert_eq!(clamp_probe_tick_cap_pure(u32::MAX), MAX_PROBE_TICKS);
    assert!(validate_probe_tick_count_pure(MAX_PROBE_TICKS + 1, MAX_PROBE_TICKS).is_err());
    assert!(
        checked_accumulate_runtime_us_pure(MAX_CUMULATIVE_RUNTIME_US, 1, MAX_CUMULATIVE_RUNTIME_US)
            .is_err()
    );
}
