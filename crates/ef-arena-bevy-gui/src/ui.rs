//! Dark-fantasy MTG Arena Bevy `0.20.1` UI layout, screens, and interaction systems.
//!
//! Renders all five top-level screens using `bevy::ui` flexbox/grid primitives:
//! 1. Main Menu (title, Play Solo vs 3 Bots, Host 4p Pod, Join Pod, 4-deck selector)
//! 2. Multiplayer Lobby (pod address, seat list `0..=3`, ready toggle, deck picker, bots, Start Match)
//! 3. Mulligan Modal (7-card preview, free first Commander mulligan badge, London bottom-N selection)
//! 4. Live Tabletop (3 opponent pods, LIFO stack, phase stop bar, combat banner, local battlefield,
//!    Command Zone with `+N Tax`, fanned hand with legality glow, Card Inspector, log, error toast,
//!    primary action button with `Space`, `Esc` cancel target, and `Concede`)
//! 5. Match Summary (winner banner, final standings, Rematch / Return to Menu)

use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::ecs::query::{Added, Changed, With, Without};
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::text::{TextColor, TextFont};
#[allow(deprecated)]
use bevy::ui::Interaction;
use bevy::ui::widget::Text;
use bevy::ui::{
    AlignItems, BackgroundColor, BorderColor, FlexDirection, FlexWrap, JustifyContent, Node,
    Overflow, Pressed, UiRect, Val,
};
use ef_arena_gui_state::{
    ArenaScreen, ArenaUiInput, CombatStepMode, GuiCardView, LegalityStatus, LobbySeatStatus,
    PhaseStop, SeatKind, TargetMode, ToastSeverity, TokenClusterView,
};

use crate::plugin::ArenaGuiSessionResource;

// Dark-fantasy MTG Arena palette (sRGB).
const COLOR_BG: Color = Color::srgb(0.05, 0.07, 0.10);
const COLOR_PANEL: Color = Color::srgb(0.09, 0.12, 0.18);
const COLOR_PANEL_ALT: Color = Color::srgb(0.12, 0.16, 0.23);
const COLOR_CARD: Color = Color::srgb(0.14, 0.18, 0.26);
const COLOR_CARD_TAPPED: Color = Color::srgb(0.10, 0.12, 0.17);
const COLOR_PANEL_HOVER: Color = Color::srgb(0.18, 0.24, 0.34);
const COLOR_PANEL_PRESSED: Color = Color::srgb(0.24, 0.32, 0.44);
const COLOR_GOLD: Color = Color::srgb(0.79, 0.64, 0.30);
const COLOR_EMERALD: Color = Color::srgb(0.20, 0.83, 0.60);
const COLOR_AMBER: Color = Color::srgb(0.96, 0.62, 0.04);
const COLOR_SAPPHIRE: Color = Color::srgb(0.22, 0.74, 0.97);
const COLOR_CRIMSON: Color = Color::srgb(0.86, 0.15, 0.15);
const COLOR_TEXT: Color = Color::srgb(0.93, 0.95, 0.98);
const COLOR_TEXT_MUTED: Color = Color::srgb(0.62, 0.68, 0.78);
const COLOR_BORDER_MUTED: Color = Color::srgb(0.24, 0.29, 0.38);

/// Root marker entity owning the dynamically rebuilt Arena UI screen tree.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArenaUiRoot;

/// Marker component tagging the active screen container entity.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArenaScreenMarker(pub ArenaScreen);

/// Stores base and hover/pressed background colors for native mouse interaction feedback.
#[derive(Component, Debug, Clone, Copy)]
pub struct ArenaButtonStyle {
    /// Resting background color.
    pub normal: Color,
    /// Hover background color.
    pub hover: Color,
    /// Pressed background color.
    pub pressed: Color,
}

impl ArenaButtonStyle {
    const fn from_base(normal: Color) -> Self {
        Self {
            normal,
            hover: COLOR_PANEL_HOVER,
            pressed: COLOR_PANEL_PRESSED,
        }
    }
}

/// Typed interactive button action mapped directly to [`ArenaUiInput`].
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub enum ArenaButtonAction {
    /// Launch a solo match vs 3 bots.
    PlaySoloVsBots,
    /// Host a 4-player TCP pod.
    HostPod,
    /// Join a remote TCP pod.
    JoinPod,
    /// Select a starter Commander deck slug.
    SelectDeck(String),
    /// Toggle local lobby ready state.
    ToggleReady,
    /// Host adds a bot to the lobby.
    AddBot,
    /// Host removes a bot at `seat`.
    RemoveBot(u8),
    /// Host starts the match from the lobby.
    StartMatch,
    /// Toggle a London Mulligan bottom-N card.
    ToggleMulliganBottom(u64),
    /// Confirm keeping the opening hand.
    KeepHand,
    /// Request a London Mulligan.
    Mulligan,
    /// Click a hand card (plays land or casts spell).
    ClickHandCard {
        /// Object ID of the card in hand.
        card_id: u64,
        /// True when the card is a land.
        is_land: bool,
    },
    /// Click a Command Zone commander cast button.
    CastCommander(u64),
    /// Inspect/pin a card in the Card Inspector sidebar.
    InspectCard(u64),
    /// Select a legal target while in [`TargetMode::Selecting`].
    SelectTarget(u64),
    /// Expand or collapse a grouped token cluster badge.
    ToggleTokenCluster(String),
    /// Toggle a phase stop pill (`UPK`..`END`).
    TogglePhaseStop(PhaseStop),
    /// Trigger the contextual primary action button (`Space`).
    PrimaryAction,
    /// Cancel active targeting mode (`Esc`).
    CancelTarget,
    /// Concede the active match.
    Concede,
    /// Dismiss a toast notification by ID.
    DismissToast(u64),
    /// Start a rematch from the summary screen.
    Rematch,
    /// Return to the main menu.
    ReturnToMenu,
}

