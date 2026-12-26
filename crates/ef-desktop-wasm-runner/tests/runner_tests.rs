#![forbid(unsafe_code)]
//! Integration tests for `ef-desktop-wasm-runner` covering all 5 launch profiles,
//! argv/env parsing, `/elysianfields` subpath validation, resolution & frame-budget
//! caps, skip latency enforcement, backend compatibility, and showcase determinism.

use ef_desktop_wasm_runner::{
    CANONICAL_WASM_SUBPATH, DEFAULT_OFFSCREEN_DIM, DisplayBackendPreference, LaunchConfig,
    LaunchProfileKind, MAX_CLI_ARGS, MAX_FRAME_CAP, MAX_SCRIPT_ACTIONS, MAX_WINDOW_HEIGHT,
    MAX_WINDOW_WIDTH, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH, RunnerError, WindowResolution,
    execute_launch_profile, parse_and_validate_args, run_desktop_wasm_runner_showcase,
    run_desktop_wasm_runner_showcase_json, validate_elysianfields_subpath, validate_launch_config,
};
use ef_interactive_duel::{PlayMode, ScriptedAction, default_script_for_mode};
use ef_live_window_bridge::TargetPlatform;
use ef_playable_shell::{AudioDistributionMode, ColorVisionPreference, RenderBudgetTier};

fn argv(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn env_pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn all_five_default_launch_profiles_validate_cleanly() {
    assert_eq!(LaunchProfileKind::ALL.len(), 5);
    for kind in LaunchProfileKind::ALL {
        let cfg = LaunchConfig::default_for_profile(kind);
        validate_launch_config(&cfg).expect("default profile must be valid");
        assert_eq!(LaunchProfileKind::parse_slug(kind.slug()), Ok(kind));
    }
}

#[test]
fn execute_desktop_native_window_profile_succeeds() {
    let cfg = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopNativeWindow);
    let receipt = execute_launch_profile(&cfg).expect("native window profile");
    assert_eq!(receipt.profile, LaunchProfileKind::DesktopNativeWindow);
    assert!(receipt.platform_matrix_entry_verified);
    assert_eq!(receipt.render_budget_tier, RenderBudgetTier::Desktop);
    assert!(receipt.subpath.is_none());
    assert!(receipt.keyboard_parity_ok);
    assert!(receipt.instant_skip_ok);
    assert_eq!(receipt.skip_latency_ms, 0);
    assert!(receipt.all_checks_passed);
}

#[test]
fn execute_desktop_headless_slice_profile_succeeds() {
    let cfg = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopHeadlessSlice);
    let receipt = execute_launch_profile(&cfg).expect("headless slice profile");
    assert_eq!(receipt.profile, LaunchProfileKind::DesktopHeadlessSlice);
    assert_eq!(receipt.play_mode, PlayMode::Story);
    assert_eq!(receipt.frames_executed, u64::from(cfg.max_frames));
    assert!(receipt.streaming_budget.conservation_ok);
    assert!(receipt.accesskit_node_count > 0);
    assert!(receipt.all_checks_passed);
}

#[test]
fn execute_desktop_render_offscreen_profile_uses_512_square_default() {
    let cfg = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopRenderOffscreen);
    assert_eq!(cfg.resolution.width, DEFAULT_OFFSCREEN_DIM);
    assert_eq!(cfg.resolution.height, DEFAULT_OFFSCREEN_DIM);
    assert!(cfg.flat_tactical_clarity);
    let receipt = execute_launch_profile(&cfg).expect("offscreen profile");
    assert_eq!(receipt.profile, LaunchProfileKind::DesktopRenderOffscreen);
    assert!(receipt.all_checks_passed);
}

