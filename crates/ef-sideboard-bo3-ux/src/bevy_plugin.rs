//! Opt-in Bevy `0.20.1` plugin wiring [`Bo3SideboardController`] to a
//! `bevy_ui` + `bevy_feathers` + `bevy_picking` Best-of-3 sideboarding HUD.

use std::collections::BTreeMap;

use bevy::app::{App, Plugin, Startup, Update};
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::observer::On;
use bevy::ecs::query::{With, Without};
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

use crate::controller::Bo3SideboardController;
use crate::legality::LegalityConfig;
use crate::types::{
    CardMeta, DeckPool, GameOutcomeKind, MatchScoreSnapshot, PlayDrawChoice, SeatId,
};

/// Root marker component for the Feathers-styled Bo3 sideboard HUD.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SideboardHudRoot;

/// Marker component for the countdown timer `MM:SS` text line.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SideboardTimerText;

/// Marker component for the Game 1/2/3 scoreboard & phase text line.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SideboardScoreText;

/// Marker component attached to each interactive card row button.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct SideboardCardButton {
    /// Seat owning this card row.
    pub seat: SeatId,
    /// Canonical card name.
    pub card_name: String,
    /// Number of copies currently in this zone.
    pub count: u32,
    /// `true` for sideboard rows (clicking swaps in); `false` for mainboard rows (swaps out).
    pub in_sideboard: bool,
}

/// Marker component for the per-seat Submit button.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SideboardSubmitButton {
    pub seat: SeatId,
}

/// Marker component for the per-seat Undo button.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SideboardUndoButton {
    pub seat: SeatId,
}

/// Marker component for the per-seat Reset to Game-1 button.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SideboardResetButton {
    pub seat: SeatId,
}

/// ECS message initializing or replacing the active Bo3 match session.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SideboardInitMatchEvent {
    pub seat_a_registered: DeckPool,
    pub seat_b_registered: DeckPool,
    pub catalog: BTreeMap<String, CardMeta>,
    pub game1_chooser: SeatId,
    pub config: Option<LegalityConfig>,
    pub timer_duration_ms: Option<u64>,
}

/// ECS message swapping cards from sideboard into mainboard.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SideboardSwapInEvent {
    pub seat: SeatId,
    pub card: String,
    pub count: u32,
}

/// ECS message swapping cards from mainboard into sideboard.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SideboardSwapOutEvent {
    pub seat: SeatId,
    pub card: String,
    pub count: u32,
}

/// ECS message performing an atomic paired swap.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SideboardSwapPairEvent {
    pub seat: SeatId,
    pub out_card: String,
    pub in_card: String,
    pub count: u32,
}

/// ECS message setting or clearing a seat's declared Companion.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SideboardSetCompanionEvent {
    pub seat: SeatId,
    pub companion: Option<String>,
}

/// ECS message undoing the latest edit for `seat`.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SideboardUndoEvent {
    pub seat: SeatId,
}

/// ECS message resetting `seat` to its registered Game-1 decklist.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SideboardResetEvent {
    pub seat: SeatId,
}

/// ECS message submitting `seat`'s working decklist.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SideboardSubmitEvent {
    pub seat: SeatId,
}

/// ECS message choosing Play or Draw for the authorized seat.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SideboardChoosePlayDrawEvent {
    pub seat: SeatId,
    pub choice: PlayDrawChoice,
}

/// ECS message recording a finished game result.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SideboardRecordGameResultEvent {
    pub outcome: GameOutcomeKind,
    pub turns: u32,
    pub reason: String,
}

/// ECS message advancing the deterministic sideboard countdown timer by `delta_ms`.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SideboardTickTimerEvent {
    pub delta_ms: u64,
}

