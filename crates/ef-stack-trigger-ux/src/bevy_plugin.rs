//! Opt-in Bevy `0.20.1` plugin wiring [`StackPriorityController`] to a
//! `bevy_ui` + `bevy_feathers` + `bevy_picking` interactive stack tower HUD.

use bevy::app::{App, Plugin, Startup, Update};
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::observer::On;
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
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

use crate::controller::StackPriorityController;
use crate::priority::{LegalActionAvailability, PhaseId, PriorityHoldMode};
use crate::types::{SeatId, StackItemId, StackItemInput, StackTowerSnapshot};

/// Root marker component for the Feathers-styled stack tower HUD container.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct StackTowerRoot;

/// Marker component for the HUD header text entity displaying stack count and priority mode.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct StackHeaderText;

/// Marker component attached to each spawned stack item UI row.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct StackItemRow {
    /// Stack item identifier corresponding to [`StackItemId`].
    pub item_id: StackItemId,
    /// Depth from the top of the LIFO stack (`0` resolves next).
    pub depth_from_top: usize,
}

/// Marker component for the interactive "Resolve Top" HUD button.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct StackResolveButton;

/// Marker component for an interactive priority hold-mode toggle button.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StackPriorityToggleButton {
    /// Hold mode activated when this button is clicked.
    pub mode: PriorityHoldMode,
}

/// ECS message pushing a spell or ability onto the interactive stack tower.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct StackPushItemEvent {
    /// Stack item payload to push onto the LIFO stack.
    pub input: StackItemInput,
}

/// ECS message resolving and popping the top stack item.
#[derive(Message, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StackResolveTopEvent;

/// ECS message changing the active priority hold mode.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StackSetHoldModeEvent {
    /// Requested priority hold mode.
    pub mode: PriorityHoldMode,
}

/// ECS message emitted when a requested stack action fails validation.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct StackActionErrorEvent {
    /// Human-readable error message from [`StackUxError`](crate::StackUxError).
    pub message: String,
}

/// Bevy ECS resource wrapping [`StackPriorityController`] and derived UI state.
#[derive(Resource, Debug, Clone)]
pub struct StackTriggerHudState {
    /// Authoritative stack and priority UX controller.
    pub controller: StackPriorityController,
    /// Legal actions available to the viewer for response indicators.
    pub legal_actions: LegalActionAvailability,
    /// Latest deterministic LIFO stack tower snapshot.
    pub snapshot: StackTowerSnapshot,
    /// Stack item currently hovered via `bevy_picking`.
    pub hovered_item_id: Option<StackItemId>,
    /// Stack item most recently clicked/selected via `bevy_picking`.
    pub selected_item_id: Option<StackItemId>,
    /// Last validation error encountered while applying an action.
    pub last_error: Option<String>,
    /// Monotonic counter bumped whenever the UI tree must synchronize.
    pub revision: u64,
    /// Revision last materialized into Bevy UI entities.
    pub synced_revision: u64,
    /// Total `Update` ticks processed.
    pub update_ticks: u64,
}

impl Default for StackTriggerHudState {
    fn default() -> Self {
        let controller = StackPriorityController::new(SeatId(0), SeatId(0), PhaseId::FirstMain);
        let legal_actions = LegalActionAvailability::HasInstantSpeedAction;
        let snapshot = controller.stack_snapshot(legal_actions);
        Self {
            controller,
            legal_actions,
            snapshot,
            hovered_item_id: None,
            selected_item_id: None,
            last_error: None,
            revision: 1,
            synced_revision: 0,
            update_ticks: 0,
        }
    }
}

impl StackTriggerHudState {
    /// Recomputes `snapshot` and marks the HUD tree dirty for the next sync pass.
    pub fn refresh_snapshot(&mut self) {
        self.snapshot = self.controller.stack_snapshot(self.legal_actions);
        self.revision = self.revision.saturating_add(1);
    }

    /// Formats the compact header status line displayed in [`StackHeaderText`].
    #[must_use]
    pub fn header_label(&self) -> String {
        let mode = self.controller.priority_prefs().mode();
        format!(
            "Stack ({}) | Mode: {mode:?} | Respond: {}",
            self.snapshot.total_items, self.snapshot.can_viewer_respond
        )
    }
}

/// Bevy `0.20.1` plugin registering the Feathers-themed stack tower HUD and
/// `bevy_picking` pointer hover/click observers over [`StackPriorityController`].
#[derive(Debug, Default, Clone, Copy)]
pub struct StackTriggerHudBevyPlugin;

