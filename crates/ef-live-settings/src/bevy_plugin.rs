//! Optional Bevy `0.20.1` plugin exposing zero-restart live settings, 15-second
//! display revert failsafe, real-time VRAM/FPS estimation, and a split-screen UI model.
//!
//! Headless-safe under `MinimalPlugins` and `wasm32-unknown-unknown`-clean.

use bevy::app::{App, Plugin, Update};
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Res, ResMut};
use bevy::time::Time;
use serde::{Deserialize, Serialize};

use crate::revert_timer::{DEFAULT_REVERT_TIMEOUT_S, DisplayRevertGuard, RevertEvent};
use crate::settings::{GameSettingsV1, GraphicsPreset, SettingChangePlan};
use crate::vram_estimator::{
    BottleneckKind, FpsImpactEstimate, HardwarePreset, HardwareProfile, SettingFpsDelta,
    VramBudgetBreakdown, VramStatus, estimate_fps, estimate_vram, recommend_settings,
};

/// Ordered system sets executed by [`LiveSettingsBevyPlugin`] during `Update`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LiveSettingsSystems {
    /// Consumes queued [`SettingsCommandEvent`] mutations and updates staged/active state.
    HandleInput,
    /// Advances the 15-second [`DisplayRevertGuard`] countdown and auto-reverts on timeout.
    TickRevertTimer,
    /// Recomputes segmented VRAM budget and FPS/bottleneck predictions when state changes.
    RecomputeVramEstimate,
    /// Emits [`SettingsChangedEvent`] notifications and refreshes the split-screen UI model.
    ApplyLiveSettings,
}

/// Right-hand panel tabs supported by [`SplitScreenSettingsUiModel`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SettingsTab {
    /// Presets, textures, shadows, upscaling, ray tracing, fog, hair, and post-FX.
    #[default]
    Graphics,
    /// Resolution, window mode, present mode, render scale, and FPS cap.
    Display,
    /// Listening mode, ray-traced acoustics tier, and mixer bus dB sliders.
    Audio,
    /// Weather wetness shader fidelity and rain/lightning ambience options.
    Weather,
    /// Reduced-motion flash cap, Deaf/HoH audio visualizer, and font scale.
    Accessibility,
    /// Remappable keyboard, mouse, and gamepad bindings summary.
    Keybinds,
    /// HUD layout scale, decklist visibility default, and auto-pass toggles.
    Hud,
}

impl SettingsTab {
    /// Canonical ordered tab list rendered across the right-hand settings panel.
    pub const ALL: [Self; 7] = [
        Self::Graphics,
        Self::Display,
        Self::Audio,
        Self::Weather,
        Self::Accessibility,
        Self::Keybinds,
        Self::Hud,
    ];

    /// Pure-ASCII tab label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Graphics => "Graphics",
            Self::Display => "Display",
            Self::Audio => "Audio",
            Self::Weather => "Weather",
            Self::Accessibility => "Accessibility",
            Self::Keybinds => "Keybinds",
            Self::Hud => "HUD",
        }
    }
}

/// Single color-coded segment inside the live VRAM budget bar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VramBarSegment {
    /// Segment label matching [`VramBudgetBreakdown`] fields.
    pub label: String,
    /// Memory footprint in megabytes.
    pub mb: u64,
    /// Fraction of `available_budget_mb` clamped into `[0.0, 1.0]`.
    pub fraction: f32,
    /// Linear sRGB hint color `[r, g, b]` in `[0.0, 1.0]`.
    pub color_rgb: [f32; 3],
}

/// View model for the persistent segmented VRAM budget meter header.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VramBarView {
    /// Nine ordered segments summing to `total_mb`.
    pub segments: Vec<VramBarSegment>,
    /// Total estimated VRAM consumption (MB).
    pub total_mb: u64,
    /// Available adapter budget after OS reservation (MB).
    pub available_mb: u64,
    /// Signed remaining headroom (`available_mb - total_mb`, negative on overflow).
    pub headroom_mb: i64,
    /// Normalized utilization ratio (`total_mb / max(available_mb, 1)`).
    pub usage_ratio: f32,
    /// Green / Yellow / Red safety zone classification.
    pub status: VramStatus,
}