#[test]
fn execute_wasm_browser_elysianfields_enforces_mobile_webgpu_budget() {
    let cfg = LaunchConfig::default_for_profile(LaunchProfileKind::WasmBrowserElysianFields);
    assert_eq!(cfg.platform, TargetPlatform::WebAssembly);
    assert_eq!(cfg.subpath.as_deref(), Some(CANONICAL_WASM_SUBPATH));
    let receipt = execute_launch_profile(&cfg).expect("wasm profile");
    assert_eq!(receipt.profile, LaunchProfileKind::WasmBrowserElysianFields);
    assert_eq!(receipt.render_budget_tier, RenderBudgetTier::MobileWebGpu);
    assert_eq!(receipt.streaming_budget.limit_bytes, 1_536 * 1024);
    assert_eq!(receipt.streaming_budget.uploaded_bytes, 1_536 * 1024);
    assert!(receipt.streaming_budget.conservation_ok);
    assert!(receipt.instant_skip_ok);
    assert!(receipt.all_checks_passed);
}

#[test]
fn execute_play_mode_scripted_profile_runs_custom_script_deterministically() {
    let mut cfg = LaunchConfig::default_for_profile(LaunchProfileKind::PlayModeScripted);
    cfg.play_mode = PlayMode::PvPvE;
    cfg.script_actions = default_script_for_mode(PlayMode::PvPvE);
    let r1 = execute_launch_profile(&cfg).expect("scripted run 1");
    let r2 = execute_launch_profile(&cfg).expect("scripted run 2");
    assert_eq!(r1.receipt_digest, r2.receipt_digest);
    assert_eq!(r1.session_digest, r2.session_digest);
    assert_eq!(r1.save_checksum_fnv1a64, r2.save_checksum_fnv1a64);
    assert!(r1.all_checks_passed);
}

#[test]
fn subpath_validation_accepts_canonical_and_nested_elysianfields_paths() {
    assert_eq!(
        validate_elysianfields_subpath("/elysianfields"),
        Ok("/elysianfields".to_owned())
    );
    assert_eq!(
        validate_elysianfields_subpath("/elysianfields/"),
        Ok("/elysianfields".to_owned())
    );
    assert_eq!(
        validate_elysianfields_subpath("/elysianfields/assets/v1/bundle.wasm"),
        Ok("/elysianfields/assets/v1/bundle.wasm".to_owned())
    );
}

#[test]
fn subpath_validation_rejects_traversal_injection_and_foreign_prefixes() {
    let bad_paths = [
        "",
        "elysianfields",
        "/",
        "/other",
        "/elysianfields2",
        "/elysianfields/../secret",
        "/elysianfields/./index.html",
        "/elysianfields//double",
        "/elysianfields/app?next=http://evil",
        "/elysianfields/app#frag",
        "/elysianfields/%2e%2e/etc",
        "/elysianfields\\win",
        "/elysianfields/has space",
        "/elysianfields/ctrl\nline",
    ];
    for path in bad_paths {
        assert!(
            matches!(
                validate_elysianfields_subpath(path),
                Err(RunnerError::UnsafeSubpath { .. })
            ),
            "expected UnsafeSubpath for `{path}`"
        );
    }
}

#[test]
fn non_wasm_profile_rejects_subpath_and_wasm_profile_requires_it() {
    let mut desktop = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopHeadlessSlice);
    desktop.subpath = Some("/elysianfields".to_owned());
    assert!(matches!(
        validate_launch_config(&desktop),
        Err(RunnerError::IncompatibleConfig { .. })
    ));

    let mut wasm = LaunchConfig::default_for_profile(LaunchProfileKind::WasmBrowserElysianFields);
    wasm.subpath = None;
    assert!(matches!(
        validate_launch_config(&wasm),
        Err(RunnerError::UnsafeSubpath { .. })
    ));
}

#[test]
fn resolution_bounds_enforce_min_and_max_dimensions() {
    assert!(
        WindowResolution::new(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT)
            .validate()
            .is_ok()
    );
    assert!(
        WindowResolution::new(MAX_WINDOW_WIDTH, MAX_WINDOW_HEIGHT)
            .validate()
            .is_ok()
    );
    assert!(matches!(
        WindowResolution::new(MIN_WINDOW_WIDTH - 1, 720).validate(),
        Err(RunnerError::InvalidResolution { .. })
    ));
    assert!(matches!(
        WindowResolution::new(1280, MAX_WINDOW_HEIGHT + 1).validate(),
        Err(RunnerError::InvalidResolution { .. })
    ));
    assert_eq!(
        WindowResolution::parse("1920X1080"),
        Ok(WindowResolution::new(1920, 1080))
    );
    assert!(matches!(
        WindowResolution::parse("1920*1080"),
        Err(RunnerError::InvalidFlagValue { .. })
    ));
}

