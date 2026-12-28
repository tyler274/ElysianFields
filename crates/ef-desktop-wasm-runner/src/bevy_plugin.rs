//! Opt-in Bevy `0.20.1` plugin exposing cross-platform runner configuration, lifecycle
//! `States`, and validated viewport synchronization over `bevy_state` + `bevy_window`.
//!
//! Pure `#![forbid(unsafe_code)]` with zero OS-specific dependencies so both native
//! desktop targets and `wasm32-unknown-unknown` (`/elysianfields`) compile cleanly.

use bevy::app::{App, Plugin, Update};
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Query, ResMut};
use bevy::state::app::{AppExtStates, StatesPlugin};
use bevy::state::state::{NextState, States};
use bevy::window::{
    PrimaryWindow, Window, WindowResizeConstraints, WindowResized,
    WindowResolution as BevyWindowResolution,
};
use ef_live_window_bridge::TargetPlatform;
use ef_playable_shell::RenderBudgetTier;

use crate::profile::{
    DisplayBackendPreference, LaunchConfig, LaunchProfileKind, MAX_WINDOW_HEIGHT, MAX_WINDOW_WIDTH,
    MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH, WindowResolution,
};
use crate::runner::ProfileRunReceipt;
use crate::validation::validate_launch_config;

/// Lifecycle state machine managed via `bevy_state` for unified desktop/Wasm launches.
#[derive(States, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum RunnerLifecycleState {
    /// Initial state prior to launch configuration validation.
    #[default]
    Bootstrapping,
    /// Configuration validation in flight.
    Validating,
    /// Configuration validated and viewport initialized.
    Ready,
    /// Active frame loop running under validated budget caps.
    Running,
    /// Fail-closed error state when configuration validation failed.
    Error,
}

/// Ordered [`Update`] stages registered by [`DesktopWasmRunnerBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RunnerSystemSet {
    /// Validate and apply configuration and lifecycle transition commands.
    ApplyConfig,
    /// Synchronize `bevy_window` resize events and primary window descriptors.
    SyncViewport,
}

/// Synchronized viewport and streaming-budget projection derived from [`LaunchConfig`].
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct RunnerViewportState {
    /// Current clamped logical resolution.
    pub resolution: WindowResolution,
    /// Logical aspect ratio (`width / height`).
    pub aspect_ratio: f32,
    /// Active target platform.
    pub platform: TargetPlatform,
    /// Active display backend preference.
    pub display_backend: DisplayBackendPreference,
    /// Active streaming budget tier (`Desktop` vs `MobileWebGpu`).
    pub render_budget_tier: RenderBudgetTier,
    /// Active per-frame upload cap in bytes.
    pub frame_upload_budget_bytes: u64,
    /// Optional validated `/elysianfields` subpath.
    pub subpath: Option<String>,
    /// Whether `fit_canvas_to_parent` should be active for browser Wasm embeds.
    pub fit_canvas_to_parent: bool,
    /// Count of `WindowResized` events applied.
    pub resize_events_applied: u64,
}

impl RunnerViewportState {
    /// Derives a synchronized viewport state directly from a [`LaunchConfig`].
    #[must_use]
    pub fn from_config(config: &LaunchConfig) -> Self {
        let h = config.resolution.height.max(1) as f32;
        Self {
            resolution: config.resolution,
            aspect_ratio: config.resolution.width as f32 / h,
            platform: config.platform,
            display_backend: config.display_backend,
            render_budget_tier: config.profile.render_budget_tier(),
            frame_upload_budget_bytes: config.frame_upload_budget_bytes,
            subpath: config.subpath.clone(),
            fit_canvas_to_parent: config.profile == LaunchProfileKind::WasmBrowserElysianFields,
            resize_events_applied: 0,
        }
    }
}

/// Canonical ECS resource owning the active validated [`LaunchConfig`] and counters.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct DesktopWasmRunnerResource {
    /// Active validated launch configuration.
    pub config: LaunchConfig,
    /// Most recent validation error when a command failed closed.
    pub last_error: Option<String>,
    /// Optional last smoke-runner receipt attached by the host.
    pub last_receipt: Option<ProfileRunReceipt>,
    /// Total `Update` frames observed by the plugin.
    pub frames_ticked: u64,
    /// Monotonic counter incremented each time a new valid configuration is applied.
    pub config_revision: u64,
}

impl DesktopWasmRunnerResource {
    /// Constructs a runner resource initialized from `config`.
    #[must_use]
    pub const fn new(config: LaunchConfig) -> Self {
        Self {
            config,
            last_error: None,
            last_receipt: None,
            frames_ticked: 0,
            config_revision: 1,
        }
    }
}

/// Requests validating and applying a new [`LaunchConfig`] at runtime.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct RunnerApplyConfigCommand {
    /// Candidate configuration validated fail-closed via [`validate_launch_config`].
    pub config: LaunchConfig,
}

/// Requests transitioning [`RunnerLifecycleState`] explicitly.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunnerTransitionCommand {
    /// Target lifecycle state.
    pub target: RunnerLifecycleState,
}

/// Builds a Bevy `0.20.1` [`Window`] descriptor aligned with `config` bounds and platform hints.
#[must_use]
pub fn primary_window_descriptor(config: &LaunchConfig) -> Window {
    Window {
        title: format!("Elysian Fields ({})", config.profile.label()),
        resolution: BevyWindowResolution::new(config.resolution.width, config.resolution.height),
        resize_constraints: WindowResizeConstraints {
            min_width: MIN_WINDOW_WIDTH as f32,
            min_height: MIN_WINDOW_HEIGHT as f32,
            max_width: MAX_WINDOW_WIDTH as f32,
            max_height: MAX_WINDOW_HEIGHT as f32,
        },
        fit_canvas_to_parent: config.profile == LaunchProfileKind::WasmBrowserElysianFields,
        ..Default::default()
    }
}

