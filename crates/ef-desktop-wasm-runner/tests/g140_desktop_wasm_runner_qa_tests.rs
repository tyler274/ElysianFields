//! Integration QA tests for desktop and WebAssembly runner config validation,
//! backend/platform parity, offline `/elysianfields` subpath security, and deterministic startup.

#![forbid(unsafe_code)]

use ef_desktop_wasm_runner::{
    CANONICAL_WASM_SUBPATH, DEFAULT_DESKTOP_HEIGHT, DEFAULT_DESKTOP_WIDTH, DEFAULT_DPR_SCALE_BPS,
    DEFAULT_FRAME_STEP_US, DisplayBackendPreference, LaunchConfig, LaunchProfileKind, MAX_CLI_ARGS,
    MAX_FRAME_CAP, MAX_FRAME_STEP_US, MAX_WINDOW_HEIGHT, MAX_WINDOW_WIDTH, MIN_CANVAS_DIM,
    MIN_DPR_SCALE_BPS, MIN_FRAME_CAP, MIN_FRAME_STEP_US, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH,
    RunnerBoundsError, RunnerError, WindowResolution, clamp_canvas_dim, clamp_dpr_scale_bps,
    clamp_frame_step_us, default_desktop_canvas_metrics, execute_launch_profile,
    parse_and_validate_args, run_desktop_wasm_runner_showcase, validate_canvas_and_step_params,
    validate_elysianfields_subpath, validate_launch_config,
};
use ef_live_window_bridge::TargetPlatform;
use ef_playable_shell::RenderBudgetTier;

#[test]
fn profile_defaults_cli_env_override_and_fail_closed_validation() {
    for kind in LaunchProfileKind::ALL {
        assert_eq!(LaunchProfileKind::parse_slug(kind.slug()), Ok(kind));
        assert!(kind.slug().is_ascii() && !kind.slug().is_empty());
        assert!(kind.label().is_ascii() && !kind.label().is_empty());
        let cfg = LaunchConfig::default_for_profile(kind);
        validate_launch_config(&cfg).expect("default profile config must be valid");
        assert_eq!(cfg.skip_latency_ms, 0);
        assert_eq!(cfg.subpath.is_some(), kind.requires_wasm_subpath());
    }

    // CLI flags override EF_* environment variables.
    let env = vec![
        (
            "EF_LAUNCH_PROFILE".to_owned(),
            "desktop-headless-slice".to_owned(),
        ),
        ("EF_WIDTH".to_owned(), "1024".to_owned()),
        ("EF_HEIGHT".to_owned(), "600".to_owned()),
        ("EF_MAX_FRAMES".to_owned(), "5".to_owned()),
        ("EF_SEED".to_owned(), "42".to_owned()),
        ("IGNORED_UNRELATED".to_owned(), "123".to_owned()),
    ];
    let args = vec![
        "--resolution".to_owned(),
        "1280x720".to_owned(),
        "--max-frames".to_owned(),
        "3".to_owned(),
        "--seed".to_owned(),
        "99".to_owned(),
    ];
    let merged = parse_and_validate_args(&args, &env).expect("env + cli parse");
    assert_eq!(merged.resolution, WindowResolution::new(1280, 720));
    assert_eq!(merged.max_frames, 3);
    assert_eq!(merged.seed, 99);

    // Unknown flag, unknown EF_* env key, conflicting profiles, and excessive arg count fail closed.
    assert!(matches!(
        parse_and_validate_args(&["--unknown".to_owned()], &[]),
        Err(RunnerError::UnknownFlag { .. })
    ));
    assert!(matches!(
        parse_and_validate_args(&[], &[("EF_BOGUS_KEY".to_owned(), "1".to_owned())]),
        Err(RunnerError::UnknownEnvVar { .. })
    ));
    assert!(matches!(
        parse_and_validate_args(
            &[
                "--desktop-native-window".to_owned(),
                "--wasm-elysianfields".to_owned()
            ],
            &[]
        ),
        Err(RunnerError::ConflictingProfileFlags { .. })
    ));
    let too_many: Vec<String> = (0..=MAX_CLI_ARGS)
        .map(|_| "--flat-clarity".to_owned())
        .collect();
    assert!(matches!(
        parse_and_validate_args(&too_many, &[]),
        Err(RunnerError::TooManyArgs { .. })
    ));

    // Resolution, frame cap, upload budget, skip latency, and player_id bounds fail closed.
    let mut cfg = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopHeadlessSlice);
    cfg.resolution = WindowResolution::new(MIN_WINDOW_WIDTH - 1, MIN_WINDOW_HEIGHT);
    assert!(matches!(
        validate_launch_config(&cfg),
        Err(RunnerError::InvalidResolution { .. })
    ));
    cfg.resolution = WindowResolution::new(MAX_WINDOW_WIDTH + 1, MAX_WINDOW_HEIGHT);
    assert!(matches!(
        validate_launch_config(&cfg),
        Err(RunnerError::InvalidResolution { .. })
    ));

    cfg = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopHeadlessSlice);
    cfg.max_frames = MIN_FRAME_CAP - 1;
    assert!(matches!(
        validate_launch_config(&cfg),
        Err(RunnerError::InvalidFrameCap { .. })
    ));
    cfg.max_frames = MAX_FRAME_CAP + 1;
    assert!(matches!(
        validate_launch_config(&cfg),
        Err(RunnerError::InvalidFrameCap { .. })
    ));

    cfg = LaunchConfig::default_for_profile(LaunchProfileKind::WasmBrowserElysianFields);
    cfg.frame_upload_budget_bytes = RenderBudgetTier::Desktop.max_upload_bytes_per_frame();
    assert!(matches!(
        validate_launch_config(&cfg),
        Err(RunnerError::FrameBudgetExceeded { .. })
    ));

    cfg = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopHeadlessSlice);
    cfg.skip_latency_ms = 1;
    assert!(matches!(
        validate_launch_config(&cfg),
        Err(RunnerError::SkipLatencyViolation { latency_ms: 1 })
    ));
    cfg.skip_latency_ms = 0;
    cfg.player_id = "   ".to_owned();
    assert!(matches!(
        validate_launch_config(&cfg),
        Err(RunnerError::InvalidPlayerId { .. })
    ));
}

