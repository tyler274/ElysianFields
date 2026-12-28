#![forbid(unsafe_code)]

use ef_desktop_wasm_runner::{
    CANONICAL_WASM_SUBPATH, LaunchConfig, LaunchProfileKind, RunnerError,
    validate_elysianfields_subpath, validate_launch_config,
};

#[test]
fn desktop_wasm_runner_rejects_control_bidi_and_traversal_inputs() {
    for bad_id in [
        "player\x00",
        "pl\u{202e}ayer",
        "player\u{200b}",
        "\u{0085}p",
    ] {
        let cfg = LaunchConfig {
            player_id: bad_id.to_owned(),
            ..LaunchConfig::default_for_profile(LaunchProfileKind::DesktopHeadlessSlice)
        };
        assert!(matches!(
            validate_launch_config(&cfg),
            Err(RunnerError::InvalidPlayerId { .. })
        ));
    }

    assert!(validate_elysianfields_subpath(CANONICAL_WASM_SUBPATH).is_ok());
    for bad_path in [
        "/elysianfields/%2e%2e/secret",
        "/elysianfields/%252f",
        "/elysianfields/%3a",
        "/elysianfields/\u{202e}x",
        "/elysianfields/../x",
    ] {
        assert!(matches!(
            validate_elysianfields_subpath(bad_path),
            Err(RunnerError::UnsafeSubpath { .. })
        ));
    }
}