#[test]
fn frame_cap_and_upload_budget_caps_fail_closed() {
    let mut cfg = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopHeadlessSlice);
    cfg.max_frames = 0;
    assert!(matches!(
        validate_launch_config(&cfg),
        Err(RunnerError::InvalidFrameCap { frames: 0, .. })
    ));

    cfg.max_frames = MAX_FRAME_CAP + 1;
    assert!(matches!(
        validate_launch_config(&cfg),
        Err(RunnerError::InvalidFrameCap { .. })
    ));

    cfg.max_frames = 4;
    cfg.frame_upload_budget_bytes = 0;
    assert!(matches!(
        validate_launch_config(&cfg),
        Err(RunnerError::FrameBudgetExceeded { requested: 0, .. })
    ));

    let mut wasm = LaunchConfig::default_for_profile(LaunchProfileKind::WasmBrowserElysianFields);
    wasm.frame_upload_budget_bytes = RenderBudgetTier::Desktop.max_upload_bytes_per_frame();
    assert!(matches!(
        validate_launch_config(&wasm),
        Err(RunnerError::FrameBudgetExceeded { .. })
    ));
}

#[test]
fn nonzero_skip_latency_fails_closed_via_config_and_cli() {
    let mut cfg = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopNativeWindow);
    cfg.skip_latency_ms = 1;
    assert!(matches!(
        validate_launch_config(&cfg),
        Err(RunnerError::SkipLatencyViolation { latency_ms: 1 })
    ));

    let parsed = parse_and_validate_args(&argv(&["--skip-latency-ms", "16"]), &[]);
    assert!(matches!(
        parsed,
        Err(RunnerError::SkipLatencyViolation { latency_ms: 16 })
    ));
}

#[test]
fn cli_parsing_rejects_unknown_flags_missing_values_and_conflicts() {
    assert!(matches!(
        parse_and_validate_args(&argv(&["--bogus"]), &[]),
        Err(RunnerError::UnknownFlag { .. })
    ));
    assert!(matches!(
        parse_and_validate_args(&argv(&["--resolution"]), &[]),
        Err(RunnerError::MissingFlagValue { .. })
    ));
    assert!(matches!(
        parse_and_validate_args(
            &argv(&["--render-offscreen", "--headless-vertical-slice"]),
            &[]
        ),
        Err(RunnerError::ConflictingProfileFlags { .. })
    ));
    assert!(matches!(
        parse_and_validate_args(
            &argv(&["--profile", "desktop-native-window", "--wasm-elysianfields"]),
            &[]
        ),
        Err(RunnerError::ConflictingProfileFlags { .. })
    ));
}

#[test]
fn cli_parsing_enforces_max_arg_count() {
    let too_many: Vec<String> = (0..=MAX_CLI_ARGS).map(|i| format!("--flag-{i}")).collect();
    assert!(matches!(
        parse_and_validate_args(&too_many, &[]),
        Err(RunnerError::TooManyArgs { .. })
    ));
}

#[test]
fn env_parsing_applies_overrides_and_cli_takes_precedence() {
    let env = env_pairs(&[
        ("EF_LAUNCH_PROFILE", "desktop-headless-slice"),
        ("EF_PLAY_MODE", "commander"),
        ("EF_WIDTH", "1600"),
        ("EF_HEIGHT", "900"),
        ("EF_MAX_FRAMES", "12"),
        ("EF_SEED", "42"),
        ("EF_AUDIO_MODE", "non_commercial"),
        ("EF_COLOR_VISION", "high_contrast"),
        ("EF_CLARITY", "true"),
        ("EF_PLAYER_ID", "march-7th"),
        ("UNRELATED_ENV", "ignored"),
    ]);
    let cfg = parse_and_validate_args(
        &argv(&["--max-frames", "8", "--color-vision", "deuteranopia"]),
        &env,
    )
    .expect("env + cli override");
    assert_eq!(cfg.profile, LaunchProfileKind::DesktopHeadlessSlice);
    assert_eq!(cfg.play_mode, PlayMode::Commander);
    assert_eq!(cfg.resolution, WindowResolution::new(1600, 900));
    assert_eq!(cfg.max_frames, 8);
    assert_eq!(cfg.seed, 42);
    assert_eq!(cfg.audio_mode, AudioDistributionMode::NonCommercial);
    assert_eq!(cfg.color_vision, ColorVisionPreference::Deuteranopia);
    assert!(cfg.flat_tactical_clarity);
    assert_eq!(cfg.player_id, "march-7th");
}

