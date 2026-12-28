//! Opt-in Bevy `0.20.1` plugin wiring auto-tap planning, priority stop toggles,
//! combat/stack previews, and adaptive tooltips to `bevy_feathers` and `bevy_picking`.

use bevy::app::{App, Plugin, Startup, Update};
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::observer::On;
use bevy::ecs::query::{With, Without};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::feathers::controls::ButtonVariant;
use bevy::feathers::dark_theme::create_dark_theme;
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::feathers::theme::{
    InheritableThemeTextColor, SurfaceLevel, ThemeBackgroundColor, ThemeBorderColor, ThemeContext,
    UiTheme,
};
use bevy::feathers::tokens;
use bevy::picking::events::{PointerClick, PointerOut, PointerOver};
use bevy::picking::hover::Hovered;
use bevy::ui::widget::Text;
use bevy::ui::{
    AlignItems, BackgroundColor, BorderColor, Display, FlexDirection, JustifyContent, Node, UiRect,
    px,
};
use bevy::ui_widgets::Button;
use ef_mtg_rules::{ActionLegality, ManaCost, ObjectId};
use ef_mtg_tutorial::GuidanceLevel;

use crate::{
    CombatPreviewCreature, CombatPreviewSummary, ControlMode, ManaSourceSpec, PriorityStopConfig,
    StackPreviewEntry, UiTooltipCard, auto_tap_for_cost, build_action_tooltip,
    preview_combat_outcome,
};

/// Ordered [`Update`] sets registered by [`ArenaUxBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArenaUxSystemSet {
    /// Apply auto-tap, priority-stop, preview, and tooltip events.
    ApplyEvents,
    /// Materialize updated Feathers tooltip and preview UI nodes.
    SyncUi,
}

/// Root marker component for the Feathers-styled Arena UX brain overlay.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ArenaUxHudRoot;

/// Marker component for the Full Control / Smart Pass toggle button.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ArenaUxControlModeButton;

/// Marker component for the active priority-stop / auto-tap summary line.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ArenaUxSummaryText;

/// Marker component for the active adaptive tooltip card text node.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ArenaUxTooltipNode;

/// Marker component attached to pickable mana-source preview chips.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArenaUxManaSourceChip {
    /// Permanent object ID represented by this chip.
    pub object_id: ObjectId,
    /// Whether this source is currently locked out of auto-tapping.
    pub locked: bool,
    /// Whether the latest [`crate::TapPlan`] selected this source.
    pub will_tap: bool,
}

/// ECS message computing a deterministic auto-tap plan for a mana cost.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct ComputeAutoTapEvent {
    /// Available mana-producing permanents.
    pub sources: Vec<ManaSourceSpec>,
    /// Cost to satisfy.
    pub cost: ManaCost,
    /// Manually locked object IDs that the auto-tapper must respect.
    pub locked_sources: Vec<ObjectId>,
}

/// ECS message replacing the active [`PriorityStopConfig`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct UpdatePriorityStopsEvent {
    /// Updated stop and smart-pass policy configuration.
    pub config: PriorityStopConfig,
}

/// ECS message computing a non-mutating combat damage preview.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct UpdateCombatPreviewEvent {
    /// Attacking creature snapshot.
    pub attacker: CombatPreviewCreature,
    /// Ordered blockers assigned to `attacker`.
    pub blockers: Vec<CombatPreviewCreature>,
}

/// ECS message replacing the cached LIFO stack preview rows.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct UpdateStackPreviewEvent {
    /// Top-down preview rows generated via [`crate::preview_stack`].
    pub entries: Vec<StackPreviewEntry>,
}

/// ECS message building and surfacing an adaptive [`UiTooltipCard`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct ShowActionTooltipEvent {
    /// Player-facing action label.
    pub action_label: String,
    /// Rule-backed legality verdict.
    pub legality: ActionLegality,
    /// Active onboarding guidance tier.
    pub guidance: GuidanceLevel,
}

