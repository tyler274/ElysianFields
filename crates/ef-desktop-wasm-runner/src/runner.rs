#![forbid(unsafe_code)]
//! Deterministic smoke runner executing all five desktop/Wasm launch profiles
//! end-to-end across `ef-playable-shell`, `ef-interactive-duel`, and `ef-live-window-bridge`.

use ef_interactive_duel::{
    InteractiveSession, PlayMode, default_script_for_mode, run_scripted_session_with_seed,
};
use ef_live_window_bridge::{
    AccessKitHudSnapshot, BridgeFrameState, BridgeInputEvent, BridgeInputQueue, BridgeInputRouter,
    BridgeTelemetry, PointerHitboxTable, TargetPlatform, sync_session_to_bridge_frame,
    target_platform_matrix,
};
use ef_playable_shell::{
    PlayableShell, RawGamepadButton, RawKey, RenderBudgetTier, StreamingBudgetCheck, TouchGesture,
};
use serde::{Deserialize, Serialize};

use crate::profile::{DisplayBackendPreference, LaunchConfig, LaunchProfileKind, WindowResolution};
use crate::validation::{RunnerError, parse_and_validate_args, validate_launch_config};

/// Deterministic receipt emitted when executing one launch profile.
#[expect(
    clippy::struct_excessive_bools,
    reason = "launch receipt exposes independent verification booleans for automated gates"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileRunReceipt {
    /// Executed launch profile.
    pub profile: LaunchProfileKind,
    /// Target platform verified against `ef-live-window-bridge::target_platform_matrix`.
    pub platform: TargetPlatform,
    /// Whether `platform` matched an authoritative matrix entry.
    pub platform_matrix_entry_verified: bool,
    /// Active display backend preference.
    pub display_backend: DisplayBackendPreference,
    /// Active streaming budget tier.
    pub render_budget_tier: RenderBudgetTier,
    /// Configured per-frame streaming byte budget.
    pub frame_upload_budget_bytes: u64,
    /// Verified streaming upload budget drain summary.
    pub streaming_budget: StreamingBudgetCheck,
    /// Validated `/elysianfields` subpath (present only on Wasm profile).
    pub subpath: Option<String>,
    /// Active interactive play mode.
    pub play_mode: PlayMode,
    /// Number of Bevy `App::update()` frames executed.
    pub frames_executed: u64,
    /// Deterministic `InteractiveSession` state digest.
    pub session_digest: u64,
    /// Verified `SaveProfileV1` FNV-1a 64-bit checksum.
    pub save_checksum_fnv1a64: u64,
    /// Active AccessKit HUD focus node ID.
    pub accesskit_focus_node_id: u64,
    /// Total AccessKit HUD nodes materialized.
    pub accesskit_node_count: usize,
    /// Maximum observed instant skip latency (`0` required).
    pub skip_latency_ms: u64,
    /// Keyboard-only reachability parity result.
    pub keyboard_parity_ok: bool,
    /// Cross-device `0 ms` instant skip guarantee result.
    pub instant_skip_ok: bool,
    /// Total emitted audio/stage/narrative cues from the duel session.
    pub emitted_cues_count: usize,
    /// `true` iff every check for this profile passed.
    pub all_checks_passed: bool,
    /// Deterministic FNV-1a 64-bit digest over this receipt.
    pub receipt_digest: u64,
}

/// Consolidated verification report covering all five launch profiles and fail-closed probes.
#[expect(
    clippy::struct_excessive_bools,
    reason = "showcase report exposes independent fail-closed check booleans"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopWasmRunnerReport {
    /// Total canonical profiles executed (`5`).
    pub profiles_exercised: usize,
    /// Per-profile deterministic execution receipts.
    pub receipts: Vec<ProfileRunReceipt>,
    /// Whether an unknown CLI flag failed closed.
    pub invalid_flag_rejected: bool,
    /// Whether a traversal/external subpath outside `/elysianfields` failed closed.
    pub unsafe_subpath_rejected: bool,
    /// Whether an out-of-bounds resolution failed closed.
    pub oversized_resolution_rejected: bool,
    /// Whether an excessive per-frame upload budget failed closed.
    pub excessive_frame_budget_rejected: bool,
    /// Whether a non-zero instant skip latency failed closed.
    pub nonzero_skip_rejected: bool,
    /// `true` iff all five profiles and every fail-closed probe passed.
    pub all_profiles_passed: bool,
    /// Deterministic FNV-1a 64-bit digest covering the full report.
    pub report_digest: u64,
}