/// Startup system spawning the root `bevy::ui` container.
pub fn setup_arena_ui_root(mut commands: Commands) {
    commands.spawn((
        ArenaUiRoot,
        Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(Val::Px(12.0)),
            row_gap: Val::Px(8.0),
            overflow: Overflow::clip(),
            ..Default::default()
        },
        BackgroundColor(COLOR_BG),
    ));
}

/// Handles `Space` (primary action) and `Esc` (cancel target / unpin) hotkeys cleanly.
pub fn arena_handle_keyboard_shortcuts(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut session: ResMut<ArenaGuiSessionResource>,
) {
    let Some(keys) = keys else {
        return;
    };
    if keys.just_pressed(KeyCode::Space) {
        session.queue_input(ArenaUiInput::PressSpace);
    }
    if keys.just_pressed(KeyCode::Escape) {
        session.queue_input(ArenaUiInput::PressEscape);
    }
}

#[allow(deprecated)]
type InteractedButtonFilter = (Changed<Interaction>, Without<Pressed>);

/// Reads pressed Bevy UI buttons (both headless `Added<Pressed>` and native `Interaction::Pressed`)
/// and routes them into [`ArenaGuiSessionResource`].
#[allow(deprecated)]
pub fn arena_handle_button_interactions(
    pressed: Query<&ArenaButtonAction, Added<Pressed>>,
    interacted: Query<(&ArenaButtonAction, &Interaction), InteractedButtonFilter>,
    mut session: ResMut<ArenaGuiSessionResource>,
) {
    let mut actions: Vec<ArenaButtonAction> = pressed.iter().cloned().collect();
    for (action, interaction) in &interacted {
        if matches!(*interaction, Interaction::Pressed) {
            actions.push(action.clone());
        }
    }

    for action in &actions {
        let input = match action {
            ArenaButtonAction::PlaySoloVsBots => ArenaUiInput::ClickPlaySoloVsBots,
            ArenaButtonAction::HostPod => ArenaUiInput::ClickHostMultiplayerPod,
            ArenaButtonAction::JoinPod => ArenaUiInput::ClickJoinPod,
            ArenaButtonAction::SelectDeck(deck_id) => ArenaUiInput::SelectDeck(deck_id.clone()),
            ArenaButtonAction::ToggleReady => ArenaUiInput::ToggleLobbyReady,
            ArenaButtonAction::AddBot => ArenaUiInput::AddBotSeat,
            ArenaButtonAction::RemoveBot(seat) => ArenaUiInput::RemoveBotSeat { seat: *seat },
            ArenaButtonAction::StartMatch => ArenaUiInput::ClickStartMatch,
            ArenaButtonAction::ToggleMulliganBottom(card_id) => {
                ArenaUiInput::ToggleMulliganBottomCard { card_id: *card_id }
            }
            ArenaButtonAction::KeepHand => ArenaUiInput::ClickKeepHand,
            ArenaButtonAction::Mulligan => ArenaUiInput::ClickMulligan,
            ArenaButtonAction::ClickHandCard { card_id, is_land } => {
                if *is_land {
                    ArenaUiInput::PlayLandFromHand { card_id: *card_id }
                } else {
                    let (required_targets, valid_target_ids) = session
                        .target_prompt_for(*card_id)
                        .unwrap_or((0, Vec::new()));
                    ArenaUiInput::PlayHandSpell {
                        card_id: *card_id,
                        required_targets,
                        valid_target_ids,
                    }
                }
            }
            ArenaButtonAction::CastCommander(card_id) => {
                let (required_targets, valid_target_ids) = session
                    .target_prompt_for(*card_id)
                    .unwrap_or((0, Vec::new()));
                ArenaUiInput::CastCommander {
                    card_id: *card_id,
                    required_targets,
                    valid_target_ids,
                }
            }
            ArenaButtonAction::InspectCard(card_id) => ArenaUiInput::TogglePinCard(*card_id),
            ArenaButtonAction::SelectTarget(target_id) => ArenaUiInput::SelectTarget {
                target_id: *target_id,
            },
            ArenaButtonAction::ToggleTokenCluster(cluster_id) => ArenaUiInput::ToggleTokenCluster {
                cluster_id: cluster_id.clone(),
            },
            ArenaButtonAction::TogglePhaseStop(stop) => ArenaUiInput::TogglePhaseStop(*stop),
            ArenaButtonAction::PrimaryAction => ArenaUiInput::ClickPrimaryAction,
            ArenaButtonAction::CancelTarget => ArenaUiInput::CancelTargetMode,
            ArenaButtonAction::Concede => ArenaUiInput::ClickConcede,
            ArenaButtonAction::DismissToast(id) => ArenaUiInput::DismissToast { toast_id: *id },
            ArenaButtonAction::Rematch => ArenaUiInput::ClickRematch,
            ArenaButtonAction::ReturnToMenu => ArenaUiInput::ClickReturnToMenu,
        };
        session.queue_input(input);
    }
}