/// ECS resource owning the Arena UX brain state, previews, tooltip, and picking selections.
#[derive(Resource, Debug, Clone)]
pub struct ArenaUxState {
    /// Active priority stop configuration.
    pub priority_config: PriorityStopConfig,
    /// Available mana sources reflected as pickable chips.
    pub mana_sources: Vec<ManaSourceSpec>,
    /// Locked mana source object IDs.
    pub locked_sources: Vec<ObjectId>,
    /// Sources selected by the latest successful auto-tap plan.
    pub planned_tap_sources: Vec<ObjectId>,
    /// Latest combat preview outcome, if computed.
    pub combat_preview: Option<CombatPreviewSummary>,
    /// Latest stack preview rows.
    pub stack_preview: Vec<StackPreviewEntry>,
    /// Active adaptive tooltip card, if shown.
    pub active_tooltip: Option<UiTooltipCard>,
    /// Currently hovered mana source chip via `bevy_picking`.
    pub hovered_source: Option<ObjectId>,
    /// Currently selected mana source chip via `bevy_picking`.
    pub selected_source: Option<ObjectId>,
    /// Last auto-tap validation error, if any.
    pub last_error: Option<String>,
    /// Monotonic revision counter driving UI rebuilds.
    pub revision: u64,
    /// Last revision materialized into Bevy UI nodes.
    pub synced_revision: u64,
}

impl Default for ArenaUxState {
    fn default() -> Self {
        Self {
            priority_config: PriorityStopConfig::default(),
            mana_sources: Vec::new(),
            locked_sources: Vec::new(),
            planned_tap_sources: Vec::new(),
            combat_preview: None,
            stack_preview: Vec::new(),
            active_tooltip: None,
            hovered_source: None,
            selected_source: None,
            last_error: None,
            revision: 1,
            synced_revision: 0,
        }
    }
}

impl ArenaUxState {
    /// Formats the compact Arena UX summary line.
    #[must_use]
    pub fn summary_label(&self) -> String {
        let mode = match self.priority_config.control_mode {
            ControlMode::SmartPass => "SmartPass",
            ControlMode::FullControl => "FullControl",
        };
        let combat = self
            .combat_preview
            .as_ref()
            .map(|c| {
                format!(
                    "Dmg: {} | Dying: {}",
                    c.attacker_damage_to_defending_player,
                    c.creatures_dying.len()
                )
            })
            .unwrap_or_else(|| "Dmg: -".to_owned());
        format!(
            "Arena UX | Mode: {mode} | AutoTap: {} | Stack: {} | {combat}",
            self.planned_tap_sources.len(),
            self.stack_preview.len()
        )
    }

    /// Formats the active tooltip text line.
    #[must_use]
    pub fn tooltip_label(&self) -> String {
        match &self.active_tooltip {
            Some(card) if !card.cr_citation.is_empty() => {
                format!("{} ({}) - {}", card.headline, card.cr_citation, card.body)
            }
            Some(card) => format!("{} - {}", card.headline, card.body),
            None => "Tooltip: Idle".to_owned(),
        }
    }
}

/// Opt-in Bevy `0.20.1` plugin exposing the Arena UX brain with `bevy_feathers`
/// chrome and `bevy_picking` interactive source/control observers.
#[derive(Debug, Default, Clone, Copy)]
pub struct ArenaUxBevyPlugin;

impl Plugin for ArenaUxBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<UiTheme>() {
            app.insert_resource(UiTheme(create_dark_theme()));
        }
        if !app.world().contains_resource::<ArenaUxState>() {
            app.init_resource::<ArenaUxState>();
        }

        app.add_message::<ComputeAutoTapEvent>()
            .add_message::<UpdatePriorityStopsEvent>()
            .add_message::<UpdateCombatPreviewEvent>()
            .add_message::<UpdateStackPreviewEvent>()
            .add_message::<ShowActionTooltipEvent>()
            .add_observer(on_control_mode_click)
            .add_observer(on_source_chip_over)
            .add_observer(on_source_chip_out)
            .add_observer(on_source_chip_click)
            .configure_sets(
                Update,
                ArenaUxSystemSet::ApplyEvents.before(ArenaUxSystemSet::SyncUi),
            )
            .add_systems(Startup, spawn_arena_ux_hud)
            .add_systems(
                Update,
                apply_arena_ux_events.in_set(ArenaUxSystemSet::ApplyEvents),
            )
            .add_systems(Update, sync_arena_ux_ui.in_set(ArenaUxSystemSet::SyncUi));
    }
}