#[test]
fn backend_platform_matrix_parity_and_incompatibility_guards() {
    let valid_pairs = [
        (TargetPlatform::Linux, DisplayBackendPreference::X11),
        (TargetPlatform::Linux, DisplayBackendPreference::Wayland),
        (TargetPlatform::MacOs, DisplayBackendPreference::AppKit),
        (TargetPlatform::Windows, DisplayBackendPreference::Win32),
    ];
    for (platform, backend) in valid_pairs {
        let mut cfg = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopNativeWindow);
        cfg.platform = platform;
        cfg.display_backend = backend;
        validate_launch_config(&cfg).expect("matching native platform/backend must pass");
    }

    let mut wasm_ok =
        LaunchConfig::default_for_profile(LaunchProfileKind::WasmBrowserElysianFields);
    wasm_ok.platform = TargetPlatform::WebAssembly;
    wasm_ok.display_backend = DisplayBackendPreference::WebCanvas;
    validate_launch_config(&wasm_ok).expect("wasm canvas must pass");

    let invalid_pairs = [
        (TargetPlatform::Windows, DisplayBackendPreference::X11),
        (TargetPlatform::MacOs, DisplayBackendPreference::Wayland),
        (TargetPlatform::Linux, DisplayBackendPreference::AppKit),
        (TargetPlatform::Linux, DisplayBackendPreference::Win32),
        (TargetPlatform::Linux, DisplayBackendPreference::WebCanvas),
    ];
    for (platform, backend) in invalid_pairs {
        let mut cfg = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopNativeWindow);
        cfg.platform = platform;
        cfg.display_backend = backend;
        assert!(
            matches!(
                validate_launch_config(&cfg),
                Err(RunnerError::IncompatibleConfig { .. })
            ),
            "expected IncompatibleConfig for {platform:?} + {backend:?}"
        );
    }

    // Native window cannot run headless or target WebAssembly.
    let mut native_headless =
        LaunchConfig::default_for_profile(LaunchProfileKind::DesktopNativeWindow);
    native_headless.display_backend = DisplayBackendPreference::Headless;
    assert!(matches!(
        validate_launch_config(&native_headless),
        Err(RunnerError::IncompatibleConfig { .. })
    ));
    native_headless.display_backend = DisplayBackendPreference::Auto;
    native_headless.platform = TargetPlatform::WebAssembly;
    assert!(matches!(
        validate_launch_config(&native_headless),
        Err(RunnerError::IncompatibleConfig { .. })
    ));

    // Non-Wasm profile must not carry a browser subpath.
    let mut desktop_subpath =
        LaunchConfig::default_for_profile(LaunchProfileKind::DesktopHeadlessSlice);
    desktop_subpath.subpath = Some(CANONICAL_WASM_SUBPATH.to_owned());
    assert!(matches!(
        validate_launch_config(&desktop_subpath),
        Err(RunnerError::IncompatibleConfig { .. })
    ));
}