/// Opt-in Bevy `0.20.1` plugin exposing cross-platform runner config, `bevy_state` lifecycle,
/// and `bevy_window` viewport synchronization for desktop and `wasm32` targets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopWasmRunnerBevyPlugin {
    /// Initial launch configuration validated during [`Plugin::build`].
    pub initial_config: LaunchConfig,
}

impl Default for DesktopWasmRunnerBevyPlugin {
    fn default() -> Self {
        #[cfg(target_arch = "wasm32")]
        let profile = LaunchProfileKind::WasmBrowserElysianFields;
        #[cfg(not(target_arch = "wasm32"))]
        let profile = LaunchProfileKind::DesktopHeadlessSlice;
        Self {
            initial_config: LaunchConfig::default_for_profile(profile),
        }
    }
}

impl DesktopWasmRunnerBevyPlugin {
    /// Constructs a plugin configured from an explicit [`LaunchConfig`].
    #[must_use]
    pub const fn with_config(initial_config: LaunchConfig) -> Self {
        Self { initial_config }
    }
}

impl Plugin for DesktopWasmRunnerBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<StatesPlugin>() {
            app.add_plugins(StatesPlugin);
        }

        let initial_validation = validate_launch_config(&self.initial_config);
        let initial_state = if initial_validation.is_ok() {
            RunnerLifecycleState::Ready
        } else {
            RunnerLifecycleState::Error
        };

        let mut runner_res = DesktopWasmRunnerResource::new(self.initial_config.clone());
        if let Err(err) = initial_validation {
            runner_res.last_error = Some(err.to_string());
        }

        app.insert_state(initial_state);
        if !app.world().contains_resource::<DesktopWasmRunnerResource>() {
            app.insert_resource(runner_res);
        }
        if !app.world().contains_resource::<RunnerViewportState>() {
            app.insert_resource(RunnerViewportState::from_config(&self.initial_config));
        }

        app.add_message::<RunnerApplyConfigCommand>()
            .add_message::<RunnerTransitionCommand>()
            .add_message::<WindowResized>()
            .configure_sets(
                Update,
                RunnerSystemSet::ApplyConfig.before(RunnerSystemSet::SyncViewport),
            )
            .add_systems(
                Update,
                (apply_config_commands, apply_transition_commands)
                    .chain()
                    .in_set(RunnerSystemSet::ApplyConfig),
            )
            .add_systems(
                Update,
                sync_viewport_and_tick.in_set(RunnerSystemSet::SyncViewport),
            );
    }
}

fn apply_config_commands(
    mut commands: MessageReader<RunnerApplyConfigCommand>,
    mut runner: ResMut<DesktopWasmRunnerResource>,
    mut viewport: ResMut<RunnerViewportState>,
    mut next_state: ResMut<NextState<RunnerLifecycleState>>,
    mut primary_window: Query<&mut Window, With<PrimaryWindow>>,
) {
    for cmd in commands.read() {
        match validate_launch_config(&cmd.config) {
            Ok(()) => {
                runner.config = cmd.config.clone();
                runner.last_error = None;
                runner.config_revision = runner.config_revision.saturating_add(1);
                let resize_events = viewport.resize_events_applied;
                *viewport = RunnerViewportState::from_config(&cmd.config);
                viewport.resize_events_applied = resize_events;
                for mut win in &mut primary_window {
                    win.resolution = BevyWindowResolution::new(
                        cmd.config.resolution.width,
                        cmd.config.resolution.height,
                    );
                    win.fit_canvas_to_parent = viewport.fit_canvas_to_parent;
                    win.title = format!("Elysian Fields ({})", cmd.config.profile.label());
                }
                next_state.set(RunnerLifecycleState::Ready);
            }
            Err(err) => {
                runner.last_error = Some(err.to_string());
                next_state.set(RunnerLifecycleState::Error);
            }
        }
    }
}

fn apply_transition_commands(
    mut commands: MessageReader<RunnerTransitionCommand>,
    mut next_state: ResMut<NextState<RunnerLifecycleState>>,
) {
    for cmd in commands.read() {
        next_state.set(cmd.target);
    }
}

fn sync_viewport_and_tick(
    mut runner: ResMut<DesktopWasmRunnerResource>,
    mut viewport: ResMut<RunnerViewportState>,
    mut resized: MessageReader<WindowResized>,
) {
    for ev in resized.read() {
        if !ev.width.is_finite() || !ev.height.is_finite() {
            continue;
        }
        let clamped_w =
            (ev.width.round().max(0.0) as u32).clamp(MIN_WINDOW_WIDTH, MAX_WINDOW_WIDTH);
        let clamped_h =
            (ev.height.round().max(0.0) as u32).clamp(MIN_WINDOW_HEIGHT, MAX_WINDOW_HEIGHT);
        viewport.resolution = WindowResolution::new(clamped_w, clamped_h);
        viewport.aspect_ratio = clamped_w as f32 / clamped_h as f32;
        viewport.resize_events_applied = viewport.resize_events_applied.saturating_add(1);
        runner.config.resolution = viewport.resolution;
    }
    runner.frames_ticked = runner.frames_ticked.saturating_add(1);
}
