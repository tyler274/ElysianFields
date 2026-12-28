//! Opt-in Bevy `0.20.1` plugin wiring [`CrossPlatformPerfHud`] to
//! `bevy_diagnostic` metrics and a `bevy_feathers` / `bevy_ui` performance HUD.

use bevy::app::{App, Plugin, Startup, Update};
use bevy::color::Color;
use bevy::diagnostic::{Diagnostic, DiagnosticPath, Diagnostics, RegisterDiagnostic};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::query::{With, Without};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::feathers::dark_theme::create_dark_theme;
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::feathers::theme::{
    InheritableThemeTextColor, SurfaceLevel, ThemeBackgroundColor, ThemeBorderColor, ThemeContext,
    UiTheme,
};
use bevy::feathers::tokens;
use bevy::ui::widget::Text;
use bevy::ui::{
    AlignItems, BackgroundColor, BorderColor, Display, FlexDirection, Node, UiRect, px,
};

use crate::{
    AccessKitAnnouncement, AccessibilitySettings, CrossPlatformPerfHud, FrameSample,
    NarrationTrigger, PerfHudSnapshot, PlatformCapabilities, ThermalState, TransitionEvent,
};

/// `bevy_diagnostic` path tracking the latest frame duration in microseconds.
pub const DIAG_PERF_FRAME_US: DiagnosticPath = DiagnosticPath::const_new("ef/perf/frame_us");
/// `bevy_diagnostic` path tracking the rolling P95 frame duration in microseconds.
pub const DIAG_PERF_P95_FRAME_US: DiagnosticPath =
    DiagnosticPath::const_new("ef/perf/p95_frame_us");
/// `bevy_diagnostic` path tracking the latest draw-call count.
pub const DIAG_PERF_DRAW_CALLS: DiagnosticPath = DiagnosticPath::const_new("ef/perf/draw_calls");
/// `bevy_diagnostic` path tracking GPU-arena utilization percentage.
pub const DIAG_PERF_ARENA_USAGE_PCT: DiagnosticPath =
    DiagnosticPath::const_new("ef/perf/arena_usage_pct");
/// `bevy_diagnostic` path tracking observed network round-trip latency in ms.
pub const DIAG_PERF_NETWORK_RTT_MS: DiagnosticPath =
    DiagnosticPath::const_new("ef/perf/network_rtt_ms");
/// `bevy_diagnostic` path tracking browser WASM heap utilization in MiB.
pub const DIAG_PERF_WASM_HEAP_MB: DiagnosticPath =
    DiagnosticPath::const_new("ef/perf/wasm_heap_mb");

/// Ordered [`Update`] sets registered by [`CrossplatformPerfHudBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PerfHudSystemSet {
    /// Apply frame samples, thermal/battery transitions, heap updates, and accessibility events.
    ApplyEvents,
    /// Publish live performance telemetry to `bevy_diagnostic`.
    RecordDiagnostics,
    /// Materialize updated Feathers performance HUD nodes.
    SyncUi,
}

/// ECS message recording a single-frame integer-microsecond sample.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordPerfFrameEvent {
    /// Frame measurement sample.
    pub sample: FrameSample,
}

/// ECS message updating platform thermal pressure.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetPerfThermalStateEvent {
    /// Active thermal state reported by the host OS.
    pub state: ThermalState,
}

/// ECS message updating mobile battery percentage and power-saver mode.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetPerfBatteryStateEvent {
    /// Remaining battery charge percentage (`0..=100`).
    pub percent: u8,
    /// True when the OS battery saver is active.
    pub on_saver: bool,
}

/// ECS message updating observed browser WASM heap usage in MiB.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdatePerfWasmHeapEvent {
    /// Observed heap usage in MiB.
    pub used_mb: u32,
}

/// ECS message replacing active accessibility settings.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SetPerfAccessibilityEvent {
    /// Updated WCAG AAA accessibility configuration.
    pub settings: AccessibilitySettings,
}

/// Root marker component for the Feathers-styled performance HUD container.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PerfHudRoot;

/// Marker component for the active render-tier badge line.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PerfHudTierBadge;

/// Marker component for the rolling frame/arena metrics line.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PerfHudMetricsText;

/// Marker component attached to each active budget breach alert row.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct PerfHudAlertRow {
    /// Human-readable alert message.
    pub message: String,
}

/// ECS resource owning the authoritative [`CrossPlatformPerfHud`] and derived snapshot.
#[derive(Resource, Debug, Clone)]
pub struct CrossplatformPerfHudState {
    /// Authoritative performance HUD controller.
    pub controller: CrossPlatformPerfHud,
    /// Latest serializable HUD snapshot.
    pub snapshot: PerfHudSnapshot,
    /// Latest observed single-frame duration in microseconds.
    pub latest_frame_us: u64,
    /// Most recent render-tier transition event.
    pub last_transition: Option<TransitionEvent>,
    /// Most recent AccessKit announcement emitted on tier change.
    pub last_announcement: Option<AccessKitAnnouncement>,
    /// Monotonic revision triggering UI rebuilds.
    pub revision: u64,
    /// Last revision synchronized into Bevy UI nodes.
    pub synced_revision: u64,
    /// Total diagnostic publish passes performed.
    pub diagnostics_published: u64,
}

