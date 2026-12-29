//! Opt-in Bevy `0.20.1` plugin wiring [`AutoTapPlanner`], [`StackAndPriorityHud`],
//! and [`BoardGroupingResult`] to a `bevy_feathers` + `bevy_ui` tabletop HUD.

use bevy::app::{App, Plugin, Startup, Update};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::feathers::dark_theme::create_dark_theme;
use bevy::feathers::theme::{
    InheritableThemeTextColor, SurfaceLevel, ThemeBackgroundColor, ThemeBorderColor, ThemeContext,
    UiTheme,
};
use bevy::feathers::tokens;
use bevy::ui::widget::Text;
use bevy::ui::{Display, FlexDirection, Node, UiRect, px};
use ef_arena_table_ux::{FullControlMode, PermanentVisualSnapshot, StackVisualEntry};
use ef_interactive_duel::LegalAction;
use ef_mtg_rules::{ManaCost, PlayerId, StepOrPhase};

use crate::autotapper::{AutoTapPlanner, AutoTapPreview, ManaSourceState};
use crate::grouping::{BoardGroupingResult, group_board_permanents};
use crate::stack_hints::{
    HintGuidanceMode, PriorityHudRequest, StackAndPriorityHud, build_stack_and_priority_hud,
};

/// Maximum byte length for HUD diagnostics and rendered badge labels.
pub const MAX_HUD_TEXT_BYTES: usize = 256;

/// Maps non-ASCII and control characters to `'?'` and truncates cleanly at `max_bytes`.
fn sanitize_ascii_bounded(raw: &str, max_bytes: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(max_bytes));
    for ch in raw.chars() {
        if out.len() >= max_bytes {
            break;
        }
        if ch.is_ascii() && (' '..='~').contains(&ch) {
            out.push(ch);
        } else {
            out.push('?');
        }
    }
    out
}

/// Root marker component for the Feathers tabletop HUD container.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TabletopHudRoot;

/// Marker component for the HUD header text line.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TabletopHudHeaderText;

/// Marker component attached to each seated player's priority badge row.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PriorityMarkerBadge {
    /// Player ID represented by this badge.
    pub player_id: PlayerId,
    /// Whether this seat currently holds priority.
    pub has_priority: bool,
}

/// Marker component attached to each grouped permanent/token stack badge row.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct GroupedStackBadge {
    /// Stable stack grouping key.
    pub stack_key: String,
    /// Total permanents collapsed into this badge.
    pub total_count: u64,
}

/// Marker component attached to the auto-tapper preview readout badge.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoTapPreviewBadge {
    /// Number of mana sources selected to tap.
    pub tapped_source_count: usize,
    /// Total life cost incurred by the planned tap assignment.
    pub total_life_cost: u32,
}

/// Marker component attached to each contextual hint banner row.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct ContextualHintBanner {
    /// Linked action or hint identifier.
    pub action_id: String,
    /// 1-based priority rank (`1` = shown first).
    pub priority_rank: u8,
}

/// ECS message refreshing the priority strip, stack visualizer, and hints.
#[derive(Message, Debug, Clone)]
pub struct HudSyncPriorityEvent {
    /// Turn/priority request descriptor.
    pub request: PriorityHudRequest,
    /// LIFO stack entries ordered top-down (`index 0` resolves next).
    pub stack_entries: Vec<StackVisualEntry>,
    /// Legal actions available to the viewer for contextual hints.
    pub legal_actions: Vec<LegalAction>,
}

/// ECS message recomputing compact board grouping badges (supports 1,000+ tokens).
#[derive(Message, Debug, Clone)]
pub struct HudUpdateGroupingEvent {
    /// Battlefield permanent snapshots to group losslessly.
    pub permanents: Vec<PermanentVisualSnapshot>,
}

/// ECS message computing a deterministic auto-tap preview for `cost`.
#[derive(Message, Debug, Clone)]
pub struct HudPreviewAutoTapEvent {
    /// Available mana sources on the battlefield.
    pub sources: Vec<ManaSourceState>,
    /// Mana cost to pay.
    pub cost: ManaCost,
}

/// ECS message toggling beginner hand-holding vs minimal hint verbosity.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HudSetGuidanceModeEvent {
    /// Desired hint guidance verbosity.
    pub mode: HintGuidanceMode,
}

/// ECS message emitted when a HUD update fails validation.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct HudActionErrorEvent {
    /// Human-readable error message from [`TabletopHudError`](crate::TabletopHudError).
    pub message: String,
}

