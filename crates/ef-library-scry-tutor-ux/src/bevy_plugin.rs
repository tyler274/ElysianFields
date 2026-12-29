//! Opt-in Bevy `0.20.1` plugin wiring [`LibraryModalController`] to a
//! `bevy_ui` + `bevy_feathers` + `bevy_picking` strictly seat-redacted modal HUD.

use bevy::app::{App, Plugin, Startup, Update};
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::{Message, MessageReader};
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

use crate::cascade::CascadeHitChoice;
use crate::controller::{LibraryModalController, ModalViewForSeat};
use crate::tutor::{TutorDestination, TutorPredicate};
use crate::types::{LibraryCard, ModalCardSlot, SeatId};

/// Root marker component for the Feathers-styled library modal container.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LibraryModalRoot;

/// Marker component for the modal header text line.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LibraryModalHeaderText;

/// Marker component attached to each displayed card slot node.
///
/// Redacted slots carry `card_id: None` and `is_redacted: true` so hidden opponent
/// card identities never leak into ECS components.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct LibraryCardSlotNode {
    /// Card identifier for visible slots; always `None` for redacted opponent slots.
    pub card_id: Option<String>,
    /// True when rendered as an opaque card back due to seat redaction.
    pub is_redacted: bool,
    /// Display slot index.
    pub slot_index: usize,
}

/// Marker component for the Commit / Confirm interactive button.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LibraryCommitButton;

/// Marker component for the CR 701.19b FailToFind interactive button.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LibraryFailToFindButton;

/// ECS message opening a Scry N modal.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct LibraryOpenScryEvent {
    pub owner_seat: SeatId,
    pub source_effect: String,
    pub top_cards: Vec<LibraryCard>,
}

/// ECS message opening a Surveil N modal.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct LibraryOpenSurveilEvent {
    pub owner_seat: SeatId,
    pub source_effect: String,
    pub top_cards: Vec<LibraryCard>,
}

/// ECS message opening a London Mulligan bottom-N modal.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct LibraryOpenMulliganEvent {
    pub owner_seat: SeatId,
    pub opening_hand: Vec<LibraryCard>,
    pub mulligan_count: usize,
}

/// ECS message opening a searchable Tutor modal.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct LibraryOpenTutorEvent {
    pub owner_seat: SeatId,
    pub source_effect: String,
    pub library_cards: Vec<LibraryCard>,
    pub predicate: TutorPredicate,
    pub destination: TutorDestination,
    pub reveal_to_opponents: bool,
}

/// ECS message opening a Cascade / top-deck reveal strip modal.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct LibraryOpenCascadeEvent {
    pub owner_seat: SeatId,
    pub source_spell_name: String,
    pub cascade_mv: u8,
    pub library_top_down: Vec<LibraryCard>,
    pub shuffle_seed: u64,
}

/// ECS message changing the active viewer seat for strict redaction projection.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LibrarySetViewerSeatEvent {
    pub viewer_seat: SeatId,
}

/// ECS message committing the active modal (passing `cascade_choice` if Cascade).
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LibraryCommitModalEvent {
    pub cascade_choice: Option<CascadeHitChoice>,
}

/// ECS message invoking CR 701.19b FailToFind on an active Tutor modal.
#[derive(Message, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LibraryFailToFindEvent;

/// ECS message closing any active modal without committing.
#[derive(Message, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LibraryClearModalEvent;

/// Bevy ECS resource wrapping [`LibraryModalController`] with strict seat redaction.
#[derive(Resource, Debug, Clone)]
pub struct LibraryScryTutorHudState {
    /// Authoritative modal controller.
    pub controller: LibraryModalController,
    /// Seat currently viewing the HUD (drives strict redaction via `view_for_seat`).
    pub viewer_seat: SeatId,
    /// Latest redacted seat view projected from the controller.
    pub latest_view: Option<ModalViewForSeat>,
    /// Visible card ID currently hovered via `bevy_picking`.
    pub hovered_card_id: Option<String>,
    /// Visible card ID most recently clicked via `bevy_picking`.
    pub selected_card_id: Option<String>,
    /// Last validation error string encountered during open/commit.
    pub last_error: Option<String>,
    /// Monotonic revision counter triggering UI node rebuilds.
    pub revision: u64,
    /// Revision last materialized into Bevy UI entities.
    pub synced_revision: u64,
    /// Total `Update` ticks processed.
    pub update_ticks: u64,
}

