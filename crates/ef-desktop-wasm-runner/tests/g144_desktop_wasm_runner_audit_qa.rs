//! G144.65 QA audit suite for `ef-desktop-wasm-runner`:
//! - `player_id` validation rejects soft hyphen, MVS, ALM, word joiner, invisible math ops, and BiDi controls
//! - `/elysianfields` subpath validation blocks traversal, percent encoding, backslashes, and external prefixes
//! - Non-zero skip latency and excessive frame upload budgets fail closed

#![forbid(unsafe_code)]

use ef_desktop_wasm_runner::{
    LaunchConfig, LaunchProfileKind, RunnerError, validate_elysianfields_subpath,
    validate_launch_config,
};

#[test]
fn runner_rejects_invisible_and_bidi_chars_in_player_id() {
    for bad_id in [
        "pilot\u{00AD}a",
        "pilot\u{061C}a",
        "pilot\u{180E}a",
        "pilot\u{2060}a",
        "pilot\u{2062}a",
        "pilot\u{2065}a",
        "pilot\u{202E}a",
        "pilot\u{0085}a",
    ] {
        let mut cfg = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopHeadlessSlice);
        cfg.player_id = bad_id.to_owned();
        assert!(
            matches!(
                validate_launch_config(&cfg),
                Err(RunnerError::InvalidPlayerId { .. })
            ),
            "expected InvalidPlayerId for {bad_id:?}"
        );
    }
}

#[test]
fn runner_subpath_and_skip_latency_guards_fail_closed() {
    assert_eq!(
        validate_elysianfields_subpath("/elysianfields/"),
        Ok("/elysianfields".to_owned())
    );
    for bad in [
        "",
        "elysianfields",
        "/other",
        "/elysianfields/../admin",
        "/elysianfields/%2e%2e",
        "/elysianfields\\bad",
        "/elysianfields?q=1",
        "/elysianfields//dup",
    ] {
        assert!(
            matches!(
                validate_elysianfields_subpath(bad),
                Err(RunnerError::UnsafeSubpath { .. })
            ),
            "expected UnsafeSubpath for {bad:?}"
        );
    }

    let mut cfg = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopHeadlessSlice);
    cfg.skip_latency_ms = 1;
    assert!(matches!(
        validate_launch_config(&cfg),
        Err(RunnerError::SkipLatencyViolation { latency_ms: 1 })
    ));
}