/// Bevy ECS resource holding live tabletop HUD models and synchronization state.
#[derive(Resource, Debug, Clone)]
pub struct TabletopHudUxState {
    /// Active hint verbosity profile.
    pub guidance_mode: HintGuidanceMode,
    /// Latest computed priority/stack/hint HUD model.
    pub stack_hud: Option<StackAndPriorityHud>,
    /// Latest lossless permanent/token grouping result.
    pub grouping: Option<BoardGroupingResult>,
    /// Latest deterministic auto-tap preview.
    pub autotap_preview: Option<AutoTapPreview>,
    /// Last validation error encountered while updating the HUD.
    pub last_error: Option<String>,
    /// Monotonic revision bumped whenever HUD entities must re-sync.
    pub revision: u64,
    /// Last revision synced into Bevy UI entities.
    pub synced_revision: u64,
    /// Total `Update` ticks processed.
    pub update_ticks: u64,
}

impl Default for TabletopHudUxState {
    fn default() -> Self {
        let default_req = PriorityHudRequest {
            active_step: StepOrPhase::PrecombatMain,
            active_player: PlayerId(0),
            priority_player: PlayerId(0),
            seat_ids: vec![PlayerId(0), PlayerId(1)],
            full_control: FullControlMode::Off,
            hold_priority_players: Default::default(),
            enabled_stops: Vec::new(),
            auto_tap_preview_ids: Vec::new(),
            hint_mode: HintGuidanceMode::NewPlayerHandHeld,
        };
        let stack_hud = build_stack_and_priority_hud(&default_req, &[], &[]).ok();
        Self {
            guidance_mode: HintGuidanceMode::NewPlayerHandHeld,
            stack_hud,
            grouping: None,
            autotap_preview: None,
            last_error: None,
            revision: 1,
            synced_revision: 0,
            update_ticks: 0,
        }
    }
}

impl TabletopHudUxState {
    /// Clears match-scoped stack, grouping, auto-tap, and error state for a fresh match.
    pub fn reset_for_new_match(&mut self) {
        let mode = self.guidance_mode;
        *self = Self::default();
        self.guidance_mode = mode;
        self.revision = 1;
        self.synced_revision = 0;
    }
}

/// Bevy `0.20.1` plugin rendering board-clarity grouping, priority markers,
/// auto-tap previews, and contextual hints via `bevy_feathers` + `bevy_ui`.
#[derive(Debug, Default, Clone, Copy)]
pub struct TabletopHudUxBevyPlugin;

impl Plugin for TabletopHudUxBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<UiTheme>() {
            app.insert_resource(UiTheme(create_dark_theme()));
        }

        app.init_resource::<TabletopHudUxState>()
            .add_message::<HudSyncPriorityEvent>()
            .add_message::<HudUpdateGroupingEvent>()
            .add_message::<HudPreviewAutoTapEvent>()
            .add_message::<HudSetGuidanceModeEvent>()
            .add_message::<HudActionErrorEvent>()
            .add_systems(Startup, spawn_tabletop_hud_root)
            .add_systems(Update, (process_hud_messages, sync_tabletop_hud_ui).chain());
    }
}

fn spawn_tabletop_hud_root(mut commands: Commands, state: Res<TabletopHudUxState>) {
    let root = commands
        .spawn((
            TabletopHudRoot,
            ThemeBackgroundColor(tokens::PANE_BODY_BG),
            ThemeBorderColor(tokens::PANE_HEADER_BORDER),
            InheritableThemeTextColor(tokens::TEXT_MAIN),
            ThemeContext(SurfaceLevel::Higher),
            Node {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                row_gap: px(4.0),
                padding: UiRect::all(px(8.0)),
                ..Default::default()
            },
        ))
        .id();

    commands.spawn((
        ChildOf(root),
        TabletopHudHeaderText,
        Text::new(format_hud_header(&state)),
    ));
}

fn format_hud_header(state: &TabletopHudUxState) -> String {
    let stack_len = state
        .stack_hud
        .as_ref()
        .map_or(0, |h| h.visualizer_entries.len());
    let grouped_tokens = state
        .grouping
        .as_ref()
        .map_or(0, |g| g.input_permanent_count);
    let mode = match state.guidance_mode {
        HintGuidanceMode::NewPlayerHandHeld => "HandHeld",
        HintGuidanceMode::ExperiencedMinimal => "Minimal",
    };
    format!("Tabletop HUD | Mode: {mode} | Stack: {stack_len} | Permanents: {grouped_tokens}")
}