impl Default for CrossplatformPerfHudState {
    fn default() -> Self {
        let controller =
            CrossPlatformPerfHud::with_defaults(PlatformCapabilities::desktop_rtx_4090());
        let snapshot = controller.snapshot();
        Self {
            controller,
            snapshot,
            latest_frame_us: 0,
            last_transition: None,
            last_announcement: None,
            revision: 1,
            synced_revision: 0,
            diagnostics_published: 0,
        }
    }
}

impl CrossplatformPerfHudState {
    /// Refreshes the cached snapshot and marks the HUD dirty for UI sync.
    pub fn refresh_snapshot(&mut self) {
        self.snapshot = self.controller.snapshot();
        self.revision = self.revision.saturating_add(1);
    }

    /// Formats the active render-tier badge text.
    #[must_use]
    pub fn tier_label(&self) -> String {
        format!(
            "Perf HUD | Target: {} | Tier: {:?} | Budget: {}us | Thermal: {:?}",
            self.snapshot.platform_target.as_str(),
            self.snapshot.tier,
            self.snapshot.frame_budget_us,
            self.snapshot.thermal_state
        )
    }

    /// Formats the compact rolling percentile and GPU-arena metrics line.
    #[must_use]
    pub fn metrics_label(&self) -> String {
        format!(
            "P50: {}us | P95: {}us | P99: {}us | Draws: {} | Arena: {}% | RTT: {}ms | Alerts: {}",
            self.snapshot.percentiles.p50_frame_us,
            self.snapshot.percentiles.p95_frame_us,
            self.snapshot.percentiles.p99_frame_us,
            self.snapshot.draw_calls,
            self.snapshot.arena.usage_pct,
            self.snapshot.network_rtt_ms,
            self.snapshot.alerts.len()
        )
    }
}

/// Opt-in Bevy `0.20.1` plugin registering `bevy_diagnostic` performance metrics
/// and a Feathers-styled cross-platform performance HUD.
#[derive(Debug, Default, Clone, Copy)]
pub struct CrossplatformPerfHudBevyPlugin;

impl Plugin for CrossplatformPerfHudBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<UiTheme>() {
            app.insert_resource(UiTheme(create_dark_theme()));
        }
        if !app.world().contains_resource::<CrossplatformPerfHudState>() {
            app.init_resource::<CrossplatformPerfHudState>();
        }

        app.register_diagnostic(Diagnostic::new(DIAG_PERF_FRAME_US))
            .register_diagnostic(Diagnostic::new(DIAG_PERF_P95_FRAME_US))
            .register_diagnostic(Diagnostic::new(DIAG_PERF_DRAW_CALLS))
            .register_diagnostic(Diagnostic::new(DIAG_PERF_ARENA_USAGE_PCT))
            .register_diagnostic(Diagnostic::new(DIAG_PERF_NETWORK_RTT_MS))
            .register_diagnostic(Diagnostic::new(DIAG_PERF_WASM_HEAP_MB))
            .add_message::<RecordPerfFrameEvent>()
            .add_message::<SetPerfThermalStateEvent>()
            .add_message::<SetPerfBatteryStateEvent>()
            .add_message::<UpdatePerfWasmHeapEvent>()
            .add_message::<SetPerfAccessibilityEvent>()
            .configure_sets(
                Update,
                (
                    PerfHudSystemSet::ApplyEvents.before(PerfHudSystemSet::RecordDiagnostics),
                    PerfHudSystemSet::RecordDiagnostics.before(PerfHudSystemSet::SyncUi),
                ),
            )
            .add_systems(Startup, spawn_perf_hud_root)
            .add_systems(
                Update,
                apply_perf_hud_events.in_set(PerfHudSystemSet::ApplyEvents),
            )
            .add_systems(
                Update,
                publish_perf_diagnostics.in_set(PerfHudSystemSet::RecordDiagnostics),
            )
            .add_systems(Update, sync_perf_hud_ui.in_set(PerfHudSystemSet::SyncUi));
    }
}

fn spawn_perf_hud_root(
    mut commands: Commands,
    existing: Query<Entity, With<PerfHudRoot>>,
    state: Res<CrossplatformPerfHudState>,
) {
    if !existing.is_empty() {
        return;
    }

    let root = commands
        .spawn((
            PerfHudRoot,
            Node {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Stretch,
                row_gap: px(4),
                padding: UiRect::all(px(6)),
                border: UiRect::all(px(1)),
                border_radius: RoundedCorners::All.to_border_radius(4.0),
                ..Default::default()
            },
            BackgroundColor(Color::srgb(0.08, 0.09, 0.13)),
            BorderColor::all(Color::srgb(0.28, 0.34, 0.44)),
            ThemeBackgroundColor(tokens::PANE_BODY_BG),
            ThemeBorderColor(tokens::PANE_HEADER_BORDER),
            InheritableThemeTextColor(tokens::TEXT_MAIN),
            ThemeContext(SurfaceLevel::Higher),
        ))
        .id();

    commands.spawn((
        ChildOf(root),
        PerfHudTierBadge,
        Text::new(state.tier_label()),
        Node::default(),
    ));

    commands.spawn((
        ChildOf(root),
        PerfHudMetricsText,
        Text::new(state.metrics_label()),
        Node::default(),
    ));
}