impl Plugin for StackTriggerHudBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<UiTheme>() {
            app.insert_resource(UiTheme(create_dark_theme()));
        }
        if !app.world().contains_resource::<StackTriggerHudState>() {
            app.init_resource::<StackTriggerHudState>();
        }

        app.add_message::<StackPushItemEvent>()
            .add_message::<StackResolveTopEvent>()
            .add_message::<StackSetHoldModeEvent>()
            .add_message::<StackActionErrorEvent>()
            .add_observer(on_stack_item_pointer_over)
            .add_observer(on_stack_item_pointer_out)
            .add_observer(on_stack_item_pointer_click)
            .add_observer(on_resolve_button_click)
            .add_observer(on_priority_toggle_click)
            .add_systems(Startup, spawn_stack_hud_root)
            .add_systems(
                Update,
                (
                    apply_stack_push_events,
                    apply_stack_resolve_events,
                    apply_stack_hold_mode_events,
                    sync_stack_hud_ui,
                )
                    .chain(),
            );
    }
}

fn spawn_stack_hud_root(
    mut commands: Commands,
    existing: Query<Entity, With<StackTowerRoot>>,
    state: Res<StackTriggerHudState>,
) {
    if !existing.is_empty() {
        return;
    }

    let root = commands
        .spawn((
            StackTowerRoot,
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
            BackgroundColor(Color::srgb(0.11, 0.12, 0.15)),
            BorderColor::all(Color::srgb(0.28, 0.30, 0.36)),
            ThemeBackgroundColor(tokens::PANE_BODY_BG),
            ThemeBorderColor(tokens::PANE_HEADER_BORDER),
            InheritableThemeTextColor(tokens::TEXT_MAIN),
            ThemeContext(SurfaceLevel::Higher),
        ))
        .id();

    commands.spawn((
        ChildOf(root),
        StackHeaderText,
        Text::new(state.header_label()),
        Node::default(),
    ));

    commands.spawn((
        ChildOf(root),
        StackResolveButton,
        Button,
        ButtonVariant::Primary,
        Hovered::default(),
        Node {
            display: Display::Flex,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(px(8)),
            border_radius: RoundedCorners::All.to_border_radius(4.0),
            ..Default::default()
        },
        BackgroundColor(Color::srgb(0.20, 0.44, 0.78)),
        ThemeBackgroundColor(tokens::BUTTON_PRIMARY_BG),
        InheritableThemeTextColor(tokens::BUTTON_PRIMARY_TEXT),
        Text::new("Resolve Top"),
    ));

    for mode in [
        PriorityHoldMode::Normal,
        PriorityHoldMode::FullControlThisPhase,
        PriorityHoldMode::HoldFullControl,
        PriorityHoldMode::PassTurn,
    ] {
        commands.spawn((
            ChildOf(root),
            StackPriorityToggleButton { mode },
            Button,
            ButtonVariant::selected(state.controller.priority_prefs().mode() == mode),
            Hovered::default(),
            Node {
                display: Display::Flex,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                padding: UiRect::horizontal(px(8)),
                border_radius: RoundedCorners::All.to_border_radius(4.0),
                ..Default::default()
            },
            BackgroundColor(Color::srgb(0.18, 0.20, 0.25)),
            ThemeBackgroundColor(tokens::BUTTON_BG),
            InheritableThemeTextColor(tokens::BUTTON_TEXT),
            Text::new(format!("{mode:?}")),
        ));
    }
}

fn on_stack_item_pointer_over(
    event: On<PointerOver>,
    rows: Query<&StackItemRow>,
    mut state: ResMut<StackTriggerHudState>,
) {
    let Ok(row) = rows.get(event.entity) else {
        return;
    };
    state.hovered_item_id = Some(row.item_id);
    state.revision = state.revision.saturating_add(1);
}

fn on_stack_item_pointer_out(
    event: On<PointerOut>,
    rows: Query<&StackItemRow>,
    mut state: ResMut<StackTriggerHudState>,
) {
    let Ok(row) = rows.get(event.entity) else {
        return;
    };
    if state.hovered_item_id == Some(row.item_id) {
        state.hovered_item_id = None;
        state.revision = state.revision.saturating_add(1);
    }
}

fn on_stack_item_pointer_click(
    event: On<PointerClick>,
    rows: Query<&StackItemRow>,
    mut state: ResMut<StackTriggerHudState>,
) {
    let Ok(row) = rows.get(event.entity) else {
        return;
    };
    state.selected_item_id = Some(row.item_id);
    state.revision = state.revision.saturating_add(1);
}