impl Default for LibraryScryTutorHudState {
    fn default() -> Self {
        Self {
            controller: LibraryModalController::new(),
            viewer_seat: 0,
            latest_view: None,
            hovered_card_id: None,
            selected_card_id: None,
            last_error: None,
            revision: 1,
            synced_revision: 0,
            update_ticks: 0,
        }
    }
}

impl LibraryScryTutorHudState {
    /// Recomputes `latest_view` strictly redacted for `viewer_seat`.
    pub fn refresh_view(&mut self) {
        self.latest_view = self.controller.view_for_seat(self.viewer_seat);
        self.revision = self.revision.saturating_add(1);
    }

    /// Formats the compact header label displayed in [`LibraryModalHeaderText`].
    #[must_use]
    pub fn header_label(&self) -> String {
        match &self.latest_view {
            None => format!("Library Modal: Idle | Viewer Seat {}", self.viewer_seat),
            Some(ModalViewForSeat::ScrySurveil(v)) => format!(
                "{:?} {} | Viewer {} | Owner: {} | Slots: {}",
                v.kind, v.source_effect, v.viewer_seat, v.is_owner, v.total_count
            ),
            Some(ModalViewForSeat::MulliganBottom(v)) => format!(
                "Mulligan Bottom {} | Selected {}/{} | Viewer {}",
                v.required_bottom, v.selected_count, v.required_bottom, v.viewer_seat
            ),
            Some(ModalViewForSeat::TutorSearch(v)) => format!(
                "Tutor: {} ({}) | Candidates: {} | Viewer {}",
                v.source_effect,
                v.predicate_label,
                v.candidates.len(),
                v.viewer_seat
            ),
            Some(ModalViewForSeat::CascadeReveal(v)) => format!(
                "Cascade {} (MV < {}) | Revealed: {} | Phase: {:?}",
                v.source_spell_name,
                v.cascade_mv,
                v.revealed_strip.len(),
                v.phase
            ),
        }
    }
}

/// Bevy `0.20.1` plugin registering the Feathers-themed, strictly seat-redacted
/// library choice and reveal modal HUD with `bevy_picking` observers.
#[derive(Debug, Default, Clone, Copy)]
pub struct LibraryScryTutorBevyPlugin;

impl Plugin for LibraryScryTutorBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<UiTheme>() {
            app.insert_resource(UiTheme(create_dark_theme()));
        }
        if !app.world().contains_resource::<LibraryScryTutorHudState>() {
            app.init_resource::<LibraryScryTutorHudState>();
        }

        app.add_message::<LibraryOpenScryEvent>()
            .add_message::<LibraryOpenSurveilEvent>()
            .add_message::<LibraryOpenMulliganEvent>()
            .add_message::<LibraryOpenTutorEvent>()
            .add_message::<LibraryOpenCascadeEvent>()
            .add_message::<LibrarySetViewerSeatEvent>()
            .add_message::<LibraryCommitModalEvent>()
            .add_message::<LibraryFailToFindEvent>()
            .add_message::<LibraryClearModalEvent>()
            .add_observer(on_slot_pointer_over)
            .add_observer(on_slot_pointer_out)
            .add_observer(on_slot_pointer_click)
            .add_observer(on_commit_button_click)
            .add_observer(on_fail_to_find_button_click)
            .add_systems(Startup, spawn_library_modal_root)
            .add_systems(
                Update,
                (
                    apply_open_events,
                    apply_control_events,
                    sync_library_modal_ui,
                )
                    .chain(),
            );
    }
}

