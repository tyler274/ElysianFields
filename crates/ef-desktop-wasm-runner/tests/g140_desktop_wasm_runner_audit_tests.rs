#![forbid(unsafe_code)]

//! Targeted audit regression tests for `MAX_ENV_VARS` capping, BiDi/zero-width
//! `player_id` rejection, and unsigned decimal integer parsing hygiene.

use ef_desktop_wasm_runner::validation::MAX_ENV_VARS;
use ef_desktop_wasm_runner::{
    LaunchConfig, LaunchProfileKind, RunnerError, WindowResolution, parse_and_validate_args,
    validate_launch_config,
};

#[test]
fn env_var_count_above_cap_fails_closed() {
    let env: Vec<(String, String)> = (0..=MAX_ENV_VARS)
        .map(|i| (format!("OTHER_{i}"), "1".to_owned()))
        .collect();
    let err = parse_and_validate_args(&[], &env).expect_err("oversized env must fail");
    assert!(matches!(
        err,
        RunnerError::TooManyArgs {
            count,
            max: MAX_ENV_VARS,
        } if count == MAX_ENV_VARS + 1
    ));
}

#[test]
fn player_id_rejects_bidi_and_zero_width_spoofing_chars() {
    for bad in ["alice\u{202E}bob", "alice\u{200B}bob", "alice\u{FEFF}bob"] {
        let mut cfg = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopHeadlessSlice);
        cfg.player_id = bad.to_owned();
        assert!(
            matches!(
                validate_launch_config(&cfg),
                Err(RunnerError::InvalidPlayerId { .. })
            ),
            "expected InvalidPlayerId for {bad:?}"
        );
    }
}

#[test]
fn resolution_and_numeric_flags_reject_leading_plus_sign() {
    assert!(matches!(
        WindowResolution::parse("+1280x720"),
        Err(RunnerError::InvalidFlagValue { .. })
    ));
    assert!(matches!(
        WindowResolution::parse("1280x+720"),
        Err(RunnerError::InvalidFlagValue { .. })
    ));
    assert!(matches!(
        parse_and_validate_args(&["--max-frames".to_owned(), "+5".to_owned()], &[]),
        Err(RunnerError::InvalidFlagValue { .. })
    ));
    assert!(matches!(
        parse_and_validate_args(&["--seed".to_owned(), "+42".to_owned()], &[]),
        Err(RunnerError::InvalidFlagValue { .. })
    ));
}