fn on_resolve_button_click(
    event: On<PointerClick>,
    buttons: Query<(), With<StackResolveButton>>,
    mut state: ResMut<StackTriggerHudState>,
    mut errors: MessageWriter<StackActionErrorEvent>,
) {
    if buttons.get(event.entity).is_err() {
        return;
    }
    match state.controller.pop_resolve() {
        Ok(_) => {
            state.last_error = None;
            state.selected_item_id = None;
            state.refresh_snapshot();
        }
        Err(err) => {
            let message = err.to_string();
            state.last_error = Some(message.clone());
            errors.write(StackActionErrorEvent { message });
        }
    }
}

fn on_priority_toggle_click(
    event: On<PointerClick>,
    buttons: Query<&StackPriorityToggleButton>,
    mut state: ResMut<StackTriggerHudState>,
) {
    let Ok(btn) = buttons.get(event.entity) else {
        return;
    };
    state.controller.priority_prefs_mut().set_mode(btn.mode);
    state.refresh_snapshot();
}

fn apply_stack_push_events(
    mut events: MessageReader<StackPushItemEvent>,
    mut state: ResMut<StackTriggerHudState>,
) {
    state.update_ticks = state.update_ticks.saturating_add(1);
    let mut dirty = false;
    for event in events.read() {
        let _ = state.controller.push_item(event.input.clone());
        state.last_error = None;
        dirty = true;
    }
    if dirty {
        state.refresh_snapshot();
    }
}

fn apply_stack_resolve_events(
    mut events: MessageReader<StackResolveTopEvent>,
    mut state: ResMut<StackTriggerHudState>,
    mut errors: MessageWriter<StackActionErrorEvent>,
) {
    let mut dirty = false;
    for _ in events.read() {
        match state.controller.pop_resolve() {
            Ok(_) => {
                state.last_error = None;
                state.selected_item_id = None;
                dirty = true;
            }
            Err(err) => {
                let message = err.to_string();
                state.last_error = Some(message.clone());
                errors.write(StackActionErrorEvent { message });
            }
        }
    }
    if dirty {
        state.refresh_snapshot();
    }
}

fn apply_stack_hold_mode_events(
    mut events: MessageReader<StackSetHoldModeEvent>,
    mut state: ResMut<StackTriggerHudState>,
) {
    let mut dirty = false;
    for event in events.read() {
        state.controller.priority_prefs_mut().set_mode(event.mode);
        dirty = true;
    }
    if dirty {
        state.refresh_snapshot();
    }
}

fn sync_stack_hud_ui(
    mut commands: Commands,
    mut state: ResMut<StackTriggerHudState>,
    roots: Query<Entity, With<StackTowerRoot>>,
    existing_rows: Query<Entity, With<StackItemRow>>,
    mut header: Query<&mut Text, With<StackHeaderText>>,
    mut toggles: Query<(&StackPriorityToggleButton, &mut ButtonVariant)>,
) {
    if state.synced_revision == state.revision {
        return;
    }

    for mut text in &mut header {
        text.0 = state.header_label();
    }

    let current_mode = state.controller.priority_prefs().mode();
    for (toggle, mut variant) in &mut toggles {
        *variant = ButtonVariant::selected(toggle.mode == current_mode);
    }

    if let Some(root) = roots.iter().next() {
        for entity in &existing_rows {
            commands.entity(entity).despawn();
        }
        // Display top-of-stack first (LIFO visual tower order).
        for item in state.snapshot.items.iter().rev() {
            let is_selected = state.selected_item_id == Some(item.item_id);
            let is_hovered = state.hovered_item_id == Some(item.item_id);
            let bg = if is_selected {
                Color::srgb(0.24, 0.36, 0.56)
            } else if is_hovered {
                Color::srgb(0.19, 0.23, 0.30)
            } else if item.resolves_next {
                Color::srgb(0.22, 0.19, 0.12)
            } else {
                Color::srgb(0.14, 0.15, 0.19)
            };
            commands.spawn((
                ChildOf(root),
                StackItemRow {
                    item_id: item.item_id,
                    depth_from_top: item.depth_from_top,
                },
                Hovered::default(),
                Node {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    padding: UiRect::all(px(4)),
                    border_radius: RoundedCorners::All.to_border_radius(3.0),
                    ..Default::default()
                },
                BackgroundColor(bg),
                ThemeBackgroundColor(tokens::PANE_HEADER_BG),
                InheritableThemeTextColor(tokens::TEXT_MAIN),
                Text::new(format!(
                    "#{} {} ({:?}){}",
                    item.item_id.0,
                    item.source_name,
                    item.kind,
                    if item.resolves_next { " [NEXT]" } else { "" }
                )),
            ));
        }
    }

    state.synced_revision = state.revision;
}
