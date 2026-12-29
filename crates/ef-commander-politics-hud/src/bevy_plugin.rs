//! Opt-in Bevy `0.20.1` plugin wiring [`PoliticsHudController`] to a
//! `bevy_ui` + `bevy_feathers` + `bevy_picking` multiplayer Commander politics HUD.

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

use crate::commander_damage::COMMANDER_SLOTS_PER_SEAT;
use crate::deals::DealKind;
use crate::threat::SeatBoardInput;
use crate::{PoliticsHudController, PoliticsHudSnapshot};

/// Root marker component for the Feathers-styled Commander politics HUD container.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PoliticsHudRoot;

/// Marker component for the HUD header text line.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PoliticsHeaderText;

/// Marker component for the Table Archenemy summary badge.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PoliticsArchenemyBadge;

/// Marker component for the Advance Turn button.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PoliticsAdvanceTurnButton;

/// Marker component attached to each seat's Threat Radar / crown / poison panel.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoliticsSeatPanel {
    /// Seat index (`0..seat_count`).
    pub seat: u8,
    /// True when this seat currently holds the Archenemy rank.
    pub is_archenemy: bool,
    /// True when this seat carries the Oathbreaker badge.
    pub is_oathbreaker: bool,
}

/// Marker component for a single separate-slot CR 903.10a commander damage cell.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoliticsDamageCell {
    pub attacker_seat: u8,
    pub commander_slot: u8,
    pub defender_seat: u8,
    pub damage: u16,
}

/// Marker component attached to each active or pending table deal row.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoliticsDealRow {
    pub deal_id: u64,
}

/// ECS message advancing the global Commander turn counter and expiring elapsed deals.
#[derive(Message, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PoliticsAdvanceTurnEvent;

/// ECS message proposing a deal between two seats.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct PoliticsProposeDealEvent {
    pub proposer_seat: u8,
    pub counterparty_seat: u8,
    pub kind: DealKind,
}

/// ECS message accepting a pending deal.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoliticsAcceptDealEvent {
    pub deal_id: u64,
    pub actor_seat: u8,
}

/// ECS message declining a pending deal.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoliticsDeclineDealEvent {
    pub deal_id: u64,
    pub actor_seat: u8,
}

/// ECS message explicitly breaking an active deal and applying Oathbreaker reputation.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct PoliticsBreakDealEvent {
    pub deal_id: u64,
    pub violator_seat: u8,
    pub reason: String,
}

/// ECS message resolving combat damage between two seats atomically.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoliticsRecordCombatDamageEvent {
    pub attacker_seat: u8,
    pub defender_seat: u8,
    pub amount: u16,
    pub commander_slot: Option<u8>,
}

/// ECS message recording partner-aware CR 903.10a commander damage for a specific slot.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoliticsRecordCommanderDamageEvent {
    pub attacker_seat: u8,
    pub commander_slot: u8,
    pub defender_seat: u8,
    pub amount: u16,
}

/// ECS message updating board-state inputs used by the Threat Radar.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoliticsUpdateSeatBoardEvent {
    pub input: SeatBoardInput,
}

/// ECS message setting the Monarch emblem holder.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoliticsSetMonarchEvent {
    pub seat: u8,
}

/// ECS message setting the Initiative emblem holder.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoliticsTakeInitiativeEvent {
    pub seat: u8,
}

/// ECS message adding poison counters to a seat.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoliticsAddPoisonEvent {
    pub seat: u8,
    pub amount: u16,
}

/// Bevy ECS resource wrapping [`PoliticsHudController`] and derived snapshot state.
#[derive(Resource, Debug, Clone)]
pub struct CommanderPoliticsHudState {
    /// Authoritative Commander politics HUD controller.
    pub controller: PoliticsHudController,
    /// Latest serializable HUD snapshot.
    pub snapshot: PoliticsHudSnapshot,
    /// Seat currently hovered via `bevy_picking`.
    pub hovered_seat: Option<u8>,
    /// Seat most recently clicked via `bevy_picking`.
    pub selected_seat: Option<u8>,
    /// Last deal row clicked via `bevy_picking`.
    pub selected_deal_id: Option<u64>,
    /// Last validation error string encountered.
    pub last_error: Option<String>,
    /// Monotonic revision counter triggering UI node rebuilds.
    pub revision: u64,
    /// Revision last materialized into Bevy UI entities.
    pub synced_revision: u64,
    /// Total `Update` ticks processed.
    pub update_ticks: u64,
}

