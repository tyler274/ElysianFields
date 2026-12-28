#![forbid(unsafe_code)]
//! Live Bevy `0.20.1` interactive window bridge mounting
//! [`Tabletop3dRuntimePlugin`], [`EfRendererPlugin`], AccessKit `0.24.1` HUD tree
//! snapshots, unified cross-device input routing (`0 ms` instant tactical skip),
//! and the 4-target deployment platform matrix.

pub mod a11y;
pub mod dto;
pub mod event_queue_and_resize_bounds;
pub mod input;
pub mod platform;
pub mod plugin;
pub mod session_adapter;

use ef_bevy_renderer::DoubleBufferedExtractor;
use ef_playable_shell::{
    AssistAction, ColorVisionPreference, RawGamepadButton, RawKey, ShellError, TouchGesture,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use a11y::{
    AccessKitHudNodeSummary, AccessKitHudSnapshot, AccessKitHudSummary, HUD_ACTION_NODE_BASE,
    HUD_LIST_NODE_ID, HUD_ROOT_NODE_ID, HUD_SKIP_NODE_ID, HUD_STATUS_NODE_ID, HUD_WCAG_NODE_ID,
    WcagContrastProfileSpec, action_node_id, build_accesskit_hud_snapshot,
};
pub use dto::{
    BridgeActionIntent, BridgeFrameState, BridgeHudFlags, BridgeInputEvent, BridgeInputQueue,
    BridgeIntentQueue, BridgeLegalAction, BridgeMode, BridgePointerEvent, BridgeTelemetry,
    DEFAULT_MAX_RETAINED_INTENTS, PointerActionHitbox, PointerButtonKind, PointerHitboxTable,
};
pub use event_queue_and_resize_bounds::{
    DEFAULT_DPI_SCALE_BPS, DEFAULT_EVENT_QUEUE_CAPACITY, DEFAULT_WINDOW_HEIGHT_PX,
    DEFAULT_WINDOW_WIDTH_PX, DPI_SCALE_BPS_BASE, EventQueueAdmission,
    LIVE_WINDOW_BOUNDS_KANI_HARNESS_COUNT, MAX_DPI_SCALE_BPS, MAX_EVENT_QUEUE_CAPACITY,
    MAX_WINDOW_DIMENSION_PX, MIN_DPI_SCALE_BPS, MIN_EVENT_QUEUE_CAPACITY, MIN_WINDOW_DIMENSION_PX,
    WindowBridgeBoundsError, WindowResizeBounds, admit_events_bounded_pure,
    clamp_dpi_scale_bps_pure, clamp_event_queue_capacity_pure, clamp_window_dimension_pure,
    clamp_window_resize_pure, scaled_pixel_dimension_pure, validate_event_queue_capacity,
    validate_window_resize,
};
pub use input::BridgeInputRouter;
pub use platform::{
    PlatformSupportEntry, TargetPlatform, current_platform_hint, target_platform_matrix,
};
pub use plugin::{
    LiveWindowBridgeConfig, LiveWindowBridgePlugin, build_headless_window_bridge_app,
    drain_bridge_inputs, rebuild_accesskit_hud_snapshot, sync_bridge_clarity_to_tabletop,
    update_bridge_telemetry,
};
pub use session_adapter::{
    bridge_frame_from_session, bridge_legal_action_from_duel, bridge_mode_from_play_mode,
    classify_action_category, play_mode_from_bridge_mode, sync_session_to_bridge_frame,
};

/// Typed errors emitted by the live window bridge.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BridgeError {
    /// Upstream `ef-playable-shell` routing or validation failure.
    #[error("shell input error: {0}")]
    Shell(String),
    /// Instant skip violated the non-negotiable `0 ms` contract.
    #[error("instant skip violated 0ms contract (latency_ms={latency_ms})")]
    SkipLatencyViolation {
        /// Rejected non-zero latency.
        latency_ms: u64,
    },
    /// JSON serialization error when emitting showcase reports.
    #[error("serialization error: {0}")]
    Serialization(String),
}

impl From<ShellError> for BridgeError {
    fn from(err: ShellError) -> Self {
        Self::Shell(err.to_string())
    }
}