/// View model for the 15-second display confirmation / revert countdown banner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RevertBannerView {
    /// `true` while awaiting user confirmation for a risky display edit.
    pub visible: bool,
    /// Remaining countdown seconds (`0.0` when hidden).
    pub remaining_s: f32,
    /// Whole seconds rounded upward for compact display (`Keep changes? Reverting in Ns...`).
    pub display_seconds: u32,
    /// Formatted prompt text ready for HUD display.
    pub label: String,
    /// Confirm button label.
    pub keep_action_label: String,
    /// Cancel/revert button label.
    pub revert_action_label: String,
}

/// Left-side live viewport metadata for split-screen before/after comparison.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SplitScreenViewportMeta {
    /// When `true`, renders the split divider comparing active vs preview live.
    pub split_enabled: bool,
    /// Normalized horizontal divider position clamped into `[0.15, 0.85]`.
    pub split_ratio: f32,
    /// Label rendered over the left (confirmed active) half.
    pub left_label: String,
    /// Label rendered over the right (staged preview) half.
    pub right_label: String,
    /// Confirmed baseline settings driving the left half.
    pub active_settings: GameSettingsV1,
    /// Staged preview settings driving the right half.
    pub preview_settings: GameSettingsV1,
}

/// Complete split-screen zero-restart settings UI view model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SplitScreenSettingsUiModel {
    /// Whether the settings overlay is currently open.
    pub open: bool,
    /// Currently selected tab on the right-hand panel.
    pub active_tab: SettingsTab,
    /// Ordered list of all 7 tabs (`Graphics`, `Display`, `Audio`, `Weather`, `Accessibility`, `Keybinds`, `HUD`).
    pub tabs: Vec<SettingsTab>,
    /// Left-hand live split-screen viewport preview metadata.
    pub viewport: SplitScreenViewportMeta,
    /// Persistent segmented VRAM budget bar model.
    pub vram_bar: VramBarView,
    /// Predicted FPS for the staged preview configuration.
    pub estimated_fps: f32,
    /// Signed FPS delta (`staged - active`).
    pub delta_fps: f32,
    /// Predicted CPU frame time in milliseconds.
    pub estimated_cpu_ms: f32,
    /// Predicted GPU frame time in milliseconds.
    pub estimated_gpu_ms: f32,
    /// Active bottleneck category.
    pub bottleneck: BottleneckKind,
    /// Concise badge label for the bottleneck indicator.
    pub bottleneck_badge: String,
    /// Optional warning banner text for `CpuBound` or `VramThrash` states.
    pub warning_banner: Option<String>,
    /// 15-second display revert failsafe countdown banner.
    pub revert_banner: RevertBannerView,
    /// Always `false` for all v1 settings (zero application restarts).
    pub requires_app_restart: bool,
    /// Number of fields differing between staged preview and active live settings.
    pub pending_change_count: usize,
    /// Per-setting hover FPS/VRAM delta tooltips for staged differences.
    pub tooltips: Vec<SettingFpsDelta>,
}

/// Inbound command message consumed by [`handle_settings_input_system`].
#[derive(Message, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SettingsCommandEvent {
    /// Updates the staged preview settings without committing them to active state yet.
    StagePreview(Box<GameSettingsV1>),
    /// Commits staged preview settings immediately (arming `DisplayRevertGuard` if needed).
    ApplyStaged,
    /// Stages and immediately applies a complete candidate configuration.
    ApplyImmediate(Box<GameSettingsV1>),
    /// Applies a named graphics preset to active settings live.
    ApplyPreset(GraphicsPreset),
    /// Runs `recommend_settings` for `target_fps` and applies the result live.
    RecommendForTargetFps(u32),
    /// Confirms a pending risky display change before the 15-second countdown expires.
    ConfirmDisplay,
    /// Cancels a pending display change and immediately restores the previous baseline.
    CancelDisplay,
    /// Switches the active tab in the right-hand settings panel.
    SelectTab(SettingsTab),
    /// Enables or disables the split-screen before/after divider.
    SetSplitCompareEnabled(bool),
    /// Moves the split-screen divider ratio (clamped to `[0.15, 0.85]`).
    SetSplitRatio(f32),
    /// Opens or closes the settings overlay.
    SetOverlayOpen(bool),
    /// Resets active and staged settings back to `GameSettingsV1::default()` live.
    ResetDefaults,
}