impl Default for CommanderPoliticsHudState {
    fn default() -> Self {
        let controller = PoliticsHudController::new_commander_pod();
        let snapshot = controller.snapshot();
        Self {
            controller,
            snapshot,
            hovered_seat: None,
            selected_seat: None,
            selected_deal_id: None,
            last_error: None,
            revision: 1,
            synced_revision: 0,
            update_ticks: 0,
        }
    }
}

impl CommanderPoliticsHudState {
    /// Recomputes `snapshot` and marks the HUD dirty for the next sync pass.
    pub fn refresh_snapshot(&mut self) {
        self.snapshot = self.controller.snapshot();
        self.revision = self.revision.saturating_add(1);
    }

    /// Formats the compact header label displayed in [`PoliticsHeaderText`].
    #[must_use]
    pub fn header_label(&self) -> String {
        format!(
            "Commander Pod ({}p) | Turn {} | Deals: {} | Alerts: {} | Digest: {:016x}",
            self.snapshot.seat_count,
            self.snapshot.turn,
            self.snapshot.deals.len(),
            self.snapshot
                .commander_alerts
                .len()
                .saturating_add(self.snapshot.poison_alerts.len()),
            self.snapshot.digest
        )
    }

    /// Formats the Table Archenemy summary badge.
    #[must_use]
    pub fn archenemy_label(&self) -> String {
        match self.snapshot.threat_radar.archenemy_seat {
            Some(seat) => format!("Archenemy: Seat {seat}"),
            None => "Archenemy: None".to_owned(),
        }
    }
}

/// Bevy `0.20.1` plugin registering the Feathers-themed multiplayer Commander
/// politics HUD with `bevy_picking` seat and deal observers.
#[derive(Debug, Default, Clone, Copy)]
pub struct CommanderPoliticsHudBevyPlugin;

impl Plugin for CommanderPoliticsHudBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<UiTheme>() {
            app.insert_resource(UiTheme(create_dark_theme()));
        }
        if !app.world().contains_resource::<CommanderPoliticsHudState>() {
            app.init_resource::<CommanderPoliticsHudState>();
        }

        app.add_message::<PoliticsAdvanceTurnEvent>()
            .add_message::<PoliticsProposeDealEvent>()
            .add_message::<PoliticsAcceptDealEvent>()
            .add_message::<PoliticsDeclineDealEvent>()
            .add_message::<PoliticsBreakDealEvent>()
            .add_message::<PoliticsRecordCombatDamageEvent>()
            .add_message::<PoliticsRecordCommanderDamageEvent>()
            .add_message::<PoliticsUpdateSeatBoardEvent>()
            .add_message::<PoliticsSetMonarchEvent>()
            .add_message::<PoliticsTakeInitiativeEvent>()
            .add_message::<PoliticsAddPoisonEvent>()
            .add_observer(on_seat_pointer_over)
            .add_observer(on_seat_pointer_out)
            .add_observer(on_seat_pointer_click)
            .add_observer(on_deal_pointer_click)
            .add_observer(on_advance_turn_click)
            .add_systems(Startup, spawn_politics_hud_root)
            .add_systems(
                Update,
                (
                    apply_deal_events,
                    apply_combat_and_tracker_events,
                    sync_politics_hud_ui,
                )
                    .chain(),
            );
    }
}

fn spawn_politics_hud_root(
    mut commands: Commands,
    existing: Query<Entity, With<PoliticsHudRoot>>,
    state: Res<CommanderPoliticsHudState>,
) {
    if !existing.is_empty() {
        return;
    }

    let root = commands
        .spawn((
            PoliticsHudRoot,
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
            BackgroundColor(Color::srgb(0.11, 0.12, 0.16)),
            BorderColor::all(Color::srgb(0.32, 0.28, 0.36)),
            ThemeBackgroundColor(tokens::PANE_BODY_BG),
            ThemeBorderColor(tokens::PANE_HEADER_BORDER),
            InheritableThemeTextColor(tokens::TEXT_MAIN),
            ThemeContext(SurfaceLevel::Higher),
        ))
        .id();

    commands.spawn((
        ChildOf(root),
        PoliticsHeaderText,
        Text::new(state.header_label()),
        Node::default(),
    ));

    commands.spawn((
        ChildOf(root),
        PoliticsArchenemyBadge,
        Text::new(state.archenemy_label()),
        Node::default(),
    ));

    commands.spawn((
        ChildOf(root),
        PoliticsAdvanceTurnButton,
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
        Text::new("Advance Turn"),
    ));
}

fn on_seat_pointer_over(
    event: On<PointerOver>,
    panels: Query<&PoliticsSeatPanel>,
    mut state: ResMut<CommanderPoliticsHudState>,
) {
    let Ok(panel) = panels.get(event.entity) else {
        return;
    };
    state.hovered_seat = Some(panel.seat);
    state.revision = state.revision.saturating_add(1);
}