/// Bevy ECS resource wrapping [`Bo3SideboardController`] and derived UI state.
#[derive(Resource, Debug, Clone)]
pub struct SideboardBo3HudState {
    /// Active Best-of-3 sideboarding controller (`None` until initialized).
    pub controller: Option<Bo3SideboardController>,
    /// Seat whose mainboard/sideboard cards are displayed in the interactive pane.
    pub active_seat: SeatId,
    /// Card currently hovered via `bevy_picking`.
    pub hovered_card: Option<String>,
    /// Card most recently clicked via `bevy_picking`.
    pub selected_card: Option<String>,
    /// Cached scoreboard snapshot.
    pub last_score: Option<MatchScoreSnapshot>,
    /// Last validation error encountered.
    pub last_error: Option<String>,
    /// Monotonic counter triggering UI tree synchronization.
    pub revision: u64,
    /// Revision last materialized into Bevy UI entities.
    pub synced_revision: u64,
    /// Total `Update` ticks processed.
    pub update_ticks: u64,
}

impl Default for SideboardBo3HudState {
    fn default() -> Self {
        Self {
            controller: None,
            active_seat: SeatId::SeatA,
            hovered_card: None,
            selected_card: None,
            last_score: None,
            last_error: None,
            revision: 1,
            synced_revision: 0,
            update_ticks: 0,
        }
    }
}

impl SideboardBo3HudState {
    /// Refreshes cached score state and bumps the UI revision.
    pub fn mark_dirty(&mut self) {
        self.last_score = self
            .controller
            .as_ref()
            .map(Bo3SideboardController::match_score);
        self.revision = self.revision.saturating_add(1);
    }

    /// Formats the countdown timer label (`MM:SS`).
    #[must_use]
    pub fn timer_label(&self) -> String {
        match &self.controller {
            Some(ctrl) => format!("Timer: {}", ctrl.formatted_timer()),
            None => "Timer: --:--".to_owned(),
        }
    }

    /// Formats the match score and phase summary label.
    #[must_use]
    pub fn score_label(&self) -> String {
        match &self.controller {
            Some(ctrl) => {
                let s = ctrl.match_score();
                let legality = ctrl.check_legality(self.active_seat);
                format!(
                    "Bo3 G{} | A {} - {} B (D {}) | {:?} | {} Legal: {}",
                    s.current_game,
                    s.wins_seat_a,
                    s.wins_seat_b,
                    s.draws,
                    s.phase,
                    self.active_seat,
                    legality.is_legal
                )
            }
            None => "Bo3 Sideboard: Uninitialized".to_owned(),
        }
    }
}

/// Bevy `0.20.1` plugin registering the Feathers-themed Best-of-3 sideboarding HUD
/// with `bevy_picking` swap/submit/undo/reset button observers.
#[derive(Debug, Default, Clone, Copy)]
pub struct SideboardBo3BevyPlugin;

impl Plugin for SideboardBo3BevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<UiTheme>() {
            app.insert_resource(UiTheme(create_dark_theme()));
        }
        if !app.world().contains_resource::<SideboardBo3HudState>() {
            app.init_resource::<SideboardBo3HudState>();
        }

        app.add_message::<SideboardInitMatchEvent>()
            .add_message::<SideboardSwapInEvent>()
            .add_message::<SideboardSwapOutEvent>()
            .add_message::<SideboardSwapPairEvent>()
            .add_message::<SideboardSetCompanionEvent>()
            .add_message::<SideboardUndoEvent>()
            .add_message::<SideboardResetEvent>()
            .add_message::<SideboardSubmitEvent>()
            .add_message::<SideboardChoosePlayDrawEvent>()
            .add_message::<SideboardRecordGameResultEvent>()
            .add_message::<SideboardTickTimerEvent>()
            .add_observer(on_card_pointer_over)
            .add_observer(on_card_pointer_out)
            .add_observer(on_card_pointer_click)
            .add_observer(on_submit_click)
            .add_observer(on_undo_click)
            .add_observer(on_reset_click)
            .add_systems(Startup, spawn_sideboard_hud_root)
            .add_systems(
                Update,
                (
                    apply_match_lifecycle_events,
                    apply_swap_events,
                    sync_sideboard_hud_ui,
                )
                    .chain(),
            );
    }
}

