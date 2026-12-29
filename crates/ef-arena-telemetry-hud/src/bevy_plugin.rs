//! Opt-in Bevy `0.20.1` plugin integrating [`ArenaTelemetryHudReport`] with
//! `bevy_diagnostic` metrics and a `bevy_feathers` / `bevy_ui` accessible HUD.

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
    ArenaTelemetryHudReport, ColorVisionProfile, build_arena_telemetry_hud,
    run_arena_telemetry_hud_showcase,
};

/// `bevy_diagnostic` path tracking represented board token count.
pub const DIAG_TOKEN_COUNT: DiagnosticPath = DiagnosticPath::const_new("ef/telemetry/token_count");
/// `bevy_diagnostic` path tracking estimated draw calls.
pub const DIAG_DRAW_CALLS: DiagnosticPath = DiagnosticPath::const_new("ef/telemetry/draw_calls");
/// `bevy_diagnostic` path tracking minimum WCAG contrast ratio (`x100`).
pub const DIAG_MIN_CONTRAST_X100: DiagnosticPath =
    DiagnosticPath::const_new("ef/telemetry/min_contrast_x100");
/// `bevy_diagnostic` path tracking active hesitation interval in seconds.
pub const DIAG_HESITATION_SECS: DiagnosticPath =
    DiagnosticPath::const_new("ef/telemetry/hesitation_secs");

/// Ordered [`Update`] sets registered by [`ArenaTelemetryHudBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TelemetryHudSystemSet {
    /// Apply color-vision profile and input updates.
    ApplyEvents,
    /// Record latest telemetry values into `bevy_diagnostic`.
    RecordDiagnostics,
    /// Synchronize Feathers UI nodes with the active telemetry report.
    SyncUi,
}

/// ECS message switching the active [`ColorVisionProfile`].
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetColorVisionProfileEvent {
    /// New color-vision profile to apply.
    pub profile: ColorVisionProfile,
}

/// ECS message updating token count and hesitation seconds for HUD telemetry.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdateTelemetryInputsEvent {
    /// Active board token count (`1..=MAX_SUPPORTED_TOKEN_COUNT`).
    pub token_count: u32,
    /// Elapsed player hesitation duration in seconds.
    pub hesitation_secs: u32,
}

/// Root marker component for the Feathers-themed telemetry HUD container.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TelemetryHudRoot;

/// Marker component for the HUD header line.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TelemetryHeaderText;

/// Marker component for the LOD/draw-call summary line.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TelemetryLodSummaryText;

/// Marker component attached to each accessible mana token badge node.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct TelemetryManaTokenRow {
    /// Mana symbol (`W`, `U`, `B`, `R`, `G`, `C`).
    pub symbol: char,
    /// Shape glyph label for color-independent redundancy.
    pub shape_glyph: String,
    /// Computed WCAG contrast ratio (`x100`).
    pub contrast_ratio_x100: u32,
}

/// Marker component attached to each priority-ordered narration row.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct TelemetryNarrationRow {
    /// Monotonic narration sequence identifier.
    pub seq: u64,
    /// Priority tier (`0..=4`).
    pub priority: u8,
}

/// ECS resource holding the live telemetry inputs and derived [`ArenaTelemetryHudReport`].
#[derive(Resource, Debug, Clone)]
pub struct TelemetryHudState {
    /// Active color-vision profile.
    pub profile: ColorVisionProfile,
    /// Active board token count.
    pub token_count: u32,
    /// Elapsed hesitation duration in seconds.
    pub hesitation_secs: u32,
    /// Latest derived accessibility and LOD telemetry report.
    pub report: ArenaTelemetryHudReport,
    /// Last validation error string emitted when applying an input event.
    pub last_error: Option<String>,
    /// Monotonic revision triggering UI rebuilds.
    pub revision: u64,
    /// Last revision materialized into Bevy UI entities.
    pub synced_revision: u64,
    /// Total diagnostic publish passes performed.
    pub diagnostics_published: u64,
}

impl Default for TelemetryHudState {
    fn default() -> Self {
        let report = run_arena_telemetry_hud_showcase();
        Self {
            profile: report.color_vision_profile,
            token_count: report.hud_lod_telemetry.token_count,
            hesitation_secs: 15,
            report,
            last_error: None,
            revision: 1,
            synced_revision: 0,
            diagnostics_published: 0,
        }
    }
}