fn on_seat_pointer_out(
    event: On<PointerOut>,
    panels: Query<&PoliticsSeatPanel>,
    mut state: ResMut<CommanderPoliticsHudState>,
) {
    let Ok(panel) = panels.get(event.entity) else {
        return;
    };
    if state.hovered_seat == Some(panel.seat) {
        state.hovered_seat = None;
        state.revision = state.revision.saturating_add(1);
    }
}

fn on_seat_pointer_click(
    event: On<PointerClick>,
    panels: Query<&PoliticsSeatPanel>,
    mut state: ResMut<CommanderPoliticsHudState>,
) {
    let Ok(panel) = panels.get(event.entity) else {
        return;
    };
    state.selected_seat = Some(panel.seat);
    state.revision = state.revision.saturating_add(1);
}

fn on_deal_pointer_click(
    event: On<PointerClick>,
    deals: Query<&PoliticsDealRow>,
    mut state: ResMut<CommanderPoliticsHudState>,
) {
    let Ok(row) = deals.get(event.entity) else {
        return;
    };
    state.selected_deal_id = Some(row.deal_id);
    state.revision = state.revision.saturating_add(1);
}

fn on_advance_turn_click(
    event: On<PointerClick>,
    buttons: Query<(), With<PoliticsAdvanceTurnButton>>,
    mut state: ResMut<CommanderPoliticsHudState>,
) {
    if buttons.get(event.entity).is_err() {
        return;
    }
    let _ = state.controller.advance_turn();
    state.refresh_snapshot();
}