fn spawn_arena_ux_hud(
    mut commands: Commands,
    existing: Query<Entity, With<ArenaUxHudRoot>>,
    state: Res<ArenaUxState>,
) {
    if !existing.is_empty() {
        return;
    }

    let root = commands
        .spawn((
            ArenaUxHudRoot,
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
            BackgroundColor(Color::srgb(0.10, 0.11, 0.15)),
            BorderColor::all(Color::srgb(0.30, 0.32, 0.40)),
            ThemeBackgroundColor(tokens::PANE_BODY_BG),
            ThemeBorderColor(tokens::PANE_HEADER_BORDER),
            InheritableThemeTextColor(tokens::TEXT_MAIN),
            ThemeContext(SurfaceLevel::Higher),
        ))
        .id();

    commands.spawn((
        ChildOf(root),
        ArenaUxSummaryText,
        Text::new(state.summary_label()),
        Node::default(),
    ));

    commands.spawn((
        ChildOf(root),
        ArenaUxTooltipNode,
        Text::new(state.tooltip_label()),
        Node::default(),
    ));

    commands.spawn((
        ChildOf(root),
        ArenaUxControlModeButton,
        Button,
        ButtonVariant::Normal,
        Hovered::default(),
        Node {
            display: Display::Flex,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(px(8)),
            border_radius: RoundedCorners::All.to_border_radius(4.0),
            ..Default::default()
        },
        BackgroundColor(Color::srgb(0.22, 0.32, 0.48)),
        ThemeBackgroundColor(tokens::BUTTON_PRIMARY_BG),
        InheritableThemeTextColor(tokens::BUTTON_PRIMARY_TEXT),
        Text::new("Toggle Full Control"),
    ));
}

fn on_control_mode_click(
    event: On<PointerClick>,
    buttons: Query<(), With<ArenaUxControlModeButton>>,
    mut state: ResMut<ArenaUxState>,
) {
    if buttons.get(event.entity).is_err() {
        return;
    }
    state.priority_config.control_mode = match state.priority_config.control_mode {
        ControlMode::SmartPass => ControlMode::FullControl,
        ControlMode::FullControl => ControlMode::SmartPass,
    };
    state.revision = state.revision.saturating_add(1);
}

fn on_source_chip_over(
    event: On<PointerOver>,
    chips: Query<&ArenaUxManaSourceChip>,
    mut state: ResMut<ArenaUxState>,
) {
    let Ok(chip) = chips.get(event.entity) else {
        return;
    };
    state.hovered_source = Some(chip.object_id);
    state.revision = state.revision.saturating_add(1);
}

fn on_source_chip_out(
    event: On<PointerOut>,
    chips: Query<&ArenaUxManaSourceChip>,
    mut state: ResMut<ArenaUxState>,
) {
    let Ok(chip) = chips.get(event.entity) else {
        return;
    };
    if state.hovered_source == Some(chip.object_id) {
        state.hovered_source = None;
        state.revision = state.revision.saturating_add(1);
    }
}

fn on_source_chip_click(
    event: On<PointerClick>,
    chips: Query<&ArenaUxManaSourceChip>,
    mut state: ResMut<ArenaUxState>,
) {
    let Ok(chip) = chips.get(event.entity) else {
        return;
    };
    state.selected_source = Some(chip.object_id);
    if let Some(pos) = state
        .locked_sources
        .iter()
        .position(|id| *id == chip.object_id)
    {
        let _ = state.locked_sources.remove(pos);
    } else {
        state.locked_sources.push(chip.object_id);
    }
    state.revision = state.revision.saturating_add(1);
}