/// Validates and executes a single [`LaunchConfig`] across `ef-playable-shell`,
/// `ef-interactive-duel`, and `ef-live-window-bridge`.
pub fn execute_launch_profile(config: &LaunchConfig) -> Result<ProfileRunReceipt, RunnerError> {
    validate_launch_config(config)?;

    let matrix = target_platform_matrix();
    let matrix_entry = matrix
        .iter()
        .find(|entry| entry.platform == config.platform);
    let platform_matrix_entry_verified = matrix_entry.is_some();

    let tier = config.profile.render_budget_tier();
    let mut shell = PlayableShell::new(config.player_id.clone(), tier)?;
    shell.profile.color_vision = config.color_vision;
    shell.profile.audio_prefs.distribution_mode = config.audio_mode;
    shell.flat_tactical_clarity = config.flat_tactical_clarity;
    let save_checksum_fnv1a64 = shell.save_store.save_atomic(&mut shell.profile)?;

    // Deterministic 5 MiB burst proves desktop (4 MiB) and Wasm (1.5 MiB) hard caps.
    let burst_tiles = [512 * 1024_u64; 10];
    let streaming_budget = shell.check_streaming_budget(&burst_tiles)?;

    let script = if config.script_actions.is_empty() {
        default_script_for_mode(config.play_mode)
    } else {
        config.script_actions.clone()
    };

    let duel_report = run_scripted_session_with_seed(config.play_mode, config.seed, &script)
        .map_err(|err| RunnerError::Duel(err.to_string()))?;

    let mut session = InteractiveSession::new(config.play_mode, config.seed)
        .map_err(|err| RunnerError::Duel(err.to_string()))?;
    if let Some(first_action) = script.first() {
        let _outcome = session
            .apply_action(&first_action.action_id)
            .map_err(|err| RunnerError::Duel(err.to_string()))?;
    }

    let mut app = ef_live_window_bridge::build_headless_window_bridge_app();
    {
        let mut frame = app.world_mut().resource_mut::<BridgeFrameState>();
        frame.flags.flat_tactical_clarity = config.flat_tactical_clarity;
        frame.flags.cutscene_active = true;
        sync_session_to_bridge_frame(&session, &mut frame);
        let action_count = frame.legal_actions.len();
        *app.world_mut().resource_mut::<PointerHitboxTable>() =
            PointerHitboxTable::stacked_defaults(action_count);
    }

    let frame_count = config.max_frames.clamp(1, 6);
    for tick in 0..frame_count {
        if tick == 0 {
            let skip_event = match config.profile {
                LaunchProfileKind::WasmBrowserElysianFields => {
                    BridgeInputEvent::Touch(TouchGesture::DoubleTapSkip)
                }
                LaunchProfileKind::DesktopNativeWindow => {
                    BridgeInputEvent::Gamepad(RawGamepadButton::West)
                }
                LaunchProfileKind::DesktopHeadlessSlice
                | LaunchProfileKind::DesktopRenderOffscreen
                | LaunchProfileKind::PlayModeScripted => BridgeInputEvent::Keyboard(RawKey::KeyS),
            };
            app.world_mut()
                .resource_mut::<BridgeInputQueue>()
                .push(skip_event);
        }
        app.update();
    }

    let world = app.world();
    let telemetry = world.resource::<BridgeTelemetry>();
    let snapshot = world.resource::<AccessKitHudSnapshot>();
    let router = world.resource::<BridgeInputRouter>();

    let keyboard_parity_ok = router
        .shell_router
        .audit_keyboard_only_parity()
        .all_interactions_keyboard_reachable;
    let instant_skip_ok = router
        .shell_router
        .audit_instant_skip_guarantee()
        .zero_ms_skip_guaranteed
        && telemetry.max_skip_latency_ms == 0
        && telemetry.skip_latency_violations == 0
        && telemetry.instant_skip_count >= 1;

    let budget_ok = streaming_budget.conservation_ok
        && streaming_budget.uploaded_bytes <= tier.max_upload_bytes_per_frame()
        && config.frame_upload_budget_bytes >= 1
        && config.frame_upload_budget_bytes <= tier.max_upload_bytes_per_frame();

    let all_checks_passed = platform_matrix_entry_verified
        && budget_ok
        && keyboard_parity_ok
        && instant_skip_ok
        && duel_report.session_complete
        && telemetry.bridge_ticks == u64::from(frame_count)
        && snapshot.summary.total_nodes > 0;

    let receipt_digest = compute_receipt_digest(
        config,
        duel_report.state_digest,
        save_checksum_fnv1a64,
        snapshot.summary.focus_node_id,
        telemetry.bridge_ticks,
        all_checks_passed,
    );

    Ok(ProfileRunReceipt {
        profile: config.profile,
        platform: config.platform,
        platform_matrix_entry_verified,
        display_backend: config.display_backend,
        render_budget_tier: tier,
        frame_upload_budget_bytes: config.frame_upload_budget_bytes,
        streaming_budget,
        subpath: config.subpath.clone(),
        play_mode: config.play_mode,
        frames_executed: telemetry.bridge_ticks,
        session_digest: duel_report.state_digest,
        save_checksum_fnv1a64,
        accesskit_focus_node_id: snapshot.summary.focus_node_id,
        accesskit_node_count: snapshot.summary.total_nodes,
        skip_latency_ms: telemetry.max_skip_latency_ms,
        keyboard_parity_ok,
        instant_skip_ok,
        emitted_cues_count: duel_report.emitted_cues.len(),
        all_checks_passed,
        receipt_digest,
    })
}