/// Applies hover and press background color feedback for native mouse interaction.
#[allow(deprecated)]
pub fn arena_update_button_hover_visuals(
    mut query: Query<(&Interaction, &ArenaButtonStyle, &mut BackgroundColor), Changed<Interaction>>,
) {
    for (interaction, style, mut bg) in &mut query {
        bg.0 = match *interaction {
            Interaction::Pressed => style.pressed,
            Interaction::Hovered => style.hover,
            Interaction::None => style.normal,
        };
    }
}

/// Rebuilds the active screen's Bevy UI hierarchy whenever `ui_revision` advances.
pub fn arena_sync_ui_tree(
    mut commands: Commands,
    root_q: Query<Entity, With<ArenaUiRoot>>,
    old_screens: Query<Entity, With<ArenaScreenMarker>>,
    mut session: ResMut<ArenaGuiSessionResource>,
) {
    if session.rendered_revision == session.ui_revision {
        return;
    }
    let Ok(root_entity) = root_q.single() else {
        return;
    };

    for entity in &old_screens {
        commands.entity(entity).despawn();
    }

    let screen = session.gui.screen;
    session.rendered_revision = session.ui_revision;

    commands.entity(root_entity).with_children(|root| {
        root.spawn((
            ArenaScreenMarker(screen),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                ..Default::default()
            },
        ))
        .with_children(|parent| {
            spawn_toast_overlay(parent, &session);
            match screen {
                ArenaScreen::MainMenu => spawn_main_menu(parent, &session),
                ArenaScreen::MultiplayerLobby => spawn_lobby(parent, &session),
                ArenaScreen::MulliganModal => spawn_mulligan_modal(parent, &session),
                ArenaScreen::LiveTabletop => spawn_live_tabletop(parent, &session),
                ArenaScreen::MatchSummary => spawn_match_summary(parent, &session),
            }
        });
    });
}

fn spawn_label(
    parent: &mut ChildSpawnerCommands,
    text: impl Into<String>,
    size: f32,
    color: Color,
) {
    parent.spawn((
        Text::new(text),
        TextFont {
            font_size: bevy::text::FontSize::Px(size),
            ..Default::default()
        },
        TextColor(color),
    ));
}

fn spawn_toast_overlay(parent: &mut ChildSpawnerCommands, session: &ArenaGuiSessionResource) {
    let Some(toast) = session.gui.toasts.last() else {
        return;
    };
    let color = match toast.severity {
        ToastSeverity::RulesViolation => COLOR_CRIMSON,
        ToastSeverity::Warning => COLOR_AMBER,
        ToastSeverity::Info => COLOR_SAPPHIRE,
    };
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.5)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(color),
        ))
        .with_children(|bar| {
            spawn_label(
                bar,
                format!("[{}] {}", toast.code, toast.message),
                12.0,
                color,
            );
            spawn_button(
                bar,
                "Dismiss",
                ArenaButtonAction::DismissToast(toast.id),
                color,
                COLOR_PANEL,
            );
        });
}

#[allow(deprecated)]
fn spawn_button(
    parent: &mut ChildSpawnerCommands,
    label: impl Into<String>,
    action: ArenaButtonAction,
    border: Color,
    bg: Color,
) {
    parent
        .spawn((
            action,
            Interaction::default(),
            ArenaButtonStyle::from_base(bg),
            Node {
                padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
                border: UiRect::all(Val::Px(1.5)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..Default::default()
            },
            BackgroundColor(bg),
            BorderColor::all(border),
        ))
        .with_children(|b| {
            spawn_label(b, label, 13.0, COLOR_TEXT);
        });
}

fn spawn_main_menu(parent: &mut ChildSpawnerCommands, session: &ArenaGuiSessionResource) {
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(14.0),
                padding: UiRect::all(Val::Px(24.0)),
                border: UiRect::all(Val::Px(1.5)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|box_node| {
            spawn_label(
                box_node,
                "Elysian Fields — MTG Arena Commander",
                28.0,
                COLOR_GOLD,
            );
            spawn_label(
                box_node,
                format!(
                    "Pilot: {}  |  Endpoint: {}",
                    session.gui.join_form.player_name, session.gui.join_form.server_address
                ),
                13.0,
                COLOR_TEXT_MUTED,
            );

            // Primary Launch Buttons
            box_node
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(12.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    spawn_button(
                        row,
                        "Play Solo vs 3 Bots",
                        ArenaButtonAction::PlaySoloVsBots,
                        COLOR_EMERALD,
                        COLOR_PANEL_ALT,
                    );
                    spawn_button(
                        row,
                        "Host 4p Pod",
                        ArenaButtonAction::HostPod,
                        COLOR_GOLD,
                        COLOR_PANEL_ALT,
                    );
                    spawn_button(
                        row,
                        "Join Pod",
                        ArenaButtonAction::JoinPod,
                        COLOR_SAPPHIRE,
                        COLOR_PANEL_ALT,
                    );
                });

            // 4 HSR Commander Deck Selector
            spawn_label(box_node, "Select Commander Deck", 15.0, COLOR_TEXT);
            box_node
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(10.0),
                    row_gap: Val::Px(10.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    for deck in &session.gui.deck_catalog {
                        let selected = session.gui.join_form.selected_deck_id == deck.id;
                        let border = if selected {
                            COLOR_EMERALD
                        } else {
                            COLOR_BORDER_MUTED
                        };
                        #[allow(deprecated)]
                        row.spawn((
                            ArenaButtonAction::SelectDeck(deck.id.clone()),
                            Interaction::default(),
                            ArenaButtonStyle::from_base(COLOR_CARD),
                            Node {
                                width: Val::Px(240.0),
                                flex_direction: FlexDirection::Column,
                                padding: UiRect::all(Val::Px(10.0)),
                                row_gap: Val::Px(4.0),
                                border: UiRect::all(Val::Px(2.0)),
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_CARD),
                            BorderColor::all(border),
                        ))
                        .with_children(|card| {
                            spawn_label(card, deck.name.clone(), 14.0, COLOR_GOLD);
                            spawn_label(card, deck.commander_name.clone(), 12.0, COLOR_TEXT);
                            spawn_label(
                                card,
                                format!("{} — {}", deck.color_identity, deck.archetype),
                                11.0,
                                COLOR_TEXT_MUTED,
                            );
                        });
                    }
                });
        });
}