#[test]
fn offline_elysianfields_subpath_checks_block_traversal_and_injection() {
    assert_eq!(
        validate_elysianfields_subpath(CANONICAL_WASM_SUBPATH),
        Ok(CANONICAL_WASM_SUBPATH.to_owned())
    );
    assert_eq!(
        validate_elysianfields_subpath("/elysianfields/"),
        Ok(CANONICAL_WASM_SUBPATH.to_owned())
    );
    assert_eq!(
        validate_elysianfields_subpath("/elysianfields/assets/v1"),
        Ok("/elysianfields/assets/v1".to_owned())
    );

    let rejected = [
        "",
        "elysianfields",
        "/other",
        "/elysianfields-other",
        "/elysianfields/../admin",
        "/elysianfields/./index.html",
        "/elysianfields//double",
        "/elysianfields\\win",
        "/elysianfields?q=1",
        "/elysianfields#frag",
        "/elysianfields/%2e%2e",
        "/elysianfields/bad space",
        "/elysianfields/bad\nline",
    ];
    for path in rejected {
        assert!(
            matches!(
                validate_elysianfields_subpath(path),
                Err(RunnerError::UnsafeSubpath { .. })
            ),
            "expected UnsafeSubpath for {path:?}"
        );
    }
}

#[test]
fn deterministic_startup_state_receipts_and_canvas_step_bounds() {
    for kind in LaunchProfileKind::ALL {
        let cfg = LaunchConfig::default_for_profile(kind);
        let r1 = execute_launch_profile(&cfg).expect("run 1");
        let r2 = execute_launch_profile(&cfg).expect("run 2");
        assert_eq!(r1, r2, "profile {kind:?} must be deterministic");
        assert!(r1.all_checks_passed);
        assert!(r1.platform_matrix_entry_verified);
        assert!(r1.keyboard_parity_ok);
        assert!(r1.instant_skip_ok);
        assert_eq!(r1.skip_latency_ms, 0);
        assert!(r1.streaming_budget.conservation_ok);
        assert!(r1.accesskit_node_count > 0);
    }

    let s1 = run_desktop_wasm_runner_showcase().expect("showcase 1");
    let s2 = run_desktop_wasm_runner_showcase().expect("showcase 2");
    assert_eq!(s1, s2);
    assert_eq!(s1.profiles_exercised, LaunchProfileKind::ALL.len());
    assert!(s1.all_profiles_passed);
    assert!(s1.invalid_flag_rejected);
    assert!(s1.unsafe_subpath_rejected);
    assert!(s1.oversized_resolution_rejected);
    assert!(s1.excessive_frame_budget_rejected);
    assert!(s1.nonzero_skip_rejected);

    // Canvas and frame-step pure integer bounds.
    let desktop = default_desktop_canvas_metrics();
    assert_eq!(desktop.logical_width, DEFAULT_DESKTOP_WIDTH);
    assert_eq!(desktop.logical_height, DEFAULT_DESKTOP_HEIGHT);
    assert_eq!(desktop.dpr_bps, DEFAULT_DPR_SCALE_BPS);
    assert_eq!(
        desktop.pixel_count_u64,
        u64::from(DEFAULT_DESKTOP_WIDTH) * u64::from(DEFAULT_DESKTOP_HEIGHT)
    );
    assert!(clamp_canvas_dim(0) == MIN_CANVAS_DIM);
    assert!(clamp_dpr_scale_bps(0) == MIN_DPR_SCALE_BPS);
    assert!(clamp_frame_step_us(0) == MIN_FRAME_STEP_US);
    assert!(clamp_frame_step_us(u64::MAX) == MAX_FRAME_STEP_US);
    assert!(matches!(
        validate_canvas_and_step_params(0, 720, DEFAULT_DPR_SCALE_BPS, DEFAULT_FRAME_STEP_US),
        Err(RunnerBoundsError::InvalidCanvasDimension { .. })
    ));
    assert!(matches!(
        validate_canvas_and_step_params(1280, 720, 1, DEFAULT_FRAME_STEP_US),
        Err(RunnerBoundsError::DprScaleOutOfRange { .. })
    ));
    assert!(matches!(
        validate_canvas_and_step_params(1280, 720, DEFAULT_DPR_SCALE_BPS, 10),
        Err(RunnerBoundsError::FrameStepOutOfRange { .. })
    ));
}