/// Outbound Bevy `0.20.1` message emitted whenever live settings change, confirm, or revert.
#[derive(Message, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsChangedEvent {
    /// Newly active live settings snapshot.
    pub active: GameSettingsV1,
    /// Per-field live application plans describing how each change takes effect.
    pub plans: Vec<SettingChangePlan>,
    /// Guaranteed `false`: no full process restart is required.
    pub requires_app_restart: bool,
    /// `true` when emitted due to a display revert (timeout or cancel).
    pub reverted: bool,
    /// `true` when emitted due to explicit display confirmation.
    pub confirmed: bool,
    /// Latest segmented VRAM budget breakdown for `active`.
    pub vram: VramBudgetBreakdown,
    /// Latest predicted FPS and bottleneck summary for `active`.
    pub fps: FpsImpactEstimate,
}

/// Primary Bevy resource holding active/staged settings, revert timer, estimates, and UI state.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct LiveSettingsRes {
    /// Confirmed/currently active live settings.
    pub active: GameSettingsV1,
    /// Staged preview settings rendered on the right half of the split-screen viewport.
    pub staged: GameSettingsV1,
    /// Hardware adapter profile driving VRAM and FPS estimation.
    pub hardware: HardwareProfile,
    /// 15-second failsafe timer protecting risky display changes.
    pub revert_guard: DisplayRevertGuard,
    /// Latest VRAM breakdown computed for `staged`.
    pub vram_estimate: VramBudgetBreakdown,
    /// Latest FPS/bottleneck prediction comparing `staged` against `active`.
    pub fps_estimate: FpsImpactEstimate,
    /// Most recent live application plans applied to the engine.
    pub last_applied_plans: Vec<SettingChangePlan>,
    /// Synchronized split-screen settings UI view model.
    pub ui_model: SplitScreenSettingsUiModel,
    /// Total live setting applications processed since startup.
    pub apply_count: u64,
    /// Total invalid (`NaN`/`Inf`/negative) delta-time ticks safely rejected.
    pub rejected_invalid_dt_count: u64,
    pub(crate) dirty_estimate: bool,
    pub(crate) pending_event: Option<(Vec<SettingChangePlan>, bool, bool)>,
}

impl LiveSettingsRes {
    /// Constructs a new resource initialized with `initial` settings and `hardware` profile.
    #[must_use]
    pub fn new(initial: GameSettingsV1, hardware: HardwareProfile, revert_timeout_s: f32) -> Self {
        let safe_initial = initial.sanitized();
        let vram = estimate_vram(&hardware, &safe_initial);
        let fps = estimate_fps(&hardware, &safe_initial, &safe_initial);
        let revert_guard = DisplayRevertGuard::with_timeout(revert_timeout_s);
        let ui_model = build_split_screen_ui_model(
            true,
            SettingsTab::Graphics,
            true,
            0.5,
            &safe_initial,
            &safe_initial,
            &vram,
            &fps,
            &revert_guard,
        );
        Self {
            active: safe_initial.clone(),
            staged: safe_initial,
            hardware,
            revert_guard,
            vram_estimate: vram,
            fps_estimate: fps,
            last_applied_plans: Vec::new(),
            ui_model,
            apply_count: 0,
            rejected_invalid_dt_count: 0,
            dirty_estimate: false,
            pending_event: None,
        }
    }

    /// Applies `candidate` immediately with zero restart, arming `DisplayRevertGuard`
    /// whenever any changed field sets `needs_display_confirm == true`.
    pub fn apply_candidate(&mut self, candidate: GameSettingsV1) {
        let safe = candidate.sanitized();
        let plans = self.active.requires_restart(&safe);
        let needs_confirm = plans.iter().any(|p| p.needs_display_confirm);
        let previous = self.active.clone();

        if needs_confirm {
            self.revert_guard.begin_change(previous, safe.clone());
        }

        self.active = safe.clone();
        self.staged = safe;
        self.last_applied_plans = plans.clone();
        self.apply_count = self.apply_count.wrapping_add(1);
        self.dirty_estimate = true;
        self.pending_event = Some((plans, false, false));
    }