fn spawn_lobby(parent: &mut ChildSpawnerCommands, session: &ArenaGuiSessionResource) {
    let lobby = &session.gui.lobby;
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(18.0)),
                row_gap: Val::Px(12.0),
                border: UiRect::all(Val::Px(1.5)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|node| {
            spawn_label(
                node,
                format!(
                    "Multiplayer Pod Lobby — {}  (Host Seat {}, You: Seat {})",
                    lobby.room_address, lobby.host_seat, lobby.local_seat
                ),
                20.0,
                COLOR_GOLD,
            );

            // 4 Seat Cards
            node.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(10.0),
                ..Default::default()
            })
            .with_children(|row| {
                for seat in &lobby.seats {
                    let status_label = match seat.status {
                        LobbySeatStatus::Open => "Open",
                        LobbySeatStatus::NotReady => "Not Ready",
                        LobbySeatStatus::Ready => "Ready",
                        LobbySeatStatus::Disconnected => "Disconnected",
                    };
                    let border = match seat.status {
                        LobbySeatStatus::Ready => COLOR_EMERALD,
                        LobbySeatStatus::Disconnected => COLOR_CRIMSON,
                        LobbySeatStatus::NotReady => COLOR_AMBER,
                        LobbySeatStatus::Open => COLOR_BORDER_MUTED,
                    };
                    row.spawn((
                        Node {
                            flex_grow: 1.0,
                            flex_direction: FlexDirection::Column,
                            padding: UiRect::all(Val::Px(10.0)),
                            row_gap: Val::Px(4.0),
                            border: UiRect::all(Val::Px(1.5)),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_CARD),
                        BorderColor::all(border),
                    ))
                    .with_children(|card| {
                        let role = match seat.kind {
                            SeatKind::Empty => "EMPTY",
                            SeatKind::Human => "HUMAN",
                            SeatKind::Bot => "AI BOT",
                        };
                        spawn_label(
                            card,
                            format!(
                                "Seat {} [{}]{}",
                                seat.seat,
                                role,
                                if seat.is_host { " ★" } else { "" }
                            ),
                            13.0,
                            COLOR_GOLD,
                        );
                        spawn_label(card, seat.player_name.clone(), 14.0, COLOR_TEXT);
                        spawn_label(
                            card,
                            format!("Deck: {}", seat.deck_id),
                            11.0,
                            COLOR_TEXT_MUTED,
                        );
                        spawn_label(card, status_label, 12.0, border);
                        if seat.kind == SeatKind::Bot && lobby.local_is_host() {
                            spawn_button(
                                card,
                                "Remove Bot",
                                ArenaButtonAction::RemoveBot(seat.seat),
                                COLOR_CRIMSON,
                                COLOR_PANEL_ALT,
                            );
                        }
                    });
                }
            });

            // Lobby controls
            node.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(10.0),
                ..Default::default()
            })
            .with_children(|row| {
                spawn_button(
                    row,
                    "Toggle Ready",
                    ArenaButtonAction::ToggleReady,
                    COLOR_SAPPHIRE,
                    COLOR_PANEL_ALT,
                );
                if lobby.local_is_host() {
                    spawn_button(
                        row,
                        "Add Bot",
                        ArenaButtonAction::AddBot,
                        COLOR_AMBER,
                        COLOR_PANEL_ALT,
                    );
                    spawn_button(
                        row,
                        "Start Match",
                        ArenaButtonAction::StartMatch,
                        COLOR_EMERALD,
                        COLOR_PANEL_ALT,
                    );
                }
                spawn_button(
                    row,
                    "Return to Menu",
                    ArenaButtonAction::ReturnToMenu,
                    COLOR_BORDER_MUTED,
                    COLOR_PANEL_ALT,
                );
            });
        });
}