/// Runs all five canonical launch profiles end-to-end plus five fail-closed validation probes.
pub fn run_desktop_wasm_runner_showcase() -> Result<DesktopWasmRunnerReport, RunnerError> {
    let mut receipts = Vec::with_capacity(LaunchProfileKind::ALL.len());
    for kind in LaunchProfileKind::ALL {
        let cfg = LaunchConfig::default_for_profile(kind);
        receipts.push(execute_launch_profile(&cfg)?);
    }

    let invalid_flag_rejected = matches!(
        parse_and_validate_args(&["--totally-invalid-flag".to_owned()], &[]),
        Err(RunnerError::UnknownFlag { .. })
    );
    let unsafe_subpath_rejected = matches!(
        parse_and_validate_args(
            &[
                "--wasm-elysianfields".to_owned(),
                "--subpath".to_owned(),
                "/elysianfields/../admin".to_owned(),
            ],
            &[],
        ),
        Err(RunnerError::UnsafeSubpath { .. })
    );
    let mut bad_res = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopNativeWindow);
    bad_res.resolution = WindowResolution::new(99_999, 99_999);
    let oversized_resolution_rejected = matches!(
        validate_launch_config(&bad_res),
        Err(RunnerError::InvalidResolution { .. })
    );
    let mut bad_budget =
        LaunchConfig::default_for_profile(LaunchProfileKind::WasmBrowserElysianFields);
    bad_budget.frame_upload_budget_bytes = RenderBudgetTier::Desktop.max_upload_bytes_per_frame();
    let excessive_frame_budget_rejected = matches!(
        validate_launch_config(&bad_budget),
        Err(RunnerError::FrameBudgetExceeded { .. })
    );
    let mut bad_skip = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopHeadlessSlice);
    bad_skip.skip_latency_ms = 250;
    let nonzero_skip_rejected = matches!(
        validate_launch_config(&bad_skip),
        Err(RunnerError::SkipLatencyViolation { latency_ms: 250 })
    );

    let all_profiles_passed = receipts.len() == LaunchProfileKind::ALL.len()
        && receipts.iter().all(|r| r.all_checks_passed)
        && invalid_flag_rejected
        && unsafe_subpath_rejected
        && oversized_resolution_rejected
        && excessive_frame_budget_rejected
        && nonzero_skip_rejected;

    let mut report_digest = ef_core::digest::FNV1A_OFFSET_BASIS_64;
    for r in &receipts {
        report_digest =
            ef_core::digest::fnv1a_64_update(report_digest, &r.receipt_digest.to_le_bytes());
    }
    report_digest =
        ef_core::digest::fnv1a_64_update(report_digest, &[u8::from(all_profiles_passed)]);

    Ok(DesktopWasmRunnerReport {
        profiles_exercised: receipts.len(),
        receipts,
        invalid_flag_rejected,
        unsafe_subpath_rejected,
        oversized_resolution_rejected,
        excessive_frame_budget_rejected,
        nonzero_skip_rejected,
        all_profiles_passed,
        report_digest,
    })
}

/// Serializes [`run_desktop_wasm_runner_showcase`] as pretty-printed JSON.
pub fn run_desktop_wasm_runner_showcase_json() -> Result<String, RunnerError> {
    let report = run_desktop_wasm_runner_showcase()?;
    serde_json::to_string_pretty(&report).map_err(|err| RunnerError::Serialization(err.to_string()))
}

fn compute_receipt_digest(
    config: &LaunchConfig,
    session_digest: u64,
    save_checksum: u64,
    focus_node_id: u64,
    frames: u64,
    all_passed: bool,
) -> u64 {
    let mut hash = ef_core::digest::FNV1A_OFFSET_BASIS_64;
    hash = ef_core::digest::fnv1a_64_update(hash, config.profile.slug().as_bytes());
    hash = ef_core::digest::fnv1a_64_update(hash, config.play_mode.slug().as_bytes());
    hash = ef_core::digest::fnv1a_64_update(hash, &config.seed.to_le_bytes());
    hash = ef_core::digest::fnv1a_64_update(hash, &config.resolution.width.to_le_bytes());
    hash = ef_core::digest::fnv1a_64_update(hash, &config.resolution.height.to_le_bytes());
    hash = ef_core::digest::fnv1a_64_update(hash, &session_digest.to_le_bytes());
    hash = ef_core::digest::fnv1a_64_update(hash, &save_checksum.to_le_bytes());
    hash = ef_core::digest::fnv1a_64_update(hash, &focus_node_id.to_le_bytes());
    hash = ef_core::digest::fnv1a_64_update(hash, &frames.to_le_bytes());
    ef_core::digest::fnv1a_64_update(hash, &[u8::from(all_passed)])
}