#[test]
fn env_parsing_rejects_unknown_ef_prefixed_keys_and_bad_booleans() {
    assert!(matches!(
        parse_and_validate_args(&[], &env_pairs(&[("EF_UNKNOWN_SETTING", "1")])),
        Err(RunnerError::UnknownEnvVar { .. })
    ));
    assert!(matches!(
        parse_and_validate_args(&[], &env_pairs(&[("EF_CLARITY", "maybe")])),
        Err(RunnerError::InvalidFlagValue { .. })
    ));
}

#[test]
fn display_backend_checks_platform_compatibility() {
    let mut linux_x11 = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopNativeWindow);
    linux_x11.platform = TargetPlatform::Linux;
    linux_x11.display_backend = DisplayBackendPreference::X11;
    assert!(validate_launch_config(&linux_x11).is_ok());

    linux_x11.display_backend = DisplayBackendPreference::Wayland;
    assert!(validate_launch_config(&linux_x11).is_ok());

    linux_x11.display_backend = DisplayBackendPreference::Headless;
    assert!(matches!(
        validate_launch_config(&linux_x11),
        Err(RunnerError::IncompatibleConfig { .. })
    ));

    linux_x11.display_backend = DisplayBackendPreference::WebCanvas;
    assert!(matches!(
        validate_launch_config(&linux_x11),
        Err(RunnerError::IncompatibleConfig { .. })
    ));

    let mut mac_wayland = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopNativeWindow);
    mac_wayland.platform = TargetPlatform::MacOs;
    mac_wayland.display_backend = DisplayBackendPreference::Wayland;
    assert!(matches!(
        validate_launch_config(&mac_wayland),
        Err(RunnerError::IncompatibleConfig { .. })
    ));
}

#[test]
fn scripted_profile_rejects_empty_or_oversized_scripts_and_bad_player_id() {
    let mut cfg = LaunchConfig::default_for_profile(LaunchProfileKind::PlayModeScripted);
    cfg.script_actions.clear();
    assert!(matches!(
        validate_launch_config(&cfg),
        Err(RunnerError::InvalidScriptLength { count: 0, .. })
    ));

    cfg.script_actions = vec![ScriptedAction::new("pass_priority"); MAX_SCRIPT_ACTIONS + 1];
    assert!(matches!(
        validate_launch_config(&cfg),
        Err(RunnerError::InvalidScriptLength { .. })
    ));

    let mut bad_pid = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopHeadlessSlice);
    bad_pid.player_id = "   ".to_owned();
    assert!(matches!(
        validate_launch_config(&bad_pid),
        Err(RunnerError::InvalidPlayerId { .. })
    ));
}

#[test]
fn showcase_exercises_all_five_profiles_and_all_fail_closed_probes() {
    let report = run_desktop_wasm_runner_showcase().expect("runner showcase");
    assert_eq!(report.profiles_exercised, 5);
    assert_eq!(report.receipts.len(), 5);
    assert!(report.invalid_flag_rejected);
    assert!(report.unsafe_subpath_rejected);
    assert!(report.oversized_resolution_rejected);
    assert!(report.excessive_frame_budget_rejected);
    assert!(report.nonzero_skip_rejected);
    assert!(report.all_profiles_passed);
    assert_ne!(report.report_digest, 0);

    let json = run_desktop_wasm_runner_showcase_json().expect("json showcase");
    let reparsed: ef_desktop_wasm_runner::DesktopWasmRunnerReport =
        serde_json::from_str(&json).expect("valid showcase json");
    assert_eq!(reparsed, report);
}