impl TelemetryHudState {
    /// Formats the compact HUD header line.
    #[must_use]
    pub fn header_label(&self) -> String {
        format!(
            "Telemetry HUD | Profile: {} | Min WCAG: {:.2}:1 | Digest: {:016x}",
            self.profile.label(),
            self.report.min_contrast_ratio_x100 as f32 / 100.0,
            self.report.digest
        )
    }

    /// Formats the compact LOD/draw-call summary line.
    #[must_use]
    pub fn lod_label(&self) -> String {
        let lod = &self.report.hud_lod_telemetry;
        format!(
            "Tokens: {} | Clusters: {} | Mode: {:?} | Draw Calls: {}/{} ({})",
            lod.token_count,
            lod.cluster_count,
            lod.active_clarity_mode,
            lod.estimated_draw_calls,
            lod.draw_call_budget,
            if lod.budget_ok { "OK" } else { "OVER" }
        )
    }
}

/// Opt-in Bevy `0.20.1` plugin registering `bevy_diagnostic` metrics and a
/// Feathers-themed accessible telemetry HUD.
#[derive(Debug, Default, Clone, Copy)]
pub struct ArenaTelemetryHudBevyPlugin;

impl Plugin for ArenaTelemetryHudBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<UiTheme>() {
            app.insert_resource(UiTheme(create_dark_theme()));
        }
        if !app.world().contains_resource::<TelemetryHudState>() {
            app.init_resource::<TelemetryHudState>();
        }

        app.register_diagnostic(Diagnostic::new(DIAG_TOKEN_COUNT))
            .register_diagnostic(Diagnostic::new(DIAG_DRAW_CALLS))
            .register_diagnostic(Diagnostic::new(DIAG_MIN_CONTRAST_X100))
            .register_diagnostic(Diagnostic::new(DIAG_HESITATION_SECS))
            .add_message::<SetColorVisionProfileEvent>()
            .add_message::<UpdateTelemetryInputsEvent>()
            .configure_sets(
                Update,
                (
                    TelemetryHudSystemSet::ApplyEvents
                        .before(TelemetryHudSystemSet::RecordDiagnostics),
                    TelemetryHudSystemSet::RecordDiagnostics.before(TelemetryHudSystemSet::SyncUi),
                ),
            )
            .add_systems(Startup, spawn_telemetry_hud_root)
            .add_systems(
                Update,
                apply_telemetry_events.in_set(TelemetryHudSystemSet::ApplyEvents),
            )
            .add_systems(
                Update,
                publish_telemetry_diagnostics.in_set(TelemetryHudSystemSet::RecordDiagnostics),
            )
            .add_systems(
                Update,
                sync_telemetry_hud_ui.in_set(TelemetryHudSystemSet::SyncUi),
            );
    }
}

fn spawn_telemetry_hud_root(
    mut commands: Commands,
    existing: Query<Entity, With<TelemetryHudRoot>>,
    state: Res<TelemetryHudState>,
) {
    if !existing.is_empty() {
        return;
    }

    let root = commands
        .spawn((
            TelemetryHudRoot,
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
            BackgroundColor(Color::srgb(0.08, 0.10, 0.14)),
            BorderColor::all(Color::srgb(0.28, 0.34, 0.42)),
            ThemeBackgroundColor(tokens::PANE_BODY_BG),
            ThemeBorderColor(tokens::PANE_HEADER_BORDER),
            InheritableThemeTextColor(tokens::TEXT_MAIN),
            ThemeContext(SurfaceLevel::Higher),
        ))
        .id();

    commands.spawn((
        ChildOf(root),
        TelemetryHeaderText,
        Text::new(state.header_label()),
        Node::default(),
    ));

    commands.spawn((
        ChildOf(root),
        TelemetryLodSummaryText,
        Text::new(state.lod_label()),
        Node::default(),
    ));
}