fn spawn_library_modal_root(
    mut commands: Commands,
    existing: Query<Entity, With<LibraryModalRoot>>,
    state: Res<LibraryScryTutorHudState>,
) {
    if !existing.is_empty() {
        return;
    }

    let root = commands
        .spawn((
            LibraryModalRoot,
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
            BackgroundColor(Color::srgb(0.10, 0.11, 0.14)),
            BorderColor::all(Color::srgb(0.28, 0.30, 0.38)),
            ThemeBackgroundColor(tokens::PANE_BODY_BG),
            ThemeBorderColor(tokens::PANE_HEADER_BORDER),
            InheritableThemeTextColor(tokens::TEXT_MAIN),
            ThemeContext(SurfaceLevel::Floating),
        ))
        .id();

    commands.spawn((
        ChildOf(root),
        LibraryModalHeaderText,
        Text::new(state.header_label()),
        Node::default(),
    ));

    commands.spawn((
        ChildOf(root),
        LibraryCommitButton,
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
        Text::new("Confirm"),
    ));

    commands.spawn((
        ChildOf(root),
        LibraryFailToFindButton,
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
        BackgroundColor(Color::srgb(0.18, 0.20, 0.24)),
        ThemeBackgroundColor(tokens::BUTTON_BG),
        InheritableThemeTextColor(tokens::BUTTON_TEXT),
        Text::new("Fail to Find"),
    ));
}

fn commit_active_modal(
    state: &mut LibraryScryTutorHudState,
    cascade_choice: Option<CascadeHitChoice>,
) {
    let result = match state.controller.active_modal() {
        Some(crate::ActiveLibraryModal::ScrySurveil(_)) => {
            state.controller.commit_scry_surveil().map(|_| ())
        }
        Some(crate::ActiveLibraryModal::MulliganBottom(_)) => {
            state.controller.commit_mulligan_bottom().map(|_| ())
        }
        Some(crate::ActiveLibraryModal::TutorSearch(_)) => {
            state.controller.commit_tutor_pick().map(|_| ())
        }
        Some(crate::ActiveLibraryModal::CascadeReveal(_)) => state
            .controller
            .resolve_cascade(cascade_choice.unwrap_or(CascadeHitChoice::Decline))
            .map(|_| ()),
        None => Ok(()),
    };
    match result {
        Ok(()) => {
            state.last_error = None;
            state.hovered_card_id = None;
            state.selected_card_id = None;
        }
        Err(err) => {
            state.last_error = Some(err.to_string());
        }
    }
    state.refresh_view();
}

fn on_slot_pointer_over(
    event: On<PointerOver>,
    slots: Query<&LibraryCardSlotNode>,
    mut state: ResMut<LibraryScryTutorHudState>,
) {
    let Ok(slot) = slots.get(event.entity) else {
        return;
    };
    if slot.is_redacted {
        return;
    }
    state.hovered_card_id = slot.card_id.clone();
    state.revision = state.revision.saturating_add(1);
}

fn on_slot_pointer_out(
    event: On<PointerOut>,
    slots: Query<&LibraryCardSlotNode>,
    mut state: ResMut<LibraryScryTutorHudState>,
) {
    let Ok(slot) = slots.get(event.entity) else {
        return;
    };
    if slot.is_redacted {
        return;
    }
    if state.hovered_card_id == slot.card_id {
        state.hovered_card_id = None;
        state.revision = state.revision.saturating_add(1);
    }
}

fn on_slot_pointer_click(
    event: On<PointerClick>,
    slots: Query<&LibraryCardSlotNode>,
    mut state: ResMut<LibraryScryTutorHudState>,
) {
    let Ok(slot) = slots.get(event.entity) else {
        return;
    };
    if slot.is_redacted {
        return;
    }
    state.selected_card_id = slot.card_id.clone();
    state.revision = state.revision.saturating_add(1);
}

fn on_commit_button_click(
    event: On<PointerClick>,
    buttons: Query<(), With<LibraryCommitButton>>,
    mut state: ResMut<LibraryScryTutorHudState>,
) {
    if buttons.get(event.entity).is_err() {
        return;
    }
    commit_active_modal(&mut state, None);
}