fn spawn_mulligan_modal(parent: &mut ChildSpawnerCommands, session: &ArenaGuiSessionResource) {
    let mull = &session.gui.mulligan;
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(12.0),
                padding: UiRect::all(Val::Px(20.0)),
                border: UiRect::all(Val::Px(2.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|modal| {
            spawn_label(modal, "London Mulligan", 24.0, COLOR_GOLD);
            let badge = if mull.free_first_mulligan_available {
                "FREE First Commander Mulligan Available"
            } else {
                "Paid Mulligan Active"
            };
            spawn_label(
                modal,
                format!(
                    "{badge}  |  Mulligans Taken: {}  |  Bottom Required: {} ({} selected)",
                    mull.mulligan_count,
                    mull.bottom_required,
                    mull.selected_bottom_ids.len()
                ),
                13.0,
                if mull.free_first_mulligan_available {
                    COLOR_EMERALD
                } else {
                    COLOR_AMBER
                },
            );

            // 7-card opening hand preview
            modal
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(8.0),
                    row_gap: Val::Px(8.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    for card in &mull.hand {
                        let is_selected = mull.selected_bottom_ids.contains(&card.object_id);
                        let border = if is_selected {
                            COLOR_CRIMSON
                        } else {
                            COLOR_GOLD
                        };
                        #[allow(deprecated)]
                        row.spawn((
                            ArenaButtonAction::ToggleMulliganBottom(card.object_id),
                            Interaction::default(),
                            ArenaButtonStyle::from_base(COLOR_CARD),
                            Node {
                                width: Val::Px(140.0),
                                height: Val::Px(120.0),
                                flex_direction: FlexDirection::Column,
                                padding: UiRect::all(Val::Px(8.0)),
                                row_gap: Val::Px(4.0),
                                border: UiRect::all(Val::Px(2.0)),
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_CARD),
                            BorderColor::all(border),
                        ))
                        .with_children(|c| {
                            spawn_label(c, card.name.clone(), 12.0, COLOR_TEXT);
                            spawn_label(c, card.mana_cost.clone(), 11.0, COLOR_GOLD);
                            spawn_label(c, card.type_line.clone(), 10.0, COLOR_TEXT_MUTED);
                            if is_selected {
                                spawn_label(c, "BOTTOM", 10.0, COLOR_CRIMSON);
                            }
                        });
                    }
                });

            modal
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(12.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    spawn_button(
                        row,
                        "Keep Hand",
                        ArenaButtonAction::KeepHand,
                        COLOR_EMERALD,
                        COLOR_PANEL_ALT,
                    );
                    spawn_button(
                        row,
                        "Mulligan",
                        ArenaButtonAction::Mulligan,
                        COLOR_AMBER,
                        COLOR_PANEL_ALT,
                    );
                    spawn_button(
                        row,
                        "Concede",
                        ArenaButtonAction::Concede,
                        COLOR_CRIMSON,
                        COLOR_PANEL_ALT,
                    );
                });
        });
}