    /// Immediately refreshes VRAM/FPS estimates and the split-screen UI model.
    pub fn refresh_estimates(&mut self) {
        self.vram_estimate = estimate_vram(&self.hardware, &self.staged);
        self.fps_estimate = estimate_fps(&self.hardware, &self.staged, &self.active);
        self.ui_model = build_split_screen_ui_model(
            self.ui_model.open,
            self.ui_model.active_tab,
            self.ui_model.viewport.split_enabled,
            self.ui_model.viewport.split_ratio,
            &self.active,
            &self.staged,
            &self.vram_estimate,
            &self.fps_estimate,
            &self.revert_guard,
        );
        self.dirty_estimate = false;
    }
}

/// Standalone Bevy `0.20.1` plugin wiring live zero-restart settings, 15-second display
/// revert protection, real-time VRAM/FPS estimation, and split-screen UI state.
#[derive(Debug, Clone)]
pub struct LiveSettingsBevyPlugin {
    /// Initial active settings snapshot.
    pub initial_settings: GameSettingsV1,
    /// Target hardware profile used for VRAM/FPS budget calculations.
    pub hardware: HardwareProfile,
    /// Display confirmation countdown timeout in seconds (defaults to `15.0`).
    pub revert_timeout_s: f32,
}

impl Default for LiveSettingsBevyPlugin {
    fn default() -> Self {
        Self {
            initial_settings: GameSettingsV1::default(),
            hardware: HardwareProfile::from_preset(HardwarePreset::MidRange_8Gb),
            revert_timeout_s: DEFAULT_REVERT_TIMEOUT_S,
        }
    }
}

impl LiveSettingsBevyPlugin {
    /// Creates a plugin with explicit initial settings and hardware profile.
    #[must_use]
    pub fn new(initial_settings: GameSettingsV1, hardware: HardwareProfile) -> Self {
        Self {
            initial_settings,
            hardware,
            revert_timeout_s: DEFAULT_REVERT_TIMEOUT_S,
        }
    }

    /// Overrides the display confirmation countdown timeout in seconds.
    #[must_use]
    pub fn with_revert_timeout(mut self, timeout_s: f32) -> Self {
        self.revert_timeout_s = timeout_s;
        self
    }
}

