//! QA tests covering `ef-desktop-wasm-runner` CLI/env validation bounds,
//! BiDi/control-char `player_id` guards, `/elysianfields` subpath security,
//! canvas/DPR overflow safety, and deterministic showcase JSON digests.

#![forbid(unsafe_code)]

use ef_desktop_wasm_runner::validation::MAX_ENV_VARS;
use ef_desktop_wasm_runner::{
    CANONICAL_WASM_SUBPATH, DesktopWasmRunnerReport, LaunchConfig, LaunchProfileKind,
    MAX_CANVAS_DIM, MAX_DPR_SCALE_BPS, MAX_PLAYER_ID_LEN, MAX_SCRIPT_ACTIONS, MIN_CANVAS_DIM,
    RunnerError, WindowResolution, compute_canvas_metrics_clamped, parse_and_validate_args,
    run_desktop_wasm_runner_showcase, run_desktop_wasm_runner_showcase_json,
    scale_canvas_dim_by_dpr_clamped, validate_elysianfields_subpath, validate_launch_config,
};
use ef_interactive_duel::{PlayMode, ScriptedAction};
use ef_playable_shell::{AudioDistributionMode, ColorVisionPreference};

#[test]
fn parse_args_player_id_bidi_controls_missing_values_and_env_limits() {
    // Exact MAX_PLAYER_ID_LEN passes; +1 fails closed.
    let mut cfg = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopHeadlessSlice);
    cfg.player_id = "p".repeat(MAX_PLAYER_ID_LEN);
    assert!(validate_launch_config(&cfg).is_ok());
    cfg.player_id = "p".repeat(MAX_PLAYER_ID_LEN + 1);
    assert!(matches!(
        validate_launch_config(&cfg),
        Err(RunnerError::InvalidPlayerId { .. })
    ));

    // Control, zero-width, and BiDi formatting characters fail closed.
    for bad_id in [
        "st\0elle",
        "st\nelle",
        "st\u{200B}elle",
        "st\u{202E}elle",
        "st\u{2066}elle",
        "\u{FEFF}stelle",
    ] {
        cfg.player_id = bad_id.to_owned();
        assert!(
            matches!(
                validate_launch_config(&cfg),
                Err(RunnerError::InvalidPlayerId { .. })
            ),
            "expected InvalidPlayerId for {bad_id:?}"
        );
    }

    // Flags requiring values fail closed when trailing without a value.
    for flag in [
        "--profile",
        "--play-mode",
        "--resolution",
        "--subpath",
        "--seed",
        "--skip-latency-ms",
        "--player-id",
    ] {
        assert_eq!(
            parse_and_validate_args(&[flag.to_owned()], &[]),
            Err(RunnerError::MissingFlagValue {
                flag: flag.to_owned(),
            })
        );
    }

    // Oversized env table fails closed.
    let huge_env: Vec<(String, String)> = (0..=MAX_ENV_VARS)
        .map(|i| (format!("OTHER_{i}"), "1".to_owned()))
        .collect();
    assert_eq!(
        parse_and_validate_args(&[], &huge_env),
        Err(RunnerError::TooManyArgs {
            count: MAX_ENV_VARS + 1,
            max: MAX_ENV_VARS,
        })
    );
}

#[test]
fn resolution_parse_and_subpath_unicode_and_segment_guards() {
    assert_eq!(
        WindowResolution::parse("320x240"),
        Ok(WindowResolution::new(320, 240))
    );
    assert_eq!(
        WindowResolution::parse("7680x4320"),
        Ok(WindowResolution::new(7_680, 4_320))
    );
    assert_eq!(
        WindowResolution::parse("1280X720"),
        Ok(WindowResolution::new(1_280, 720))
    );
    for bad_res in [
        "",
        "1280",
        "-1x720",
        "1280x",
        "x720",
        "abcxdef",
        "99999999999999x720",
        "319x240",
        "7681x4320",
    ] {
        assert!(
            WindowResolution::parse(bad_res).is_err(),
            "bad res: {bad_res}"
        );
    }

    // Valid nested subpath with alphanumeric, dash, underscore, and dot characters.
    assert_eq!(
        validate_elysianfields_subpath("/elysianfields/assets/v1-2_3.wasm"),
        Ok("/elysianfields/assets/v1-2_3.wasm".to_owned())
    );
    assert_eq!(
        validate_elysianfields_subpath(CANONICAL_WASM_SUBPATH),
        Ok(CANONICAL_WASM_SUBPATH.to_owned())
    );

    // Reject trailing traversal, non-ASCII bytes, and punctuation outside allowed set.
    for bad_path in [
        "/elysianfields/a/..",
        "/elysianfields/caf\u{00e9}",
        "/elysianfields/dir:name",
        "/elysianfields/dir;name",
    ] {
        assert!(
            matches!(
                validate_elysianfields_subpath(bad_path),
                Err(RunnerError::UnsafeSubpath { .. })
            ),
            "expected UnsafeSubpath for {bad_path:?}"
        );
    }
}