fn apply_arena_ux_events(
    mut auto_tap: MessageReader<ComputeAutoTapEvent>,
    mut stops: MessageReader<UpdatePriorityStopsEvent>,
    mut combat: MessageReader<UpdateCombatPreviewEvent>,
    mut stack: MessageReader<UpdateStackPreviewEvent>,
    mut tooltip: MessageReader<ShowActionTooltipEvent>,
    mut state: ResMut<ArenaUxState>,
) {
    let mut dirty = false;

    for ev in auto_tap.read() {
        state.mana_sources.clone_from(&ev.sources);
        state.locked_sources.clone_from(&ev.locked_sources);
        match auto_tap_for_cost(&ev.sources, &ev.cost, &ev.locked_sources) {
            Ok(plan) => {
                state.planned_tap_sources = plan.tapped_sources;
                state.last_error = None;
            }
            Err(err) => {
                state.planned_tap_sources.clear();
                state.last_error = Some(err.to_string());
            }
        }
        dirty = true;
    }

    for ev in stops.read() {
        state.priority_config = ev.config.clone();
        dirty = true;
    }

    for ev in combat.read() {
        state.combat_preview = Some(preview_combat_outcome(&ev.attacker, &ev.blockers));
        dirty = true;
    }

    for ev in stack.read() {
        state.stack_preview.clone_from(&ev.entries);
        dirty = true;
    }

    for ev in tooltip.read() {
        state.active_tooltip = Some(build_action_tooltip(
            &ev.action_label,
            &ev.legality,
            ev.guidance,
        ));
        dirty = true;
    }

    if dirty {
        state.revision = state.revision.saturating_add(1);
    }
}

fn sync_arena_ux_ui(
    mut commands: Commands,
    mut state: ResMut<ArenaUxState>,
    roots: Query<Entity, With<ArenaUxHudRoot>>,
    existing_chips: Query<Entity, With<ArenaUxManaSourceChip>>,
    mut summary: Query<&mut Text, (With<ArenaUxSummaryText>, Without<ArenaUxTooltipNode>)>,
    mut tooltip: Query<&mut Text, (With<ArenaUxTooltipNode>, Without<ArenaUxSummaryText>)>,
) {
    if state.synced_revision == state.revision {
        return;
    }

    let summary_label = state.summary_label();
    let tooltip_label = state.tooltip_label();
    for mut text in &mut summary {
        text.0.clone_from(&summary_label);
    }
    for mut text in &mut tooltip {
        text.0.clone_from(&tooltip_label);
    }

    if let Some(root) = roots.iter().next() {
        for entity in &existing_chips {
            commands.entity(entity).despawn();
        }
        for source in &state.mana_sources {
            let locked = state.locked_sources.contains(&source.object_id);
            let will_tap = state.planned_tap_sources.contains(&source.object_id);
            let bg = if locked {
                Color::srgb(0.36, 0.16, 0.16)
            } else if will_tap {
                Color::srgb(0.18, 0.34, 0.24)
            } else {
                Color::srgb(0.14, 0.15, 0.20)
            };
            commands.spawn((
                ChildOf(root),
                ArenaUxManaSourceChip {
                    object_id: source.object_id,
                    locked,
                    will_tap,
                },
                Hovered::default(),
                Node {
                    display: Display::Flex,
                    padding: UiRect::all(px(3)),
                    border_radius: RoundedCorners::All.to_border_radius(3.0),
                    ..Default::default()
                },
                BackgroundColor(bg),
                ThemeBackgroundColor(tokens::PANE_HEADER_BG),
                InheritableThemeTextColor(tokens::TEXT_MAIN),
                Text::new(format!(
                    "Source #{}{}{}",
                    source.object_id.0,
                    if locked { " [LOCKED]" } else { "" },
                    if will_tap { " [TAP]" } else { "" }
                )),
            ));
        }
    }

    state.synced_revision = state.revision;
}