fn spawn_live_tabletop(parent: &mut ChildSpawnerCommands, session: &ArenaGuiSessionResource) {
    let Some(table) = &session.gui.table else {
        spawn_label(
            parent,
            "Waiting for table snapshot...",
            16.0,
            COLOR_TEXT_MUTED,
        );
        return;
    };

    let targeting_ctx = match &session.gui.target_mode {
        TargetMode::Selecting(ctx) => Some(ctx),
        TargetMode::Inactive => None,
    };

    // Top row: 3 Opponent Pods
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            column_gap: Val::Px(8.0),
            ..Default::default()
        })
        .with_children(|row| {
            for opp in &table.opponents {
                let border = if opp.turn_state.has_priority() {
                    COLOR_SAPPHIRE
                } else if opp.turn_state.is_active() {
                    COLOR_GOLD
                } else if opp.turn_state.is_eliminated() {
                    COLOR_CRIMSON
                } else {
                    COLOR_BORDER_MUTED
                };
                row.spawn((
                    Node {
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(8.0)),
                        row_gap: Val::Px(3.0),
                        border: UiRect::all(Val::Px(1.5)),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_PANEL),
                    BorderColor::all(border),
                ))
                .with_children(|pod| {
                    let cmd_dmg_total: u16 = opp.commander_damage_taken.values().copied().sum();
                    spawn_label(
                        pod,
                        format!(
                            "{} (P{}) — Life: {}  Poison: {}",
                            opp.player_name,
                            opp.seat + 1,
                            opp.life,
                            opp.poison
                        ),
                        13.0,
                        COLOR_GOLD,
                    );
                    spawn_label(
                        pod,
                        format!(
                            "Hand: {}  Lib: {}  GY: {}  Cmd Tax: +{}  Cmd Dmg: {}",
                            opp.hand_count,
                            opp.library_count,
                            opp.graveyard_count,
                            opp.commander_tax,
                            cmd_dmg_total
                        ),
                        11.0,
                        COLOR_TEXT_MUTED,
                    );
                    // Opponent battlefield preview
                    pod.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(4.0),
                        row_gap: Val::Px(4.0),
                        ..Default::default()
                    })
                    .with_children(|bf| {
                        let valid_target_ids = targeting_ctx
                            .map(|ctx| ctx.valid_target_ids.as_slice())
                            .unwrap_or(&[]);
                        for perm in opp.battlefield.iter().take(6) {
                            spawn_mini_permanent(
                                bf,
                                perm,
                                valid_target_ids.contains(&perm.object_id),
                            );
                        }
                        if opp.battlefield.len() > 6 {
                            let overflow = opp.battlefield.len() - 6;
                            spawn_label(bf, format!("+{overflow} more"), 10.0, COLOR_GOLD);
                        }
                        for cluster in table
                            .token_clusters
                            .iter()
                            .filter(|c| c.controller_seat == opp.seat)
                        {
                            let expanded = session
                                .gui
                                .expanded_token_clusters
                                .contains(&cluster.cluster_id);
                            spawn_token_cluster_badge(bf, cluster, expanded);
                        }
                    });
                });
            }
        });

    // Middle Row: Center Table (Phase Bar + Stack + Local Battlefield) + Right Sidebar (Inspector + Log)
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            flex_direction: FlexDirection::Row,
            column_gap: Val::Px(10.0),
            ..Default::default()
        })
        .with_children(|mid| {
            // Left/Center column: Phase stops + Stack + Combat Banner + Local Battlefield
            mid.spawn(Node {
                flex_grow: 1.0,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                ..Default::default()
            })
            .with_children(|center| {
                // Phase Stop Bar (UPK..END) + Combat Banner
                center
                    .spawn((
                        Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_PANEL_ALT),
                        BorderColor::all(COLOR_BORDER_MUTED),
                    ))
                    .with_children(|bar| {
                        spawn_label(
                            bar,
                            format!(
                                "Turn {}  |  Active: P{}  |  Priority: P{}",
                                table.turn_number,
                                table.active_seat + 1,
                                table.priority_seat + 1
                            ),
                            12.0,
                            COLOR_TEXT,
                        );
                        bar.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(4.0),
                            ..Default::default()
                        })
                        .with_children(|stops| {
                            for stop in PhaseStop::ALL {
                                let is_cur = table.current_phase == stop;
                                let is_set = session.gui.is_stop_enabled(stop);
                                let border = if is_cur {
                                    COLOR_EMERALD
                                } else if is_set {
                                    COLOR_GOLD
                                } else {
                                    COLOR_BORDER_MUTED
                                };
                                spawn_button(
                                    stops,
                                    stop.short_label(),
                                    ArenaButtonAction::TogglePhaseStop(stop),
                                    border,
                                    if is_cur { COLOR_CARD } else { COLOR_PANEL },
                                );
                            }
                        });
                    });

                if table.combat_mode != CombatStepMode::None {
                    spawn_label(
                        center,
                        format!("COMBAT: {:?}", table.combat_mode),
                        13.0,
                        COLOR_AMBER,
                    );
                }

                // Floating LIFO Stack Viewer
                if !table.stack.is_empty() {
                    center
                        .spawn((
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Column,
                                padding: UiRect::all(Val::Px(8.0)),
                                row_gap: Val::Px(3.0),
                                border: UiRect::all(Val::Px(1.5)),
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_PANEL_ALT),
                            BorderColor::all(COLOR_SAPPHIRE),
                        ))
                        .with_children(|stk| {
                            spawn_label(
                                stk,
                                format!("LIFO Stack ({} items — top resolves next)", table.stack.len()),
                                12.0,
                                COLOR_SAPPHIRE,
                            );
                            for item in &table.stack {
                                spawn_label(
                                    stk,
                                    format!("[{}] {} (P{})", item.kind_label, item.label, item.controller_seat + 1),
                                    11.0,
                                    COLOR_TEXT,
                                );
                            }
                        });
                }

                // Target Mode Banner (Esc to cancel)
                if let TargetMode::Selecting(ctx) = &session.gui.target_mode {
                    center
                        .spawn((
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                justify_content: JustifyContent::SpaceBetween,
                                padding: UiRect::all(Val::Px(6.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_PANEL_ALT),
                            BorderColor::all(COLOR_AMBER),
                        ))
                        .with_children(|tb| {
                            spawn_label(tb, format!("TARGETING: {} (Esc to cancel)", ctx.prompt), 12.0, COLOR_AMBER);
                            spawn_button(
                                tb,
                                "Cancel Target",
                                ArenaButtonAction::CancelTarget,
                                COLOR_AMBER,
                                COLOR_PANEL,
                            );
                        });
                }

                // Local Battlefield
                center
                    .spawn((
                        Node {
                            width: Val::Percent(100.0),
                            flex_grow: 1.0,
                            flex_direction: FlexDirection::Column,
                            padding: UiRect::all(Val::Px(8.0)),
                            row_gap: Val::Px(6.0),
                            border: UiRect::all(Val::Px(1.5)),
                            ..Default::default()
                        },
                        BackgroundColor(COLOR_PANEL),
                        BorderColor::all(COLOR_GOLD),
                    ))
                    .with_children(|bf_panel| {
                        let lp = &table.local_player;
                        spawn_label(
                            bf_panel,
                            format!(
                                "Your Battlefield — {}  |  Life: {}  Poison: {}  Mana: {} ({})  Land Drops: {}",
                                lp.player_name,
                                lp.life,
                                lp.poison,
                                lp.available_mana,
                                lp.mana_pool_summary,
                                lp.land_drops_remaining
                            ),
                            13.0,
                            COLOR_GOLD,
                        );
                        bf_panel
                            .spawn(Node {
                                flex_direction: FlexDirection::Row,
                                flex_wrap: FlexWrap::Wrap,
                                column_gap: Val::Px(6.0),
                                row_gap: Val::Px(6.0),
                                ..Default::default()
                            })
                            .with_children(|grid| {
                                let valid_target_ids = targeting_ctx
                                    .map(|ctx| ctx.valid_target_ids.as_slice())
                                    .unwrap_or(&[]);
                                for perm in &lp.battlefield {
                                    spawn_mini_permanent(
                                        grid,
                                        perm,
                                        valid_target_ids.contains(&perm.object_id),
                                    );
                                }
                                for cluster in table
                                    .token_clusters
                                    .iter()
                                    .filter(|c| c.controller_seat == lp.seat)
                                {
                                    let expanded = session
                                        .gui
                                        .expanded_token_clusters
                                        .contains(&cluster.cluster_id);
                                    spawn_token_cluster_badge(grid, cluster, expanded);
                                }
                            });
                    });
            });

            // Right Sidebar: Card Inspector + Action Log
            mid.spawn((
                Node {
                    width: Val::Px(270.0),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(8.0)),
                    row_gap: Val::Px(8.0),
                    border: UiRect::all(Val::Px(1.5)),
                    ..Default::default()
                },
                BackgroundColor(COLOR_PANEL),
                BorderColor::all(COLOR_BORDER_MUTED),
            ))
            .with_children(|side| {
                spawn_label(side, "Card Inspector", 14.0, COLOR_GOLD);
                if let Some(card) = session.gui.inspected_card() {
                    spawn_label(side, card.name.clone(), 13.0, COLOR_TEXT);
                    spawn_label(
                        side,
                        format!("{}  {}", card.mana_cost, card.type_line),
                        11.0,
                        COLOR_TEXT_MUTED,
                    );
                    if let (Some(p), Some(t)) = (card.power, card.toughness) {
                        spawn_label(side, format!("P/T: {p}/{t}"), 12.0, COLOR_EMERALD);
                    }
                    spawn_label(side, card.oracle_text.clone(), 11.0, COLOR_TEXT);
                } else {
                    spawn_label(
                        side,
                        "Select or hover any card to inspect rules text.",
                        11.0,
                        COLOR_TEXT_MUTED,
                    );
                }

                spawn_label(side, "Action Log", 14.0, COLOR_GOLD);
                for line in session.gui.action_log.iter().rev().take(8) {
                    spawn_label(side, line.clone(), 10.0, COLOR_TEXT_MUTED);
                }
            });
        });

    // Bottom Bar: Command Zone + Fanned Playable Hand + Primary Action Button + Concede
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(10.0),
                padding: UiRect::all(Val::Px(8.0)),
                border: UiRect::all(Val::Px(1.5)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL),
            BorderColor::all(COLOR_BORDER_MUTED),
        ))
        .with_children(|bottom| {
            // Command Zone
            bottom
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|cz| {
                    spawn_label(cz, "Command Zone", 11.0, COLOR_AMBER);
                    for cmdr in &table.local_player.commanders {
                        let border = if cmdr.is_glow_playable() {
                            COLOR_EMERALD
                        } else {
                            COLOR_AMBER
                        };
                        spawn_button(
                            cz,
                            cmdr.commander_cast_badge_label(),
                            ArenaButtonAction::CastCommander(cmdr.object_id),
                            border,
                            COLOR_CARD,
                        );
                    }
                });

            // Fanned Playable Hand
            bottom
                .spawn(Node {
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|hand| {
                    for card in &table.local_player.hand {
                        let border = if card.is_glow_playable() {
                            COLOR_EMERALD
                        } else {
                            COLOR_BORDER_MUTED
                        };
                        let is_land = card.type_line.contains("Land");
                        #[allow(deprecated)]
                        hand.spawn((
                            ArenaButtonAction::ClickHandCard {
                                card_id: card.object_id,
                                is_land,
                            },
                            Interaction::default(),
                            ArenaButtonStyle::from_base(COLOR_CARD),
                            Node {
                                width: Val::Px(116.0),
                                flex_direction: FlexDirection::Column,
                                padding: UiRect::all(Val::Px(6.0)),
                                row_gap: Val::Px(2.0),
                                border: UiRect::all(Val::Px(2.0)),
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_CARD),
                            BorderColor::all(border),
                        ))
                        .with_children(|c| {
                            spawn_label(c, card.name.clone(), 11.0, COLOR_TEXT);
                            spawn_label(c, card.mana_cost.clone(), 10.0, COLOR_GOLD);
                            if let (Some(p), Some(t)) = (card.power, card.toughness) {
                                spawn_label(c, format!("{p}/{t}"), 10.0, COLOR_EMERALD);
                            }
                        });
                    }
                });

            // Primary Action & Concede
            let primary = session.gui.active_primary_action();
            bottom
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    ..Default::default()
                })
                .with_children(|controls| {
                    spawn_button(
                        controls,
                        format!("{} [{}]", primary.label, primary.hotkey_hint),
                        ArenaButtonAction::PrimaryAction,
                        if primary.enabled {
                            COLOR_EMERALD
                        } else {
                            COLOR_BORDER_MUTED
                        },
                        COLOR_PANEL_ALT,
                    );
                    spawn_button(
                        controls,
                        "Concede",
                        ArenaButtonAction::Concede,
                        COLOR_CRIMSON,
                        COLOR_PANEL_ALT,
                    );
                });
        });
}