fn spawn_sideboard_hud_root(
    mut commands: Commands,
    existing: Query<Entity, With<SideboardHudRoot>>,
    state: Res<SideboardBo3HudState>,
) {
    if !existing.is_empty() {
        return;
    }

    let root = commands
        .spawn((
            SideboardHudRoot,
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
        SideboardScoreText,
        Text::new(state.score_label()),
        Node::default(),
    ));
    commands.spawn((
        ChildOf(root),
        SideboardTimerText,
        Text::new(state.timer_label()),
        Node::default(),
    ));

    let seat = state.active_seat;
    commands.spawn((
        ChildOf(root),
        SideboardSubmitButton { seat },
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
        Text::new("Submit Deck"),
    ));
    commands.spawn((
        ChildOf(root),
        SideboardUndoButton { seat },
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
        BackgroundColor(Color::srgb(0.18, 0.20, 0.25)),
        ThemeBackgroundColor(tokens::BUTTON_BG),
        InheritableThemeTextColor(tokens::BUTTON_TEXT),
        Text::new("Undo"),
    ));
    commands.spawn((
        ChildOf(root),
        SideboardResetButton { seat },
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
        BackgroundColor(Color::srgb(0.18, 0.20, 0.25)),
        ThemeBackgroundColor(tokens::BUTTON_BG),
        InheritableThemeTextColor(tokens::BUTTON_TEXT),
        Text::new("Reset Game 1"),
    ));
}

fn on_card_pointer_over(
    event: On<PointerOver>,
    cards: Query<&SideboardCardButton>,
    mut state: ResMut<SideboardBo3HudState>,
) {
    let Ok(card) = cards.get(event.entity) else {
        return;
    };
    state.hovered_card = Some(card.card_name.clone());
    state.revision = state.revision.saturating_add(1);
}

fn on_card_pointer_out(
    event: On<PointerOut>,
    cards: Query<&SideboardCardButton>,
    mut state: ResMut<SideboardBo3HudState>,
) {
    let Ok(card) = cards.get(event.entity) else {
        return;
    };
    if state.hovered_card.as_deref() == Some(card.card_name.as_str()) {
        state.hovered_card = None;
        state.revision = state.revision.saturating_add(1);
    }
}