/// Consolidated deterministic report returned by [`run_live_window_bridge_showcase`].
#[expect(
    clippy::struct_excessive_bools,
    reason = "showcase report exposes independent verification booleans"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowBridgeReport {
    /// Total Bevy `App::update()` frames executed during the showcase loop.
    pub frames_executed: u64,
    /// Active play mode exercised in the final frame.
    pub active_mode: BridgeMode,
    /// Cumulative input events processed across keyboard, gamepad, pointer, touch, and assist.
    pub inputs_processed: u64,
    /// Cumulative typed [`BridgeActionIntent`] messages emitted.
    pub intents_emitted: u64,
    /// Distinct device families exercised (`keyboard`, `gamepad`, `pointer`, `touch`, `assist`).
    pub exercised_devices: Vec<String>,
    /// Final AccessKit `0.24.1` HUD tree snapshot summary.
    pub accesskit_summary: AccessKitHudSummary,
    /// Total AccessKit tree snapshot rebuilds performed.
    pub a11y_rebuilds: u64,
    /// Total `0 ms` instant tactical skips verified.
    pub instant_skip_count: u64,
    /// Maximum observed instant skip blocking latency in milliseconds (`0` required).
    pub max_skip_latency_ms: u64,
    /// Keyboard-only reachability parity verified by `ef-playable-shell`.
    pub keyboard_parity_ok: bool,
    /// All-device `0 ms` instant skip guarantee verified by `ef-playable-shell`.
    pub instant_skip_guarantee_ok: bool,
    /// Whether `ef-bevy-table-3d` [`Tabletop3dRuntimePlugin`](ef_bevy_table_3d::Tabletop3dRuntimePlugin) was mounted.
    pub tabletop_plugin_mounted: bool,
    /// Whether `ef-bevy-renderer` [`EfRendererPlugin`](ef_bevy_renderer::EfRendererPlugin) was mounted.
    pub renderer_plugin_mounted: bool,
    /// Total double-buffer swaps observed in `ef-bevy-renderer`.
    pub renderer_swaps: u64,
    /// Whether the double-buffered extractor exhibited zero capacity growth.
    pub renderer_zero_capacity_growth: bool,
    /// Active WCAG color-vision profile at end of showcase.
    pub final_color_vision: ColorVisionPreference,
    /// Complete 4-target deployment matrix.
    pub platform_matrix: Vec<PlatformSupportEntry>,
    /// `true` iff every bridge invariant passed.
    pub all_checks_passed: bool,
    /// Deterministic FNV-1a 64-bit digest covering the showcase report.
    pub report_digest: u64,
}