fn apply_perf_hud_events(
    mut frames: MessageReader<RecordPerfFrameEvent>,
    mut thermal: MessageReader<SetPerfThermalStateEvent>,
    mut battery: MessageReader<SetPerfBatteryStateEvent>,
    mut heap: MessageReader<UpdatePerfWasmHeapEvent>,
    mut a11y: MessageReader<SetPerfAccessibilityEvent>,
    mut state: ResMut<CrossplatformPerfHudState>,
) {
    let mut dirty = false;

    for ev in frames.read() {
        state.latest_frame_us = ev.sample.frame_us;
        let transition = state.controller.record_frame(ev.sample);
        if transition.changed {
            state.last_announcement =
                Some(state.controller.narrate(&NarrationTrigger::PriorityPrompt {
                    player: "System".to_owned(),
                    phase: format!("Render tier {:?} -> {:?}", transition.from, transition.to),
                    stack_depth: 0,
                    action_hint: "Performance tier updated".to_owned(),
                }));
        }
        state.last_transition = Some(transition);
        dirty = true;
    }

    for ev in thermal.read() {
        state.last_transition = Some(state.controller.record_thermal_state(ev.state));
        dirty = true;
    }

    for ev in battery.read() {
        state.last_transition = Some(state.controller.record_battery(ev.percent, ev.on_saver));
        dirty = true;
    }

    for ev in heap.read() {
        state.controller.record_wasm_heap_mb(ev.used_mb);
        dirty = true;
    }

    for ev in a11y.read() {
        *state.controller.accessibility_mut() = ev.settings.clone();
        dirty = true;
    }

    if dirty {
        state.refresh_snapshot();
    }
}

fn publish_perf_diagnostics(
    mut diagnostics: Diagnostics,
    mut state: ResMut<CrossplatformPerfHudState>,
) {
    diagnostics.add_measurement(&DIAG_PERF_FRAME_US, || state.latest_frame_us as f64);
    diagnostics.add_measurement(&DIAG_PERF_P95_FRAME_US, || {
        state.snapshot.percentiles.p95_frame_us as f64
    });
    diagnostics.add_measurement(&DIAG_PERF_DRAW_CALLS, || {
        f64::from(state.snapshot.draw_calls)
    });
    diagnostics.add_measurement(&DIAG_PERF_ARENA_USAGE_PCT, || {
        f64::from(state.snapshot.arena.usage_pct)
    });
    diagnostics.add_measurement(&DIAG_PERF_NETWORK_RTT_MS, || {
        f64::from(state.snapshot.network_rtt_ms)
    });
    diagnostics.add_measurement(&DIAG_PERF_WASM_HEAP_MB, || {
        f64::from(state.snapshot.wasm_heap_used_mb)
    });
    state.diagnostics_published = state.diagnostics_published.saturating_add(1);
}

fn sync_perf_hud_ui(
    mut commands: Commands,
    mut state: ResMut<CrossplatformPerfHudState>,
    roots: Query<Entity, With<PerfHudRoot>>,
    existing_alerts: Query<Entity, With<PerfHudAlertRow>>,
    mut tier_texts: Query<&mut Text, (With<PerfHudTierBadge>, Without<PerfHudMetricsText>)>,
    mut metrics_texts: Query<&mut Text, (With<PerfHudMetricsText>, Without<PerfHudTierBadge>)>,
) {
    if state.synced_revision == state.revision {
        return;
    }

    let tier_label = state.tier_label();
    let metrics_label = state.metrics_label();
    for mut text in &mut tier_texts {
        text.0.clone_from(&tier_label);
    }
    for mut text in &mut metrics_texts {
        text.0.clone_from(&metrics_label);
    }

    if let Some(root) = roots.iter().next() {
        for entity in &existing_alerts {
            commands.entity(entity).despawn();
        }
        for alert in &state.snapshot.alerts {
            let msg = format!("{alert:?}");
            commands.spawn((
                ChildOf(root),
                PerfHudAlertRow {
                    message: msg.clone(),
                },
                Node {
                    display: Display::Flex,
                    padding: UiRect::all(px(2)),
                    border_radius: RoundedCorners::All.to_border_radius(2.0),
                    ..Default::default()
                },
                BackgroundColor(Color::srgb(0.36, 0.16, 0.16)),
                ThemeBackgroundColor(tokens::PANE_HEADER_BG),
                InheritableThemeTextColor(tokens::TEXT_MAIN),
                Text::new(msg),
            ));
        }
    }

    state.synced_revision = state.revision;
}