#[test]
fn script_length_bounds_and_env_cli_enum_parsing() {
    let mut scripted = LaunchConfig::default_for_profile(LaunchProfileKind::PlayModeScripted);
    scripted.script_actions.clear();
    assert_eq!(
        validate_launch_config(&scripted),
        Err(RunnerError::InvalidScriptLength {
            count: 0,
            max: MAX_SCRIPT_ACTIONS,
        })
    );
    scripted.script_actions = (0..=MAX_SCRIPT_ACTIONS)
        .map(|_| ScriptedAction::new("pass_priority"))
        .collect();
    assert_eq!(
        validate_launch_config(&scripted),
        Err(RunnerError::InvalidScriptLength {
            count: MAX_SCRIPT_ACTIONS + 1,
            max: MAX_SCRIPT_ACTIONS,
        })
    );

    let env = vec![
        ("EF_PLAY_MODE".to_owned(), "story".to_owned()),
        ("EF_AUDIO_MODE".to_owned(), "non_commercial".to_owned()),
        ("EF_COLOR_VISION".to_owned(), "high_contrast".to_owned()),
        ("EF_CLARITY".to_owned(), "1".to_owned()),
    ];
    let parsed = parse_and_validate_args(&["--play-mode".to_owned(), "commander".to_owned()], &env)
        .expect("env + cli enum parse");
    assert_eq!(parsed.play_mode, PlayMode::Commander);
    assert_eq!(parsed.audio_mode, AudioDistributionMode::NonCommercial);
    assert_eq!(parsed.color_vision, ColorVisionPreference::HighContrast);
    assert!(parsed.flat_tactical_clarity);

    assert!(parse_and_validate_args(&["--audio-mode".to_owned(), "free".to_owned()], &[]).is_err());
    assert!(
        parse_and_validate_args(&["--color-vision".to_owned(), "neon".to_owned()], &[]).is_err()
    );
    assert!(
        parse_and_validate_args(&[], &[("EF_CLARITY".to_owned(), "maybe".to_owned())]).is_err()
    );
}

#[test]
fn canvas_dpr_overflow_safety_and_showcase_json_determinism() {
    let huge = compute_canvas_metrics_clamped(u32::MAX, u32::MAX, u32::MAX);
    assert_eq!(huge.logical_width, MAX_CANVAS_DIM);
    assert_eq!(huge.logical_height, MAX_CANVAS_DIM);
    assert_eq!(huge.dpr_bps, MAX_DPR_SCALE_BPS);
    assert_eq!(huge.physical_width, MAX_CANVAS_DIM);
    assert_eq!(huge.physical_height, MAX_CANVAS_DIM);
    assert_eq!(
        huge.pixel_count_u64,
        u64::from(MAX_CANVAS_DIM) * u64::from(MAX_CANVAS_DIM)
    );
    assert_eq!(scale_canvas_dim_by_dpr_clamped(1, 5_000), MIN_CANVAS_DIM);

    let json_a = run_desktop_wasm_runner_showcase_json().expect("json a");
    let json_b = run_desktop_wasm_runner_showcase_json().expect("json b");
    assert!(json_a.is_ascii());
    assert_eq!(json_a, json_b);

    let decoded: DesktopWasmRunnerReport = serde_json::from_str(&json_a).expect("decode json");
    let direct = run_desktop_wasm_runner_showcase().expect("direct showcase");
    assert!(direct.all_profiles_passed);
    assert_eq!(decoded, direct);
}