fn apply_deal_events(
    mut advance: MessageReader<PoliticsAdvanceTurnEvent>,
    mut propose: MessageReader<PoliticsProposeDealEvent>,
    mut accept: MessageReader<PoliticsAcceptDealEvent>,
    mut decline: MessageReader<PoliticsDeclineDealEvent>,
    mut brk: MessageReader<PoliticsBreakDealEvent>,
    mut state: ResMut<CommanderPoliticsHudState>,
) {
    state.update_ticks = state.update_ticks.saturating_add(1);
    let mut dirty = false;

    for _ in advance.read() {
        let _ = state.controller.advance_turn();
        dirty = true;
    }
    for ev in propose.read() {
        match state
            .controller
            .propose_deal(ev.proposer_seat, ev.counterparty_seat, ev.kind.clone())
        {
            Ok(_) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
        dirty = true;
    }
    for ev in accept.read() {
        match state.controller.accept_deal(ev.deal_id, ev.actor_seat) {
            Ok(_) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
        dirty = true;
    }
    for ev in decline.read() {
        match state.controller.decline_deal(ev.deal_id, ev.actor_seat) {
            Ok(_) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
        dirty = true;
    }
    for ev in brk.read() {
        match state
            .controller
            .break_deal(ev.deal_id, ev.violator_seat, ev.reason.clone())
        {
            Ok(_) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
        dirty = true;
    }

    if dirty {
        state.refresh_snapshot();
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_combat_and_tracker_events(
    mut combat: MessageReader<PoliticsRecordCombatDamageEvent>,
    mut cmdr: MessageReader<PoliticsRecordCommanderDamageEvent>,
    mut board: MessageReader<PoliticsUpdateSeatBoardEvent>,
    mut monarch: MessageReader<PoliticsSetMonarchEvent>,
    mut initiative: MessageReader<PoliticsTakeInitiativeEvent>,
    mut poison: MessageReader<PoliticsAddPoisonEvent>,
    mut state: ResMut<CommanderPoliticsHudState>,
) {
    let mut dirty = false;

    for ev in combat.read() {
        match state.controller.record_combat_damage(
            ev.attacker_seat,
            ev.defender_seat,
            ev.amount,
            ev.commander_slot,
        ) {
            Ok(_) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
        dirty = true;
    }
    for ev in cmdr.read() {
        match state.controller.record_commander_damage(
            ev.attacker_seat,
            ev.commander_slot,
            ev.defender_seat,
            ev.amount,
        ) {
            Ok(_) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
        dirty = true;
    }
    for ev in board.read() {
        match state.controller.update_seat_board(ev.input) {
            Ok(()) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
        dirty = true;
    }
    for ev in monarch.read() {
        match state.controller.trackers_mut().set_monarch(ev.seat) {
            Ok(()) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
        dirty = true;
    }
    for ev in initiative.read() {
        match state.controller.trackers_mut().take_initiative(ev.seat) {
            Ok(_) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
        dirty = true;
    }
    for ev in poison.read() {
        match state
            .controller
            .trackers_mut()
            .add_poison(ev.seat, ev.amount)
        {
            Ok(_) => state.last_error = None,
            Err(err) => state.last_error = Some(err.to_string()),
        }
        dirty = true;
    }

    if dirty {
        state.refresh_snapshot();
    }
}

#[allow(clippy::too_many_arguments)]
fn sync_politics_hud_ui(
    mut commands: Commands,
    mut state: ResMut<CommanderPoliticsHudState>,
    roots: Query<Entity, With<PoliticsHudRoot>>,
    existing_seats: Query<Entity, With<PoliticsSeatPanel>>,
    existing_cells: Query<Entity, With<PoliticsDamageCell>>,
    existing_deals: Query<Entity, With<PoliticsDealRow>>,
    mut header: Query<
        &mut Text,
        (
            With<PoliticsHeaderText>,
            bevy::ecs::query::Without<PoliticsArchenemyBadge>,
        ),
    >,
    mut archenemy: Query<
        &mut Text,
        (
            With<PoliticsArchenemyBadge>,
            bevy::ecs::query::Without<PoliticsHeaderText>,
        ),
    >,
) {
    if state.synced_revision == state.revision {
        return;
    }

    for mut text in &mut header {
        text.0 = state.header_label();
    }
    for mut text in &mut archenemy {
        text.0 = state.archenemy_label();
    }

    if let Some(root) = roots.iter().next() {
        for entity in &existing_seats {
            commands.entity(entity).despawn();
        }
        for entity in &existing_cells {
            commands.entity(entity).despawn();
        }
        for entity in &existing_deals {
            commands.entity(entity).despawn();
        }

        for seat in &state.snapshot.threat_radar.seats {
            let is_selected = state.selected_seat == Some(seat.seat);
            let is_hovered = state.hovered_seat == Some(seat.seat);
            let bg = if seat.is_archenemy {
                Color::srgb(0.32, 0.16, 0.16)
            } else if is_selected {
                Color::srgb(0.22, 0.34, 0.52)
            } else if is_hovered {
                Color::srgb(0.18, 0.22, 0.28)
            } else {
                Color::srgb(0.14, 0.15, 0.19)
            };
            commands.spawn((
                ChildOf(root),
                PoliticsSeatPanel {
                    seat: seat.seat,
                    is_archenemy: seat.is_archenemy,
                    is_oathbreaker: seat.oathbreaker_badge,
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
                    "Seat {} | Rank #{} | Threat {}bps{}{}{}",
                    seat.seat,
                    seat.rank,
                    seat.score_bps,
                    if seat.is_archenemy {
                        " [ARCHENEMY]"
                    } else {
                        ""
                    },
                    if seat.oathbreaker_badge {
                        " [OATHBREAKER]"
                    } else {
                        ""
                    },
                    if seat.crowns.monarch {
                        " [MONARCH]"
                    } else {
                        ""
                    }
                )),
            ));
        }

        // Materialize non-zero partner-aware commander damage cells (CR 903.10a).
        let seat_count = state.snapshot.seat_count;
        for attacker in 0..seat_count {
            for slot in 0..COMMANDER_SLOTS_PER_SEAT {
                for defender in 0..seat_count {
                    if let Ok(dmg) = state
                        .snapshot
                        .commander_damage
                        .damage_dealt(attacker, slot as u8, defender)
                        && dmg > 0
                    {
                        commands.spawn((
                            ChildOf(root),
                            PoliticsDamageCell {
                                attacker_seat: attacker,
                                commander_slot: slot as u8,
                                defender_seat: defender,
                                damage: dmg,
                            },
                            Node::default(),
                            Text::new(format!(
                                "Cmdr S{attacker}[slot {slot}] -> S{defender}: {dmg}"
                            )),
                        ));
                    }
                }
            }
        }

        for deal in &state.snapshot.deals {
            commands.spawn((
                ChildOf(root),
                PoliticsDealRow { deal_id: deal.id },
                Hovered::default(),
                Node {
                    display: Display::Flex,
                    padding: UiRect::all(px(3)),
                    border_radius: RoundedCorners::All.to_border_radius(2.0),
                    ..Default::default()
                },
                BackgroundColor(Color::srgb(0.15, 0.16, 0.21)),
                ThemeBackgroundColor(tokens::PANE_HEADER_BG),
                InheritableThemeTextColor(tokens::TEXT_DIM),
                Text::new(format!(
                    "Deal #{} S{}<->S{} {} [{}]",
                    deal.id,
                    deal.proposer_seat,
                    deal.counterparty_seat,
                    deal.kind.label(),
                    deal.status.tag()
                )),
            ));
        }
    }

    state.synced_revision = state.revision;
}