fn apply_telemetry_events(
    mut profile_events: MessageReader<SetColorVisionProfileEvent>,
    mut input_events: MessageReader<UpdateTelemetryInputsEvent>,
    mut state: ResMut<TelemetryHudState>,
) {
    let mut dirty = false;
    let mut next_profile = state.profile;
    let mut next_tokens = state.token_count;
    let mut next_hesitation = state.hesitation_secs;

    for ev in profile_events.read() {
        next_profile = ev.profile;
        dirty = true;
    }
    for ev in input_events.read() {
        next_tokens = ev.token_count;
        next_hesitation = ev.hesitation_secs;
        dirty = true;
    }

    if !dirty {
        return;
    }

    match build_arena_telemetry_hud(next_profile, next_tokens, next_hesitation) {
        Ok(report) => {
            state.profile = next_profile;
            state.token_count = next_tokens;
            state.hesitation_secs = next_hesitation;
            state.report = report;
            state.last_error = None;
            state.revision = state.revision.saturating_add(1);
        }
        Err(err) => {
            state.last_error = Some(err.to_string());
        }
    }
}

fn publish_telemetry_diagnostics(
    mut diagnostics: Diagnostics,
    mut state: ResMut<TelemetryHudState>,
) {
    diagnostics.add_measurement(&DIAG_TOKEN_COUNT, || {
        f64::from(state.report.hud_lod_telemetry.token_count)
    });
    diagnostics.add_measurement(&DIAG_DRAW_CALLS, || {
        f64::from(state.report.hud_lod_telemetry.estimated_draw_calls)
    });
    diagnostics.add_measurement(&DIAG_MIN_CONTRAST_X100, || {
        f64::from(state.report.min_contrast_ratio_x100)
    });
    diagnostics.add_measurement(&DIAG_HESITATION_SECS, || f64::from(state.hesitation_secs));
    state.diagnostics_published = state.diagnostics_published.saturating_add(1);
}

#[allow(clippy::too_many_arguments)]
fn sync_telemetry_hud_ui(
    mut commands: Commands,
    mut state: ResMut<TelemetryHudState>,
    roots: Query<Entity, With<TelemetryHudRoot>>,
    existing_tokens: Query<Entity, With<TelemetryManaTokenRow>>,
    existing_narration: Query<Entity, With<TelemetryNarrationRow>>,
    mut header: Query<&mut Text, (With<TelemetryHeaderText>, Without<TelemetryLodSummaryText>)>,
    mut lod_summary: Query<
        &mut Text,
        (With<TelemetryLodSummaryText>, Without<TelemetryHeaderText>),
    >,
) {
    if state.synced_revision == state.revision {
        return;
    }

    let header_label = state.header_label();
    let lod_label = state.lod_label();
    for mut text in &mut header {
        text.0.clone_from(&header_label);
    }
    for mut text in &mut lod_summary {
        text.0.clone_from(&lod_label);
    }

    if let Some(root) = roots.iter().next() {
        for entity in &existing_tokens {
            commands.entity(entity).despawn();
        }
        for entity in &existing_narration {
            commands.entity(entity).despawn();
        }

        for token in &state.report.mana_tokens {
            commands.spawn((
                ChildOf(root),
                TelemetryManaTokenRow {
                    symbol: token.symbol,
                    shape_glyph: token.shape_glyph.clone(),
                    contrast_ratio_x100: token.contrast_ratio_x100,
                },
                Node {
                    display: Display::Flex,
                    padding: UiRect::all(px(2)),
                    border_radius: RoundedCorners::All.to_border_radius(2.0),
                    ..Default::default()
                },
                BackgroundColor(Color::srgb(0.12, 0.14, 0.19)),
                ThemeBackgroundColor(tokens::PANE_HEADER_BG),
                InheritableThemeTextColor(tokens::TEXT_MAIN),
                Text::new(format!(
                    "[{}] {} ({:.2}:1)",
                    token.symbol,
                    token.shape_glyph,
                    token.contrast_ratio_x100 as f32 / 100.0
                )),
            ));
        }

        for ev in &state.report.narration_events {
            commands.spawn((
                ChildOf(root),
                TelemetryNarrationRow {
                    seq: ev.seq,
                    priority: ev.priority,
                },
                Node::default(),
                InheritableThemeTextColor(tokens::TEXT_DIM),
                Text::new(format!(
                    "[P{}] {} - {}",
                    ev.priority, ev.compact_badge, ev.spoken_text
                )),
            ));
        }
    }

    state.synced_revision = state.revision;
}
