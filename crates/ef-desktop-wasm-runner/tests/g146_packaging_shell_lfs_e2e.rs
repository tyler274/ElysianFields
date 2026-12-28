#![forbid(unsafe_code)]
//! G146 launch validation, player-id pre-trim control rejection, and subpath
//! hygiene E2E suite for `ef-desktop-wasm-runner`.

use ef_desktop_wasm_runner::{
    CANONICAL_WASM_SUBPATH, LaunchConfig, LaunchProfileKind, RunnerError,
    validate_elysianfields_subpath, validate_launch_config,
};

#[test]
fn g146_player_id_rejects_raw_control_c1_and_bidi_before_trim() {
    for bad_id in [
        "stelle\r\n",
        "\u{0085}stelle",
        "stelle\0",
        "st\u{200B}elle",
        "stelle\u{202E}",
    ] {
        let cfg = LaunchConfig {
            player_id: bad_id.to_owned(),
            ..LaunchConfig::default_for_profile(LaunchProfileKind::DesktopHeadlessSlice)
        };
        assert!(
            matches!(
                validate_launch_config(&cfg),
                Err(RunnerError::InvalidPlayerId { .. })
            ),
            "must reject player_id {bad_id:?}"
        );
    }

    let ok = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopHeadlessSlice);
    assert!(validate_launch_config(&ok).is_ok());
}

#[test]
fn g146_wasm_subpath_blocks_traversal_encoding_and_bidi() {
    assert!(validate_elysianfields_subpath(CANONICAL_WASM_SUBPATH).is_ok());
    assert!(validate_elysianfields_subpath("/elysianfields/assets").is_ok());
    for bad in [
        "/elysianfields/../etc",
        "/elysianfields/%2e%2e",
        "/elysianfields/%252f",
        "/elysianfields/%3a",
        "/elysianfields\u{202E}",
        "/elysianfields\u{0085}",
        "/elysianfields//assets",
        "/other",
    ] {
        assert!(
            matches!(
                validate_elysianfields_subpath(bad),
                Err(RunnerError::UnsafeSubpath { .. })
            ),
            "must reject subpath {bad:?}"
        );
    }
}