impl Plugin for LiveSettingsBevyPlugin {
    fn build(&self, app: &mut App) {
        let res = LiveSettingsRes::new(
            self.initial_settings.clone(),
            self.hardware.clone(),
            self.revert_timeout_s,
        );

        app.insert_resource(res)
            .add_message::<SettingsCommandEvent>()
            .add_message::<SettingsChangedEvent>()
            .configure_sets(
                Update,
                (
                    LiveSettingsSystems::HandleInput,
                    LiveSettingsSystems::TickRevertTimer,
                    LiveSettingsSystems::RecomputeVramEstimate,
                    LiveSettingsSystems::ApplyLiveSettings,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                handle_settings_input_system.in_set(LiveSettingsSystems::HandleInput),
            )
            .add_systems(
                Update,
                tick_revert_timer_system.in_set(LiveSettingsSystems::TickRevertTimer),
            )
            .add_systems(
                Update,
                recompute_vram_estimate_system.in_set(LiveSettingsSystems::RecomputeVramEstimate),
            )
            .add_systems(
                Update,
                apply_live_settings_system.in_set(LiveSettingsSystems::ApplyLiveSettings),
            );
    }
}

/// Processes queued [`SettingsCommandEvent`] commands into [`LiveSettingsRes`].
pub fn handle_settings_input_system(
    mut commands: MessageReader<SettingsCommandEvent>,
    mut res: ResMut<LiveSettingsRes>,
) {
    for cmd in commands.read() {
        match cmd {
            SettingsCommandEvent::StagePreview(candidate) => {
                res.staged = candidate.clone().sanitized();
                res.dirty_estimate = true;
            }
            SettingsCommandEvent::ApplyStaged => {
                let candidate = res.staged.clone();
                res.apply_candidate(candidate);
            }
            SettingsCommandEvent::ApplyImmediate(candidate) => {
                res.apply_candidate(candidate.clone().sanitized());
            }
            SettingsCommandEvent::ApplyPreset(preset) => {
                let mut next = res.active.clone();
                next.apply_preset(*preset);
                res.apply_candidate(next);
            }
            SettingsCommandEvent::RecommendForTargetFps(target_fps) => {
                let recommended = recommend_settings(&res.hardware, *target_fps);
                res.apply_candidate(recommended);
            }
            SettingsCommandEvent::ConfirmDisplay => {
                if let Some(confirmed) = res.revert_guard.confirm() {
                    let plans = res.active.requires_restart(&confirmed);
                    res.active = confirmed.clone();
                    res.staged = confirmed;
                    res.last_applied_plans = plans.clone();
                    res.dirty_estimate = true;
                    res.pending_event = Some((plans, false, true));
                    res.revert_guard.acknowledge();
                }
            }
            SettingsCommandEvent::CancelDisplay => {
                if let Some(restored) = res.revert_guard.cancel() {
                    let plans = res.active.requires_restart(&restored);
                    res.active = restored.clone();
                    res.staged = restored;
                    res.last_applied_plans = plans.clone();
                    res.dirty_estimate = true;
                    res.pending_event = Some((plans, true, false));
                    res.revert_guard.acknowledge();
                }
            }
            SettingsCommandEvent::SelectTab(tab) => {
                res.ui_model.active_tab = *tab;
            }
            SettingsCommandEvent::SetSplitCompareEnabled(enabled) => {
                res.ui_model.viewport.split_enabled = *enabled;
            }
            SettingsCommandEvent::SetSplitRatio(ratio) => {
                let clamped = if ratio.is_finite() {
                    ratio.clamp(0.15, 0.85)
                } else {
                    0.5
                };
                res.ui_model.viewport.split_ratio = clamped;
            }
            SettingsCommandEvent::SetOverlayOpen(open) => {
                res.ui_model.open = *open;
            }
            SettingsCommandEvent::ResetDefaults => {
                res.apply_candidate(GameSettingsV1::default());
            }
        }
    }
}

/// Ticks [`DisplayRevertGuard`] using `Time::delta_secs`, rejecting negative or non-finite values.
pub fn tick_revert_timer_system(time: Res<Time>, mut res: ResMut<LiveSettingsRes>) {
    let dt = time.delta_secs();
    match res.revert_guard.tick(dt) {
        RevertEvent::None => {}
        RevertEvent::Pending { .. } => {
            res.dirty_estimate = true;
        }
        RevertEvent::Reverted { restored } => {
            let plans = res.active.requires_restart(&restored);
            res.active = restored.clone();
            res.staged = restored;
            res.last_applied_plans = plans.clone();
            res.dirty_estimate = true;
            res.pending_event = Some((plans, true, false));
            res.revert_guard.acknowledge();
        }
        RevertEvent::Confirmed { .. } => {}
        RevertEvent::InvalidDeltaTime => {
            res.rejected_invalid_dt_count = res.rejected_invalid_dt_count.wrapping_add(1);
        }
    }
}

/// Recomputes segmented VRAM budget, FPS deltas, and UI model whenever marked dirty.
pub fn recompute_vram_estimate_system(mut res: ResMut<LiveSettingsRes>) {
    if res.dirty_estimate {
        res.refresh_estimates();
    }
}

/// Emits [`SettingsChangedEvent`] after live changes, confirmations, or automatic reverts.
pub fn apply_live_settings_system(
    mut res: ResMut<LiveSettingsRes>,
    mut writer: MessageWriter<SettingsChangedEvent>,
) {
    if let Some((plans, reverted, confirmed)) = res.pending_event.take() {
        let requires_restart = plans.iter().any(|p| p.requires_app_restart);
        let active = res.active.clone();
        let vram = estimate_vram(&res.hardware, &active);
        let fps = estimate_fps(&res.hardware, &active, &active);
        let _ = writer.write(SettingsChangedEvent {
            active,
            plans,
            requires_app_restart: requires_restart,
            reverted,
            confirmed,
            vram,
            fps,
        });
    }
}

/// Constructs a complete [`SplitScreenSettingsUiModel`] snapshot from live state.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn build_split_screen_ui_model(
    open: bool,
    active_tab: SettingsTab,
    split_enabled: bool,
    split_ratio: f32,
    active: &GameSettingsV1,
    staged: &GameSettingsV1,
    vram: &VramBudgetBreakdown,
    fps: &FpsImpactEstimate,
    revert_guard: &DisplayRevertGuard,
) -> SplitScreenSettingsUiModel {
    let denom = vram.available_budget_mb.max(1) as f32;
    let seg = |label: &str, mb: u64, color_rgb: [f32; 3]| VramBarSegment {
        label: label.to_string(),
        mb,
        fraction: (mb as f32 / denom).clamp(0.0, 1.0),
        color_rgb,
    };
    let segments = vec![
        seg("Textures", vram.textures_mb, [0.22, 0.56, 0.92]),
        seg("Render Targets", vram.render_targets_mb, [0.35, 0.78, 0.62]),
        seg("Shadows", vram.shadows_mb, [0.95, 0.70, 0.20]),
        seg("Volumetric Fog", vram.volumetric_fog_mb, [0.64, 0.56, 0.92]),
        seg("Raytracing BVH", vram.raytracing_bvh_mb, [0.92, 0.34, 0.38]),
        seg(
            "Hair & Cloth",
            vram.hair_cloth_arenas_mb,
            [0.92, 0.52, 0.78],
        ),
        seg("Weather", vram.weather_particles_mb, [0.30, 0.76, 0.95]),
        seg("Audio", vram.audio_buffers_mb, [0.58, 0.82, 0.32]),
        seg("UI Atlas", vram.ui_atlas_mb, [0.76, 0.78, 0.82]),
        seg("Card Art Atlas", vram.card_art_atlas_mb, [0.95, 0.82, 0.45]),
    ];
    let vram_bar = VramBarView {
        segments,
        total_mb: vram.total_estimated_mb,
        available_mb: vram.available_budget_mb,
        headroom_mb: vram.headroom_mb,
        usage_ratio: vram.usage_ratio,
        status: vram.status,
    };

    let revert_banner = match revert_guard.remaining_seconds() {
        Some(rem) if rem.is_finite() && rem > 0.0 => {
            let secs = rem.ceil().max(1.0) as u32;
            RevertBannerView {
                visible: true,
                remaining_s: rem,
                display_seconds: secs,
                label: format!("Keep display changes? Reverting in {secs}s..."),
                keep_action_label: "Keep".to_string(),
                revert_action_label: "Revert Now".to_string(),
            }
        }
        _ => RevertBannerView {
            visible: false,
            remaining_s: 0.0,
            display_seconds: 0,
            label: String::new(),
            keep_action_label: "Keep".to_string(),
            revert_action_label: "Revert Now".to_string(),
        },
    };

    let bottleneck_badge = match fps.bottleneck {
        BottleneckKind::Balanced => "Balanced",
        BottleneckKind::GpuBound => "GPU Bound",
        BottleneckKind::CpuBound => "CPU Bound",
        BottleneckKind::VramThrash => "VRAM Thrash",
    }
    .to_string();

    let diff_plans = active.requires_restart(staged);
    let safe_ratio = if split_ratio.is_finite() {
        split_ratio.clamp(0.15, 0.85)
    } else {
        0.5
    };

    SplitScreenSettingsUiModel {
        open,
        active_tab,
        tabs: SettingsTab::ALL.to_vec(),
        viewport: SplitScreenViewportMeta {
            split_enabled,
            split_ratio: safe_ratio,
            left_label: "Active".to_string(),
            right_label: "Preview".to_string(),
            active_settings: active.clone(),
            preview_settings: staged.clone(),
        },
        vram_bar,
        estimated_fps: fps.estimated_fps,
        delta_fps: fps.delta_fps,
        estimated_cpu_ms: fps.estimated_cpu_ms,
        estimated_gpu_ms: fps.estimated_gpu_ms,
        bottleneck: fps.bottleneck,
        bottleneck_badge,
        warning_banner: fps.warning.clone(),
        revert_banner,
        requires_app_restart: diff_plans.iter().any(|p| p.requires_app_restart),
        pending_change_count: diff_plans.len(),
        tooltips: fps.per_setting_deltas.clone(),
    }
}