#[allow(deprecated)]
fn spawn_mini_permanent(
    parent: &mut ChildSpawnerCommands,
    card: &GuiCardView,
    is_valid_target: bool,
) {
    let border = if is_valid_target {
        COLOR_AMBER
    } else {
        match card.legality {
            LegalityStatus::LegalAttacker => COLOR_AMBER,
            LegalityStatus::LegalBlocker => COLOR_SAPPHIRE,
            _ if card.commander_tax > 0 => COLOR_GOLD,
            _ => COLOR_BORDER_MUTED,
        }
    };
    let bg = if card.tapped {
        COLOR_CARD_TAPPED
    } else {
        COLOR_CARD
    };
    let action = if is_valid_target {
        ArenaButtonAction::SelectTarget(card.object_id)
    } else {
        ArenaButtonAction::InspectCard(card.object_id)
    };
    parent
        .spawn((
            action,
            Interaction::default(),
            ArenaButtonStyle::from_base(bg),
            Node {
                padding: UiRect::axes(Val::Px(6.0), Val::Px(4.0)),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(Val::Px(1.5)),
                ..Default::default()
            },
            BackgroundColor(bg),
            BorderColor::all(border),
        ))
        .with_children(|p| {
            let suffix = if card.tapped { " [T]" } else { "" };
            spawn_label(p, format!("{}{}", card.name, suffix), 10.0, COLOR_TEXT);
            if let (Some(pow), Some(tou)) = (card.power, card.toughness) {
                spawn_label(p, format!("{pow}/{tou}"), 10.0, COLOR_EMERALD);
            }
        });
}