/// Runs a deterministic multi-frame headless Bevy `0.20.1` `App` showcase exercising
/// keyboard, gamepad, pointer, touch, assistive WCAG input, AccessKit focus tracking,
/// `0 ms` instant tactical skip, `Tabletop3dRuntimePlugin`, and `EfRendererPlugin`.
#[must_use]
pub fn run_live_window_bridge_showcase() -> WindowBridgeReport {
    let mut app = build_headless_window_bridge_app();

    // Frame 0: initial boot, AccessKit snapshot build, baseline state.
    app.update();

    // Frame 1: keyboard navigation + clarity toggle + color-vision cycle.
    {
        let mut q = app.world_mut().resource_mut::<BridgeInputQueue>();
        q.push(BridgeInputEvent::Keyboard(RawKey::ArrowDown));
        q.push(BridgeInputEvent::Keyboard(RawKey::Tab));
        q.push(BridgeInputEvent::Keyboard(RawKey::KeyC));
    }
    app.update();

    // Frame 2: gamepad navigation + cutscene active -> West instant 0 ms skip.
    {
        let mut frame = app.world_mut().resource_mut::<BridgeFrameState>();
        frame.flags.cutscene_active = true;
        frame.mark_dirty();
    }
    {
        let mut q = app.world_mut().resource_mut::<BridgeInputQueue>();
        q.push(BridgeInputEvent::Gamepad(RawGamepadButton::DpadDown));
        q.push(BridgeInputEvent::Gamepad(RawGamepadButton::West));
    }
    app.update();

    // Frame 3: pointer hover + click on hitbox 0 + scroll wheel zoom.
    {
        let mut q = app.world_mut().resource_mut::<BridgeInputQueue>();
        q.push(BridgeInputEvent::Pointer(BridgePointerEvent::Move {
            x: 120.0,
            y: 120.0,
        }));
        q.push(BridgeInputEvent::Pointer(BridgePointerEvent::Click {
            x: 120.0,
            y: 120.0,
            button: PointerButtonKind::Primary,
        }));
        q.push(BridgeInputEvent::Pointer(BridgePointerEvent::Wheel {
            delta_y: 2.0,
        }));
    }
    app.update();

    // Frame 4: touch double-tap instant 0 ms skip + assist high-contrast cycle + AccessKit focus.
    {
        let mut frame = app.world_mut().resource_mut::<BridgeFrameState>();
        frame.flags.cutscene_active = true;
        frame.turn = 2;
        frame.phase_label = "Declare Attackers".to_owned();
        frame.mark_dirty();
    }
    {
        let mut q = app.world_mut().resource_mut::<BridgeInputQueue>();
        q.push(BridgeInputEvent::Touch(TouchGesture::DoubleTapSkip));
        q.push(BridgeInputEvent::Assist(AssistAction::HighContrastCycle));
        q.push(BridgeInputEvent::FocusAction { action_index: 1 });
    }
    app.update();

    // Frame 5: mode switch to Commander + keyboard confirm.
    {
        let mut q = app.world_mut().resource_mut::<BridgeInputQueue>();
        q.push(BridgeInputEvent::Keyboard(RawKey::Digit3));
        q.push(BridgeInputEvent::Keyboard(RawKey::Enter));
    }
    app.update();

    let world = app.world();
    let frame = world.resource::<BridgeFrameState>();
    let telemetry = world.resource::<BridgeTelemetry>();
    let snapshot = world.resource::<AccessKitHudSnapshot>();
    let router = world.resource::<BridgeInputRouter>();
    let extractor = world.resource::<DoubleBufferedExtractor>();

    let kb_audit = router.shell_router.audit_keyboard_only_parity();
    let skip_audit = router.shell_router.audit_instant_skip_guarantee();
    let tabletop_plugin_mounted =
        app.is_plugin_added::<ef_bevy_table_3d::Tabletop3dRuntimePlugin>();
    let renderer_plugin_mounted = app.is_plugin_added::<ef_bevy_renderer::EfRendererPlugin>();
    let renderer_swaps = extractor.swap_count();
    let renderer_zero_capacity_growth = extractor.has_zero_capacity_growth();
    let platform_matrix = target_platform_matrix();

    let exercised_devices = vec![
        "keyboard".to_owned(),
        "gamepad".to_owned(),
        "pointer".to_owned(),
        "touch".to_owned(),
        "assist_wcag".to_owned(),
    ];

    let all_checks_passed = tabletop_plugin_mounted
        && renderer_plugin_mounted
        && renderer_swaps >= 6
        && renderer_zero_capacity_growth
        && telemetry.bridge_ticks == 6
        && telemetry.inputs_processed == 13
        && telemetry.intents_emitted == 13
        && telemetry.instant_skip_count == 2
        && telemetry.max_skip_latency_ms == 0
        && telemetry.skip_latency_violations == 0
        && kb_audit.all_interactions_keyboard_reachable
        && skip_audit.zero_ms_skip_guaranteed
        && snapshot.summary.focus_node_id == action_node_id(1).0
        && platform_matrix.len() == 4
        && frame.mode == BridgeMode::Commander;

    let report_digest = compute_report_digest(
        telemetry.bridge_ticks,
        telemetry.inputs_processed,
        telemetry.intents_emitted,
        telemetry.instant_skip_count,
        snapshot.summary.focus_node_id,
        renderer_swaps,
        all_checks_passed,
    );

    WindowBridgeReport {
        frames_executed: telemetry.bridge_ticks,
        active_mode: frame.mode,
        inputs_processed: telemetry.inputs_processed,
        intents_emitted: telemetry.intents_emitted,
        exercised_devices,
        accesskit_summary: snapshot.summary.clone(),
        a11y_rebuilds: telemetry.a11y_rebuilds,
        instant_skip_count: telemetry.instant_skip_count,
        max_skip_latency_ms: telemetry.max_skip_latency_ms,
        keyboard_parity_ok: kb_audit.all_interactions_keyboard_reachable,
        instant_skip_guarantee_ok: skip_audit.zero_ms_skip_guaranteed,
        tabletop_plugin_mounted,
        renderer_plugin_mounted,
        renderer_swaps,
        renderer_zero_capacity_growth,
        final_color_vision: frame.color_vision,
        platform_matrix,
        all_checks_passed,
        report_digest,
    }
}

/// Serializes [`run_live_window_bridge_showcase`] as pretty-printed JSON.
pub fn run_live_window_bridge_showcase_json() -> Result<String, BridgeError> {
    let report = run_live_window_bridge_showcase();
    serde_json::to_string_pretty(&report).map_err(|err| BridgeError::Serialization(err.to_string()))
}

fn compute_report_digest(
    frames: u64,
    inputs: u64,
    intents: u64,
    skips: u64,
    focus_node_id: u64,
    renderer_swaps: u64,
    all_passed: bool,
) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3_u64);
        }
    };
    mix(&mut hash, &frames.to_le_bytes());
    mix(&mut hash, &inputs.to_le_bytes());
    mix(&mut hash, &intents.to_le_bytes());
    mix(&mut hash, &skips.to_le_bytes());
    mix(&mut hash, &focus_node_id.to_le_bytes());
    mix(&mut hash, &renderer_swaps.to_le_bytes());
    mix(&mut hash, &[u8::from(all_passed)]);
    hash
}