fn process_hud_messages(
    mut state: ResMut<TabletopHudUxState>,
    mut priority_events: MessageReader<HudSyncPriorityEvent>,
    mut grouping_events: MessageReader<HudUpdateGroupingEvent>,
    mut autotap_events: MessageReader<HudPreviewAutoTapEvent>,
    mut mode_events: MessageReader<HudSetGuidanceModeEvent>,
    mut errors: MessageWriter<HudActionErrorEvent>,
) {
    state.update_ticks = state.update_ticks.saturating_add(1);
    let mut dirty = false;

    for ev in mode_events.read() {
        if state.guidance_mode != ev.mode {
            state.guidance_mode = ev.mode;
            dirty = true;
        }
    }

    for ev in priority_events.read() {
        let mut req = ev.request.clone();
        req.hint_mode = state.guidance_mode;
        match build_stack_and_priority_hud(&req, &ev.stack_entries, &ev.legal_actions) {
            Ok(hud) => {
                state.stack_hud = Some(hud);
                state.last_error = None;
                dirty = true;
            }
            Err(err) => {
                let message = sanitize_ascii_bounded(&err.to_string(), MAX_HUD_TEXT_BYTES);
                state.last_error = Some(message.clone());
                errors.write(HudActionErrorEvent { message });
            }
        }
    }

    for ev in grouping_events.read() {
        match group_board_permanents(&ev.permanents) {
            Ok(grouping) => {
                state.grouping = Some(grouping);
                state.last_error = None;
                dirty = true;
            }
            Err(err) => {
                let message = sanitize_ascii_bounded(&err.to_string(), MAX_HUD_TEXT_BYTES);
                state.last_error = Some(message.clone());
                errors.write(HudActionErrorEvent { message });
            }
        }
    }

    for ev in autotap_events.read() {
        let mut planner = AutoTapPlanner::new(ev.sources.clone());
        match planner.preview_cost(&ev.cost) {
            Ok(preview) => {
                state.autotap_preview = Some(preview);
                state.last_error = None;
                dirty = true;
            }
            Err(err) => {
                let message = sanitize_ascii_bounded(&err.to_string(), MAX_HUD_TEXT_BYTES);
                state.last_error = Some(message.clone());
                errors.write(HudActionErrorEvent { message });
            }
        }
    }

    if dirty {
        state.revision = state.revision.saturating_add(1);
    }
}

#[allow(clippy::too_many_arguments)]
fn sync_tabletop_hud_ui(
    mut commands: Commands,
    mut state: ResMut<TabletopHudUxState>,
    roots: Query<Entity, With<TabletopHudRoot>>,
    mut headers: Query<&mut Text, With<TabletopHudHeaderText>>,
    old_priority: Query<Entity, With<PriorityMarkerBadge>>,
    old_groups: Query<Entity, With<GroupedStackBadge>>,
    old_autotap: Query<Entity, With<AutoTapPreviewBadge>>,
    old_hints: Query<Entity, With<ContextualHintBanner>>,
) {
    if state.synced_revision == state.revision {
        return;
    }
    let Some(root) = roots.iter().next() else {
        return;
    };

    for mut header in &mut headers {
        header.0 = format_hud_header(&state);
    }

    for entity in old_priority
        .iter()
        .chain(old_groups.iter())
        .chain(old_autotap.iter())
        .chain(old_hints.iter())
    {
        commands.entity(entity).despawn();
    }

    if let Some(hud) = &state.stack_hud {
        for marker in &hud.priority_markers {
            commands.spawn((
                ChildOf(root),
                PriorityMarkerBadge {
                    player_id: marker.player_id,
                    has_priority: marker.has_priority,
                },
                Text::new(format!("P{}: {}", marker.player_id.0, marker.badge_text)),
            ));
        }
        for hint in &hud.contextual_hints {
            commands.spawn((
                ChildOf(root),
                ContextualHintBanner {
                    action_id: hint.action_id.clone(),
                    priority_rank: hint.priority_rank,
                },
                Text::new(sanitize_ascii_bounded(
                    &format!("[{}] {}", hint.headline, hint.explanation),
                    MAX_HUD_TEXT_BYTES,
                )),
            ));
        }
    }

    if let Some(grouping) = &state.grouping {
        for stack in &grouping.stacks {
            commands.spawn((
                ChildOf(root),
                GroupedStackBadge {
                    stack_key: stack.stack_key.clone(),
                    total_count: stack.total_count,
                },
                Text::new(sanitize_ascii_bounded(
                    &format!("{} {}", stack.display_name, stack.total_badge),
                    MAX_HUD_TEXT_BYTES,
                )),
            ));
        }
    }

    if let Some(preview) = &state.autotap_preview {
        commands.spawn((
            ChildOf(root),
            AutoTapPreviewBadge {
                tapped_source_count: preview.assignments.len(),
                total_life_cost: preview.total_life_cost,
            },
            Text::new(format!(
                "AutoTap: {} sources | {} life",
                preview.assignments.len(),
                preview.total_life_cost
            )),
        ));
    }

    state.synced_revision = state.revision;
}