fn on_card_pointer_click(
    event: On<PointerClick>,
    cards: Query<&SideboardCardButton>,
    mut state: ResMut<SideboardBo3HudState>,
) {
    let Ok(card) = cards.get(event.entity) else {
        return;
    };
    state.selected_card = Some(card.card_name.clone());
    if let Some(ctrl) = state.controller.as_mut() {
        let res = if card.in_sideboard {
            ctrl.swap_in(card.seat, &card.card_name, 1)
        } else {
            ctrl.swap_out(card.seat, &card.card_name, 1)
        };
        match res {
            Ok(_) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
    }
    state.mark_dirty();
}

fn on_submit_click(
    event: On<PointerClick>,
    buttons: Query<&SideboardSubmitButton>,
    mut state: ResMut<SideboardBo3HudState>,
) {
    let Ok(btn) = buttons.get(event.entity) else {
        return;
    };
    if let Some(ctrl) = state.controller.as_mut() {
        match ctrl.submit(btn.seat) {
            Ok(_) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
    }
    state.mark_dirty();
}

fn on_undo_click(
    event: On<PointerClick>,
    buttons: Query<&SideboardUndoButton>,
    mut state: ResMut<SideboardBo3HudState>,
) {
    let Ok(btn) = buttons.get(event.entity) else {
        return;
    };
    if let Some(ctrl) = state.controller.as_mut() {
        match ctrl.undo(btn.seat) {
            Ok(_) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
    }
    state.mark_dirty();
}

fn on_reset_click(
    event: On<PointerClick>,
    buttons: Query<&SideboardResetButton>,
    mut state: ResMut<SideboardBo3HudState>,
) {
    let Ok(btn) = buttons.get(event.entity) else {
        return;
    };
    if let Some(ctrl) = state.controller.as_mut() {
        match ctrl.reset_to_registered(btn.seat) {
            Ok(_) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
    }
    state.mark_dirty();
}

fn apply_match_lifecycle_events(
    mut init: MessageReader<SideboardInitMatchEvent>,
    mut play_draw: MessageReader<SideboardChoosePlayDrawEvent>,
    mut game_res: MessageReader<SideboardRecordGameResultEvent>,
    mut tick: MessageReader<SideboardTickTimerEvent>,
    mut state: ResMut<SideboardBo3HudState>,
) {
    state.update_ticks = state.update_ticks.saturating_add(1);
    let mut dirty = false;

    for ev in init.read() {
        let mut ctrl = Bo3SideboardController::new(
            ev.seat_a_registered.clone(),
            ev.seat_b_registered.clone(),
            ev.catalog.clone(),
            ev.game1_chooser,
        );
        if let (Some(cfg), Some(dur)) = (ev.config, ev.timer_duration_ms) {
            ctrl = ctrl.with_config(cfg, dur);
        } else if let Some(cfg) = ev.config {
            let dur = ctrl.timer_duration_ms;
            ctrl = ctrl.with_config(cfg, dur);
        } else if let Some(dur) = ev.timer_duration_ms {
            let cfg = ctrl.config;
            ctrl = ctrl.with_config(cfg, dur);
        }
        state.controller = Some(ctrl);
        state.active_seat = ev.game1_chooser;
        state.last_error = None;
        dirty = true;
    }

    for ev in play_draw.read() {
        if let Some(ctrl) = state.controller.as_mut() {
            match ctrl.choose_play_or_draw(ev.seat, ev.choice) {
                Ok(_) => state.last_error = None,
                Err(err) => state.last_error = Some(err.to_string()),
            }
            dirty = true;
        }
    }

    for ev in game_res.read() {
        if let Some(ctrl) = state.controller.as_mut() {
            match ctrl.record_game_result(ev.outcome, ev.turns, ev.reason.clone()) {
                Ok(_) => state.last_error = None,
                Err(err) => state.last_error = Some(err.to_string()),
            }
            dirty = true;
        }
    }

    for ev in tick.read() {
        if let Some(ctrl) = state.controller.as_mut() {
            let _ = ctrl.tick(ev.delta_ms);
            dirty = true;
        }
    }

    if dirty {
        state.mark_dirty();
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_swap_events(
    mut swap_in: MessageReader<SideboardSwapInEvent>,
    mut swap_out: MessageReader<SideboardSwapOutEvent>,
    mut swap_pair: MessageReader<SideboardSwapPairEvent>,
    mut companion: MessageReader<SideboardSetCompanionEvent>,
    mut undo: MessageReader<SideboardUndoEvent>,
    mut reset: MessageReader<SideboardResetEvent>,
    mut submit: MessageReader<SideboardSubmitEvent>,
    mut state: ResMut<SideboardBo3HudState>,
) {
    let mut dirty = false;

    for ev in swap_in.read() {
        if let Some(ctrl) = state.controller.as_mut() {
            match ctrl.swap_in(ev.seat, &ev.card, ev.count) {
                Ok(_) => state.last_error = None,
                Err(err) => state.last_error = Some(err.to_string()),
            }
            dirty = true;
        }
    }
    for ev in swap_out.read() {
        if let Some(ctrl) = state.controller.as_mut() {
            match ctrl.swap_out(ev.seat, &ev.card, ev.count) {
                Ok(_) => state.last_error = None,
                Err(err) => state.last_error = Some(err.to_string()),
            }
            dirty = true;
        }
    }
    for ev in swap_pair.read() {
        if let Some(ctrl) = state.controller.as_mut() {
            match ctrl.swap_pair(ev.seat, &ev.out_card, &ev.in_card, ev.count) {
                Ok(_) => state.last_error = None,
                Err(err) => state.last_error = Some(err.to_string()),
            }
            dirty = true;
        }
    }
    for ev in companion.read() {
        if let Some(ctrl) = state.controller.as_mut() {
            match ctrl.set_companion(ev.seat, ev.companion.as_deref()) {
                Ok(_) => state.last_error = None,
                Err(err) => state.last_error = Some(err.to_string()),
            }
            dirty = true;
        }
    }
    for ev in undo.read() {
        if let Some(ctrl) = state.controller.as_mut() {
            match ctrl.undo(ev.seat) {
                Ok(_) => state.last_error = None,
                Err(err) => state.last_error = Some(err.to_string()),
            }
            dirty = true;
        }
    }
    for ev in reset.read() {
        if let Some(ctrl) = state.controller.as_mut() {
            match ctrl.reset_to_registered(ev.seat) {
                Ok(_) => state.last_error = None,
                Err(err) => state.last_error = Some(err.to_string()),
            }
            dirty = true;
        }
    }
    for ev in submit.read() {
        if let Some(ctrl) = state.controller.as_mut() {
            match ctrl.submit(ev.seat) {
                Ok(_) => state.last_error = None,
                Err(err) => state.last_error = Some(err.to_string()),
            }
            dirty = true;
        }
    }

    if dirty {
        state.mark_dirty();
    }
}

fn sync_sideboard_hud_ui(
    mut commands: Commands,
    mut state: ResMut<SideboardBo3HudState>,
    roots: Query<Entity, With<SideboardHudRoot>>,
    existing_cards: Query<Entity, With<SideboardCardButton>>,
    mut score_text: Query<&mut Text, (With<SideboardScoreText>, Without<SideboardTimerText>)>,
    mut timer_text: Query<&mut Text, (With<SideboardTimerText>, Without<SideboardScoreText>)>,
) {
    if state.synced_revision == state.revision {
        return;
    }

    for mut text in &mut score_text {
        text.0 = state.score_label();
    }
    for mut text in &mut timer_text {
        text.0 = state.timer_label();
    }

    if let Some(root) = roots.iter().next() {
        for entity in &existing_cards {
            commands.entity(entity).despawn();
        }
        if let Some(ctrl) = &state.controller {
            let seat = state.active_seat;
            let pool = &ctrl.seat(seat).current;
            for (in_sideboard, map) in [(false, &pool.mainboard), (true, &pool.sideboard)] {
                for (name, &count) in map {
                    let is_selected = state.selected_card.as_deref() == Some(name.as_str());
                    let bg = if is_selected {
                        Color::srgb(0.24, 0.36, 0.56)
                    } else if in_sideboard {
                        Color::srgb(0.18, 0.16, 0.24)
                    } else {
                        Color::srgb(0.14, 0.16, 0.20)
                    };
                    let zone_tag = if in_sideboard { "SB" } else { "MB" };
                    commands.spawn((
                        ChildOf(root),
                        SideboardCardButton {
                            seat,
                            card_name: name.clone(),
                            count,
                            in_sideboard,
                        },
                        Button,
                        ButtonVariant::Normal,
                        Hovered::default(),
                        Node {
                            display: Display::Flex,
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            padding: UiRect::all(px(3)),
                            border_radius: RoundedCorners::All.to_border_radius(3.0),
                            ..Default::default()
                        },
                        BackgroundColor(bg),
                        ThemeBackgroundColor(tokens::PANE_HEADER_BG),
                        InheritableThemeTextColor(tokens::TEXT_MAIN),
                        Text::new(format!("[{zone_tag}] {count}x {name}")),
                    ));
                }
            }
        }
    }

    state.synced_revision = state.revision;
}