#[allow(deprecated)]
fn spawn_token_cluster_badge(
    parent: &mut ChildSpawnerCommands,
    cluster: &TokenClusterView,
    expanded: bool,
) {
    parent
        .spawn((
            ArenaButtonAction::ToggleTokenCluster(cluster.cluster_id.clone()),
            Interaction::default(),
            ArenaButtonStyle::from_base(COLOR_PANEL_ALT),
            Node {
                padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(Val::Px(1.5)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|p| {
            let tapped_suffix = if cluster.tapped_count > 0 {
                format!(" [T:{}]", cluster.tapped_count)
            } else {
                String::new()
            };
            spawn_label(
                p,
                format!("{} x{}{}", cluster.name, cluster.count, tapped_suffix),
                10.0,
                COLOR_GOLD,
            );
            spawn_label(
                p,
                format!("{}/{}", cluster.power, cluster.toughness),
                10.0,
                COLOR_EMERALD,
            );
            if expanded {
                let sample_count = cluster.sample_object_ids.len();
                let remaining = cluster.count.saturating_sub(sample_count as u32);
                spawn_label(
                    p,
                    format!(
                        "IDs: {:?}{}",
                        cluster.sample_object_ids,
                        if remaining > 0 {
                            format!(" (+{remaining} more)")
                        } else {
                            String::new()
                        }
                    ),
                    9.0,
                    COLOR_TEXT_MUTED,
                );
            }
        });
}

fn spawn_match_summary(parent: &mut ChildSpawnerCommands, session: &ArenaGuiSessionResource) {
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(12.0),
                padding: UiRect::all(Val::Px(24.0)),
                border: UiRect::all(Val::Px(2.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|node| {
            if let Some(summary) = &session.gui.summary {
                spawn_label(
                    node,
                    format!(
                        "Victory: {} (Seat {})",
                        summary.winner_name,
                        summary.winner_seat + 1
                    ),
                    26.0,
                    COLOR_GOLD,
                );
                spawn_label(
                    node,
                    format!("{}  |  {} Turns", summary.reason, summary.total_turns),
                    14.0,
                    COLOR_TEXT_MUTED,
                );
                for entry in &summary.standings {
                    spawn_label(
                        node,
                        format!(
                            "#{}: {} — Life {} | Cmd Dmg Dealt {}",
                            entry.rank,
                            entry.player_name,
                            entry.final_life,
                            entry.commander_damage_dealt
                        ),
                        13.0,
                        COLOR_TEXT,
                    );
                }
            } else {
                spawn_label(node, "Match Complete", 24.0, COLOR_GOLD);
            }

            node.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(12.0),
                ..Default::default()
            })
            .with_children(|row| {
                spawn_button(
                    row,
                    "Rematch",
                    ArenaButtonAction::Rematch,
                    COLOR_EMERALD,
                    COLOR_PANEL_ALT,
                );
                spawn_button(
                    row,
                    "Return to Menu",
                    ArenaButtonAction::ReturnToMenu,
                    COLOR_BORDER_MUTED,
                    COLOR_PANEL_ALT,
                );
            });
        });
}