fn on_fail_to_find_button_click(
    event: On<PointerClick>,
    buttons: Query<(), With<LibraryFailToFindButton>>,
    mut state: ResMut<LibraryScryTutorHudState>,
) {
    if buttons.get(event.entity).is_err() {
        return;
    }
    match state.controller.commit_tutor_fail_to_find() {
        Ok(_) => {
            state.last_error = None;
            state.hovered_card_id = None;
            state.selected_card_id = None;
        }
        Err(err) => {
            state.last_error = Some(err.to_string());
        }
    }
    state.refresh_view();
}

#[allow(clippy::too_many_arguments)]
fn apply_open_events(
    mut scry: MessageReader<LibraryOpenScryEvent>,
    mut surveil: MessageReader<LibraryOpenSurveilEvent>,
    mut mulligan: MessageReader<LibraryOpenMulliganEvent>,
    mut tutor: MessageReader<LibraryOpenTutorEvent>,
    mut cascade: MessageReader<LibraryOpenCascadeEvent>,
    mut state: ResMut<LibraryScryTutorHudState>,
) {
    state.update_ticks = state.update_ticks.saturating_add(1);
    let mut dirty = false;

    for ev in scry.read() {
        match state.controller.open_scry(
            ev.owner_seat,
            ev.source_effect.clone(),
            ev.top_cards.clone(),
        ) {
            Ok(()) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
        dirty = true;
    }
    for ev in surveil.read() {
        match state.controller.open_surveil(
            ev.owner_seat,
            ev.source_effect.clone(),
            ev.top_cards.clone(),
        ) {
            Ok(()) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
        dirty = true;
    }
    for ev in mulligan.read() {
        match state.controller.open_mulligan_bottom(
            ev.owner_seat,
            ev.opening_hand.clone(),
            ev.mulligan_count,
        ) {
            Ok(()) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
        dirty = true;
    }
    for ev in tutor.read() {
        match state.controller.open_tutor(
            ev.owner_seat,
            ev.source_effect.clone(),
            ev.library_cards.clone(),
            ev.predicate.clone(),
            ev.destination,
            ev.reveal_to_opponents,
        ) {
            Ok(()) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
        dirty = true;
    }
    for ev in cascade.read() {
        match state.controller.open_cascade(
            ev.owner_seat,
            ev.source_spell_name.clone(),
            ev.cascade_mv,
            ev.library_top_down.clone(),
            ev.shuffle_seed,
        ) {
            Ok(()) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
        dirty = true;
    }

    if dirty {
        state.hovered_card_id = None;
        state.selected_card_id = None;
        state.refresh_view();
    }
}

fn apply_control_events(
    mut viewer: MessageReader<LibrarySetViewerSeatEvent>,
    mut commit: MessageReader<LibraryCommitModalEvent>,
    mut fail_to_find: MessageReader<LibraryFailToFindEvent>,
    mut clear: MessageReader<LibraryClearModalEvent>,
    mut state: ResMut<LibraryScryTutorHudState>,
) {
    let mut dirty = false;
    for ev in viewer.read() {
        state.viewer_seat = ev.viewer_seat;
        state.hovered_card_id = None;
        state.selected_card_id = None;
        dirty = true;
    }
    for ev in commit.read() {
        commit_active_modal(&mut state, ev.cascade_choice);
    }
    for _ in fail_to_find.read() {
        match state.controller.commit_tutor_fail_to_find() {
            Ok(_) => {
                state.last_error = None;
                state.hovered_card_id = None;
                state.selected_card_id = None;
            }
            Err(err) => state.last_error = Some(err.to_string()),
        }
        dirty = true;
    }
    for _ in clear.read() {
        state.controller.clear();
        state.last_error = None;
        state.hovered_card_id = None;
        state.selected_card_id = None;
        dirty = true;
    }
    if dirty {
        state.refresh_view();
    }
}

fn spawn_slot_node(
    commands: &mut Commands,
    root: Entity,
    slot_index: usize,
    card_id: Option<String>,
    is_redacted: bool,
    label: String,
    highlighted: bool,
) {
    let bg = if is_redacted {
        Color::srgb(0.14, 0.14, 0.16)
    } else if highlighted {
        Color::srgb(0.24, 0.36, 0.56)
    } else {
        Color::srgb(0.15, 0.17, 0.21)
    };
    commands.spawn((
        ChildOf(root),
        LibraryCardSlotNode {
            card_id,
            is_redacted,
            slot_index,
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
        InheritableThemeTextColor(if is_redacted {
            tokens::TEXT_DIM
        } else {
            tokens::TEXT_MAIN
        }),
        Text::new(label),
    ));
}

fn sync_library_modal_ui(
    mut commands: Commands,
    mut state: ResMut<LibraryScryTutorHudState>,
    roots: Query<Entity, With<LibraryModalRoot>>,
    existing_slots: Query<Entity, With<LibraryCardSlotNode>>,
    mut header: Query<&mut Text, With<LibraryModalHeaderText>>,
) {
    if state.synced_revision == state.revision {
        return;
    }

    for mut text in &mut header {
        text.0 = state.header_label();
    }

    if let Some(root) = roots.iter().next() {
        for entity in &existing_slots {
            commands.entity(entity).despawn();
        }
        if let Some(view) = state.latest_view.clone() {
            let mut slot_index = 0usize;
            match view {
                ModalViewForSeat::ScrySurveil(v) => {
                    for slot in v.top_slots.into_iter().chain(v.secondary_slots) {
                        match slot {
                            ModalCardSlot::Visible { card } => {
                                let hl = state.selected_card_id.as_deref()
                                    == Some(card.card_id.as_str())
                                    || state.hovered_card_id.as_deref()
                                        == Some(card.card_id.as_str());
                                spawn_slot_node(
                                    &mut commands,
                                    root,
                                    slot_index,
                                    Some(card.card_id),
                                    false,
                                    card.name,
                                    hl,
                                );
                            }
                            ModalCardSlot::Hidden { back } => {
                                spawn_slot_node(
                                    &mut commands,
                                    root,
                                    slot_index,
                                    None,
                                    true,
                                    back.card_back_token,
                                    false,
                                );
                            }
                        }
                        slot_index += 1;
                    }
                }
                ModalViewForSeat::MulliganBottom(v) => {
                    for slot in v.hand_slots {
                        match slot {
                            ModalCardSlot::Visible { card } => {
                                let hl = state.selected_card_id.as_deref()
                                    == Some(card.card_id.as_str());
                                spawn_slot_node(
                                    &mut commands,
                                    root,
                                    slot_index,
                                    Some(card.card_id),
                                    false,
                                    card.name,
                                    hl,
                                );
                            }
                            ModalCardSlot::Hidden { back } => {
                                spawn_slot_node(
                                    &mut commands,
                                    root,
                                    slot_index,
                                    None,
                                    true,
                                    back.card_back_token,
                                    false,
                                );
                            }
                        }
                        slot_index += 1;
                    }
                }
                ModalViewForSeat::TutorSearch(v) => {
                    for candidate in v.candidates {
                        let hl = candidate.is_selected
                            || state.selected_card_id.as_deref()
                                == Some(candidate.card.card_id.as_str());
                        spawn_slot_node(
                            &mut commands,
                            root,
                            slot_index,
                            Some(candidate.card.card_id),
                            false,
                            format!(
                                "{}{}",
                                candidate.card.name,
                                if candidate.is_legal_target {
                                    " [LEGAL]"
                                } else {
                                    ""
                                }
                            ),
                            hl,
                        );
                        slot_index += 1;
                    }
                }
                ModalViewForSeat::CascadeReveal(v) => {
                    for card in v.revealed_strip {
                        let hl = state.selected_card_id.as_deref() == Some(card.card_id.as_str());
                        spawn_slot_node(
                            &mut commands,
                            root,
                            slot_index,
                            Some(card.card_id),
                            false,
                            card.name,
                            hl,
                        );
                        slot_index += 1;
                    }
                }
            }
        }
    }

    state.synced_revision = state.revision;
}
