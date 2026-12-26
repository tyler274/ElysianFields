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
use ef_arena_deckbuilder_ui::{
    CollectionSort, DeckPaneSection, DeckbuilderInput, FormatId as DbFormatId, LegalityFilter,
};
use ef_arena_gui_state::{
    ArenaScreen, ArenaUiInput, CombatStepMode, GuiCardView, LegalityStatus, LobbySeatStatus,
    PhaseStop, SeatKind, TargetMode, ToastSeverity, TokenClusterView,
};
use ef_mtg_rules::Color as ManaColor;

use crate::plugin::ArenaGuiSessionResource;
use crate::ruleset_bridge::QUICK_RULE0_CARDS;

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
const COLOR_TEAL: Color = Color::srgb(0.18, 0.83, 0.75);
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
    /// Open the MTG Arena Deckbuilder screen.
    OpenDeckbuilder,
    /// Close the Deckbuilder screen and return to Main Menu or Lobby.
    CloseDeckbuilder,
    /// Toggle the Lobby Admin Rule-0 Editor panel.
    ToggleRule0Panel,
    /// Select a format preset inside the Rule-0 Editor draft (admin only).
    Rule0SelectFormat(String),
    /// Toggle a boolean Rule-0 policy knob in the draft (admin only).
    Rule0TogglePolicy(String),
    /// Toggle a card between unbanned / default inside the Rule-0 draft.
    Rule0ToggleUnbanCard(String),
    /// Toggle a card between house-banned / default inside the Rule-0 draft.
    Rule0ToggleHouseBanCard(String),
    /// Set draft copy limit (`None` = unlimited, `Some(1)` = singleton, `Some(4)` = playset).
    Rule0SetCopyLimit(Option<u32>),
    /// Set draft deck size (`min`, `max`).
    Rule0SetDeckSize { min: u32, max: Option<u32> },
    /// Set draft starting life total.
    Rule0SetStartingLife(i32),
    /// Set draft max mana value cap (`None` = uncapped).
    Rule0SetMaxMv(Option<u32>),
    /// Apply the current Rule-0 draft to the lobby (server enforces admin seat).
    Rule0Apply,
    /// Dispatch a typed input directly into the Deckbuilder ViewModel.
    DeckbuilderAction(DeckbuilderInput),
    /// Toggle visibility of the MTGA Import/Export text box panel.
    ToggleMtgaBox,
    /// Import the current MTGA import text buffer into the active deck.
    ImportMtgaBuffer,
    /// Load the built-in sample Commander MTGA decklist into the import buffer.
    LoadSampleMtgaBuffer,
    /// Export the active decklist and submit it for use in the lobby/solo game.
    UseDeckInLobby,
    /// Change collection browser page by `delta` (`-1` or `+1`).
    DeckbuilderPage(i32),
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
            ArenaButtonAction::OpenDeckbuilder => ArenaUiInput::OpenDeckbuilder,
            ArenaButtonAction::CloseDeckbuilder => ArenaUiInput::CloseDeckbuilder,
            ArenaButtonAction::ToggleRule0Panel => {
                session.rule0_panel_open = !session.rule0_panel_open;
                session.ui_revision = session.ui_revision.saturating_add(1);
                ArenaUiInput::ToggleRule0Panel
            }
            ArenaButtonAction::Rule0SelectFormat(slug) => {
                session.set_rule0_draft_format(slug);
                continue;
            }
            ArenaButtonAction::Rule0TogglePolicy(key) => {
                match key.as_str() {
                    "disable_banlist" => {
                        session.rule0_draft.disable_banlist = !session.rule0_draft.disable_banlist;
                    }
                    "enforce_color_identity" => {
                        session.rule0_draft.enforce_color_identity =
                            !session.rule0_draft.enforce_color_identity;
                    }
                    "hybrid_either" => {
                        session.rule0_draft.hybrid_counts_as_either_color =
                            !session.rule0_draft.hybrid_counts_as_either_color;
                    }
                    "planeswalker_cmdr" => {
                        session.rule0_draft.allow_planeswalker_commander =
                            !session.rule0_draft.allow_planeswalker_commander;
                    }
                    "any_creature_cmdr" => {
                        session.rule0_draft.allow_any_creature_commander =
                            !session.rule0_draft.allow_any_creature_commander;
                    }
                    "free_tax" => {
                        session.rule0_draft.free_commander_tax =
                            !session.rule0_draft.free_commander_tax;
                    }
                    _ => {}
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::Rule0ToggleUnbanCard(card_name) => {
                let target_lower = card_name.trim().to_ascii_lowercase();
                let existed = session
                    .rule0_draft
                    .unbanned_cards
                    .iter()
                    .any(|c| c.eq_ignore_ascii_case(&target_lower));
                session
                    .rule0_draft
                    .unbanned_cards
                    .retain(|c| !c.eq_ignore_ascii_case(&target_lower));
                if !existed {
                    session
                        .rule0_draft
                        .house_banned_cards
                        .retain(|c| !c.eq_ignore_ascii_case(&target_lower));
                    session
                        .rule0_draft
                        .unbanned_cards
                        .insert(card_name.trim().to_owned());
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::Rule0ToggleHouseBanCard(card_name) => {
                let target_lower = card_name.trim().to_ascii_lowercase();
                let existed = session
                    .rule0_draft
                    .house_banned_cards
                    .iter()
                    .any(|c| c.eq_ignore_ascii_case(&target_lower));
                session
                    .rule0_draft
                    .house_banned_cards
                    .retain(|c| !c.eq_ignore_ascii_case(&target_lower));
                if !existed {
                    session
                        .rule0_draft
                        .unbanned_cards
                        .retain(|c| !c.eq_ignore_ascii_case(&target_lower));
                    session
                        .rule0_draft
                        .house_banned_cards
                        .insert(card_name.trim().to_owned());
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::Rule0SetCopyLimit(limit) => {
                session.rule0_draft.copy_limit_override = *limit;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::Rule0SetDeckSize { min, max } => {
                session.rule0_draft.min_deck_size = *min;
                session.rule0_draft.max_deck_size = *max;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::Rule0SetStartingLife(life) => {
                session.rule0_draft.starting_life = *life;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::Rule0SetMaxMv(max_mv) => {
                session.rule0_draft.max_mana_value = *max_mv;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::Rule0Apply => {
                session.apply_rule0_draft();
                continue;
            }
            ArenaButtonAction::DeckbuilderAction(db_input) => {
                session.apply_deckbuilder_input(db_input.clone());
                continue;
            }
            ArenaButtonAction::ToggleMtgaBox => {
                session.show_mtga_box = !session.show_mtga_box;
                session.mtga_export_preview = session.deckbuilder.export_mtga_text();
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::ImportMtgaBuffer => {
                let text = session.mtga_import_buffer.clone();
                session.apply_deckbuilder_input(DeckbuilderInput::ImportMtgaText { text });
                continue;
            }
            ArenaButtonAction::LoadSampleMtgaBuffer => {
                session.mtga_import_buffer =
                    crate::ruleset_bridge::SAMPLE_MTGA_COMMANDER_IMPORT.to_owned();
                session.show_mtga_box = true;
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
            ArenaButtonAction::UseDeckInLobby => {
                let mtga_text = session.deckbuilder.export_mtga_text();
                let deck_name = session.deckbuilder.deck_name.clone();
                let deck_id = session.active_custom_deck_slug();
                ArenaUiInput::UseDeckInLobby {
                    deck_id,
                    deck_name,
                    mtga_text,
                }
            }
            ArenaButtonAction::DeckbuilderPage(delta) => {
                if *delta < 0 {
                    session.collection_page = session
                        .collection_page
                        .saturating_sub(delta.unsigned_abs() as usize);
                } else {
                    session.collection_page =
                        session.collection_page.saturating_add(*delta as usize);
                }
                session.ui_revision = session.ui_revision.saturating_add(1);
                continue;
            }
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
                ArenaScreen::Deckbuilder => spawn_deckbuilder(parent, &session),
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
                    spawn_button(
                        row,
                        "Deckbuilder",
                        ArenaButtonAction::OpenDeckbuilder,
                        COLOR_TEAL,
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
                    "Deckbuilder",
                    ArenaButtonAction::OpenDeckbuilder,
                    COLOR_TEAL,
                    COLOR_PANEL_ALT,
                );
                spawn_button(
                    row,
                    if session.rule0_panel_open {
                        "Hide Rule-0 Panel"
                    } else {
                        "Rule-0 Ruleset"
                    },
                    ArenaButtonAction::ToggleRule0Panel,
                    COLOR_GOLD,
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

            spawn_lobby_rule0_panel(node, session);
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

fn spawn_lobby_rule0_panel(parent: &mut ChildSpawnerCommands, session: &ArenaGuiSessionResource) {
    let lobby = &session.gui.lobby;
    let is_admin = lobby.local_is_host();
    let active = &session.active_ruleset;
    let draft = &session.rule0_draft;

    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(10.0)),
                row_gap: Val::Px(6.0),
                border: UiRect::all(Val::Px(1.5)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(if is_admin { COLOR_GOLD } else { COLOR_TEAL }),
        ))
        .with_children(|panel| {
            let role_tag = if is_admin {
                "ADMIN EDIT"
            } else {
                "READ-ONLY (Host Controls Rule-0)"
            };
            spawn_label(
                panel,
                format!(
                    "Format: {}  |  Life: {}  |  Deck: {}{}  |  Copy Cap: {}  |  Color ID: {}  |  Banlist: {}  |  [{role_tag}]",
                    active.ruleset.display_name,
                    active.ruleset.starting_life,
                    active.ruleset.deck_size.min_deck_size,
                    active
                        .ruleset
                        .deck_size
                        .max_deck_size
                        .map_or_else(|| "+".to_owned(), |m| format!("-{m}")),
                    active
                        .ruleset
                        .deck_size
                        .copy_limit
                        .map_or_else(|| "Unl".to_owned(), |c| c.to_string()),
                    if active.ruleset.commander.color_identity.enforce_color_identity {
                        "ON"
                    } else {
                        "OFF"
                    },
                    if active.banlist_disabled { "OFF" } else { "ON" },
                ),
                12.0,
                COLOR_TEXT,
            );

            if !active.rule0_diffs.is_empty() {
                let badges = active
                    .rule0_diffs
                    .iter()
                    .map(|d| d.summary.as_str())
                    .collect::<Vec<_>>()
                    .join("  •  ");
                spawn_label(
                    panel,
                    format!("Active Rule-0 Overrides: {badges}"),
                    11.0,
                    COLOR_TEAL,
                );
            }

            if !session.rule0_panel_open {
                return;
            }

            if !is_admin {
                spawn_label(
                    panel,
                    format!(
                        "Viewing live ruleset hash {:#018x}. Only host seat {} may modify format or Rule-0 settings.",
                        active.effective_ruleset_hash, lobby.host_seat
                    ),
                    11.0,
                    COLOR_TEXT_MUTED,
                );
                return;
            }

            // Format Preset Selector
            spawn_label(panel, "Format Preset", 12.0, COLOR_GOLD);
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    for fmt in ef_format_ruleset_engine::FormatId::ALL {
                        let slug = fmt.slug();
                        let selected = draft.format_id == slug;
                        spawn_button(
                            row,
                            fmt.display_name(),
                            ArenaButtonAction::Rule0SelectFormat(slug.to_owned()),
                            if selected {
                                COLOR_EMERALD
                            } else {
                                COLOR_BORDER_MUTED
                            },
                            if selected { COLOR_PANEL_HOVER } else { COLOR_CARD },
                        );
                    }
                });

            // Rule-0 Toggle Knobs
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    let toggles = [
                        ("disable_banlist", "Disable Banlist", draft.disable_banlist),
                        ("enforce_color_identity", "Color Identity", draft.enforce_color_identity),
                        ("hybrid_either", "Hybrid Either", draft.hybrid_counts_as_either_color),
                        ("planeswalker_cmdr", "PW Cmdr", draft.allow_planeswalker_commander),
                        ("any_creature_cmdr", "Any Creature Cmdr", draft.allow_any_creature_commander),
                        ("free_tax", "Free Cmdr Tax", draft.free_commander_tax),
                    ];
                    for (key, label, on) in toggles {
                        spawn_button(
                            row,
                            format!("{label}: {}", if on { "ON" } else { "OFF" }),
                            ArenaButtonAction::Rule0TogglePolicy(key.to_owned()),
                            if on { COLOR_TEAL } else { COLOR_BORDER_MUTED },
                            COLOR_CARD,
                        );
                    }
                });

            // Numeric Rule-0 Presets (Copy Limit, Deck Size, Starting Life, Max MV)
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    for (lbl, limit) in [("Singleton (1)", Some(1)), ("4-of", Some(4)), ("Unl Copies", None)] {
                        let on = draft.copy_limit_override == limit;
                        spawn_button(
                            row,
                            lbl,
                            ArenaButtonAction::Rule0SetCopyLimit(limit),
                            if on { COLOR_GOLD } else { COLOR_BORDER_MUTED },
                            COLOR_CARD,
                        );
                    }
                    for (lbl, min, max) in [
                        ("50 Cards", 50, Some(50)),
                        ("60+ Cards", 60, None),
                        ("100 Cards", 100, Some(100)),
                    ] {
                        let on = draft.min_deck_size == min && draft.max_deck_size == max;
                        spawn_button(
                            row,
                            lbl,
                            ArenaButtonAction::Rule0SetDeckSize { min, max },
                            if on { COLOR_GOLD } else { COLOR_BORDER_MUTED },
                            COLOR_CARD,
                        );
                    }
                    for life in [20, 25, 40, 60] {
                        let on = draft.starting_life == life;
                        spawn_button(
                            row,
                            format!("{life} Life"),
                            ArenaButtonAction::Rule0SetStartingLife(life),
                            if on { COLOR_GOLD } else { COLOR_BORDER_MUTED },
                            COLOR_CARD,
                        );
                    }
                    for (lbl, cap) in [("Any MV", None), ("MV<=3", Some(3)), ("MV<=5", Some(5))] {
                        let on = draft.max_mana_value == cap;
                        spawn_button(
                            row,
                            lbl,
                            ArenaButtonAction::Rule0SetMaxMv(cap),
                            if on { COLOR_GOLD } else { COLOR_BORDER_MUTED },
                            COLOR_CARD,
                        );
                    }
                });

            // Quick Unban / House-Ban Iconic Card Toggles
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    for &card_name in QUICK_RULE0_CARDS {
                        let key = card_name.to_ascii_lowercase();
                        let unbanned = draft
                            .unbanned_cards
                            .iter()
                            .any(|c| c.eq_ignore_ascii_case(&key));
                        let banned = draft
                            .house_banned_cards
                            .iter()
                            .any(|c| c.eq_ignore_ascii_case(&key));
                        spawn_button(
                            row,
                            if unbanned {
                                format!("Unban ON: {card_name}")
                            } else {
                                format!("Unban {card_name}")
                            },
                            ArenaButtonAction::Rule0ToggleUnbanCard(card_name.to_owned()),
                            if unbanned { COLOR_TEAL } else { COLOR_BORDER_MUTED },
                            COLOR_CARD,
                        );
                        spawn_button(
                            row,
                            if banned {
                                format!("Ban ON: {card_name}")
                            } else {
                                format!("Ban {card_name}")
                            },
                            ArenaButtonAction::Rule0ToggleHouseBanCard(card_name.to_owned()),
                            if banned { COLOR_CRIMSON } else { COLOR_BORDER_MUTED },
                            COLOR_CARD,
                        );
                    }
                });

            // Apply Button
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(10.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    spawn_button(
                        row,
                        "Apply Ruleset",
                        ArenaButtonAction::Rule0Apply,
                        COLOR_EMERALD,
                        COLOR_PANEL_PRESSED,
                    );
                    spawn_label(
                        row,
                        format!("Draft: {}  |  Life: {}", draft.format_id, draft.starting_life),
                        11.0,
                        COLOR_TEXT_MUTED,
                    );
                });
        });
}

fn spawn_deckbuilder(parent: &mut ChildSpawnerCommands, session: &ArenaGuiSessionResource) {
    let db = &session.deckbuilder;
    let deck_view = db.active_deck_view();
    let analytics = &db.analytics;
    let legality = &db.legality;
    let all_rows = db.collection_rows();
    const PAGE_SIZE: usize = 8;
    let total_pages = all_rows.len().div_ceil(PAGE_SIZE).max(1);
    let page = session.collection_page.min(total_pages - 1);
    let start = page * PAGE_SIZE;
    let visible_rows = &all_rows[start..all_rows.len().min(start + PAGE_SIZE)];

    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(8.0),
                border: UiRect::all(Val::Px(1.5)),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|root| {
            // --- Header & Actions ---
            root.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(8.0),
                row_gap: Val::Px(4.0),
                ..Default::default()
            })
            .with_children(|bar| {
                spawn_label(
                    bar,
                    format!(
                        "MTG Arena Deckbuilder — {} ({})  [{}]",
                        deck_view.deck_name,
                        deck_view.count_indicator.label,
                        db.format.display_name(),
                    ),
                    17.0,
                    COLOR_GOLD,
                );
                let pill_color = if legality.is_legal {
                    COLOR_EMERALD
                } else {
                    COLOR_CRIMSON
                };
                spawn_label(
                    bar,
                    if legality.is_legal {
                        "LEGAL".to_owned()
                    } else {
                        format!("{} ERROR(S)", legality.error_count)
                    },
                    13.0,
                    pill_color,
                );
                spawn_button(
                    bar,
                    if session.show_mtga_box {
                        "Hide MTGA Box"
                    } else {
                        "MTGA Import/Export"
                    },
                    ArenaButtonAction::ToggleMtgaBox,
                    COLOR_SAPPHIRE,
                    COLOR_PANEL_ALT,
                );
                spawn_button(
                    bar,
                    "Save Deck",
                    ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::SaveCurrentDeck),
                    COLOR_GOLD,
                    COLOR_PANEL_ALT,
                );
                spawn_button(
                    bar,
                    "Use in Lobby",
                    ArenaButtonAction::UseDeckInLobby,
                    COLOR_EMERALD,
                    COLOR_PANEL_ALT,
                );
                spawn_button(
                    bar,
                    "Back",
                    ArenaButtonAction::CloseDeckbuilder,
                    COLOR_BORDER_MUTED,
                    COLOR_PANEL_ALT,
                );
            });

            // --- Format Picker Row ---
            root.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(4.0),
                row_gap: Val::Px(4.0),
                ..Default::default()
            })
            .with_children(|row| {
                for fmt in DbFormatId::ALL {
                    let active = db.format == fmt;
                    spawn_button(
                        row,
                        fmt.display_name(),
                        ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::SelectFormat {
                            format: fmt,
                        }),
                        if active {
                            COLOR_EMERALD
                        } else {
                            COLOR_BORDER_MUTED
                        },
                        if active {
                            COLOR_PANEL_HOVER
                        } else {
                            COLOR_CARD
                        },
                    );
                }
            });

            // --- Filter Bar (Search presets, Color Pips, Legality Pills, Sort) ---
            root.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(5.0),
                row_gap: Val::Px(4.0),
                ..Default::default()
            })
            .with_children(|row| {
                for (lbl, color) in [
                    ("W", ManaColor::White),
                    ("U", ManaColor::Blue),
                    ("B", ManaColor::Black),
                    ("R", ManaColor::Red),
                    ("G", ManaColor::Green),
                ] {
                    let on = db.filter.color_pips.colors.contains(color);
                    spawn_button(
                        row,
                        lbl,
                        ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::ToggleColorPip {
                            color,
                        }),
                        if on { COLOR_GOLD } else { COLOR_BORDER_MUTED },
                        COLOR_CARD,
                    );
                }
                spawn_button(
                    row,
                    "C",
                    ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::ToggleColorlessPip),
                    if db.filter.color_pips.colorless {
                        COLOR_GOLD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    COLOR_CARD,
                );
                for (lbl, flt) in [
                    ("All", LegalityFilter::All),
                    ("Legal", LegalityFilter::LegalOnly),
                    ("Illegal", LegalityFilter::BannedOrIllegal),
                    ("Rule-0", LegalityFilter::Rule0Unbanned),
                ] {
                    let on = db.filter.legality == flt;
                    spawn_button(
                        row,
                        lbl,
                        ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::SetLegalityFilter {
                            filter: flt,
                        }),
                        if on { COLOR_TEAL } else { COLOR_BORDER_MUTED },
                        COLOR_CARD,
                    );
                }
                spawn_button(
                    row,
                    if db.filter.commander_only {
                        "Cmdr Only: ON"
                    } else {
                        "Cmdr Only"
                    },
                    ArenaButtonAction::DeckbuilderAction(
                        DeckbuilderInput::SetCommanderOnlyFilter {
                            enabled: !db.filter.commander_only,
                        },
                    ),
                    if db.filter.commander_only {
                        COLOR_GOLD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    COLOR_CARD,
                );
                let next_sort = match db.filter.sort_by {
                    CollectionSort::ManaValue => CollectionSort::Name,
                    CollectionSort::Name => CollectionSort::Rarity,
                    CollectionSort::Rarity => CollectionSort::Color,
                    CollectionSort::Color => CollectionSort::ManaValue,
                };
                spawn_button(
                    row,
                    format!("Sort: {:?}", db.filter.sort_by),
                    ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::SetSortBy {
                        sort_by: next_sort,
                    }),
                    COLOR_SAPPHIRE,
                    COLOR_CARD,
                );
                for (lbl, q) in [
                    ("Find: Sol", "Sol"),
                    ("Find: Lotus", "Lotus"),
                    ("Find: Mana", "Mana"),
                ] {
                    spawn_button(
                        row,
                        lbl,
                        ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::SetSearchText {
                            text: q.to_owned(),
                        }),
                        COLOR_BORDER_MUTED,
                        COLOR_PANEL_ALT,
                    );
                }
                spawn_button(
                    row,
                    "Reset Filters",
                    ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::ResetFilters),
                    COLOR_BORDER_MUTED,
                    COLOR_PANEL_ALT,
                );
            });

            // --- Optional MTGA Import/Export Panel ---
            if session.show_mtga_box {
                root.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(8.0)),
                        row_gap: Val::Px(4.0),
                        border: UiRect::all(Val::Px(1.5)),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_PANEL_ALT),
                    BorderColor::all(COLOR_SAPPHIRE),
                ))
                .with_children(|mtga| {
                    spawn_label(mtga, "MTGA Import / Export Text", 12.0, COLOR_SAPPHIRE);
                    let preview_lines: String = session
                        .mtga_export_preview
                        .lines()
                        .take(6)
                        .collect::<Vec<_>>()
                        .join("  |  ");
                    spawn_label(
                        mtga,
                        format!("Export: {preview_lines}"),
                        10.0,
                        COLOR_TEXT_MUTED,
                    );
                    mtga.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(6.0),
                        ..Default::default()
                    })
                    .with_children(|row| {
                        spawn_button(
                            row,
                            "Load Sample Commander",
                            ArenaButtonAction::LoadSampleMtgaBuffer,
                            COLOR_GOLD,
                            COLOR_CARD,
                        );
                        spawn_button(
                            row,
                            "Import Buffer",
                            ArenaButtonAction::ImportMtgaBuffer,
                            COLOR_EMERALD,
                            COLOR_CARD,
                        );
                        spawn_button(
                            row,
                            "Export Active Deck",
                            ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::ExportMtgaText),
                            COLOR_SAPPHIRE,
                            COLOR_CARD,
                        );
                    });
                });
            }

            // --- Main Two-Column Area (Collection Browser + Active Deck/Curve/Legality) ---
            root.spawn(Node {
                width: Val::Percent(100.0),
                flex_grow: 1.0,
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(10.0),
                overflow: Overflow::clip(),
                ..Default::default()
            })
            .with_children(|cols| {
                // LEFT: Card Catalog / Collection Browser
                cols.spawn((
                    Node {
                        flex_grow: 1.2,
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(8.0)),
                        row_gap: Val::Px(4.0),
                        border: UiRect::all(Val::Px(1.0)),
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_BG),
                    BorderColor::all(COLOR_BORDER_MUTED),
                ))
                .with_children(|left| {
                    left.spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        ..Default::default()
                    })
                    .with_children(|hdr| {
                        spawn_label(
                            hdr,
                            format!(
                                "Card Catalog — {} match(es)  (Page {}/{total_pages})",
                                all_rows.len(),
                                page + 1
                            ),
                            13.0,
                            COLOR_GOLD,
                        );
                        hdr.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(4.0),
                            ..Default::default()
                        })
                        .with_children(|pager| {
                            spawn_button(
                                pager,
                                "Prev",
                                ArenaButtonAction::DeckbuilderPage(-1),
                                COLOR_BORDER_MUTED,
                                COLOR_CARD,
                            );
                            spawn_button(
                                pager,
                                "Next",
                                ArenaButtonAction::DeckbuilderPage(1),
                                COLOR_BORDER_MUTED,
                                COLOR_CARD,
                            );
                        });
                    });

                    for card in visible_rows {
                        let badge_color = match card.badge_tone {
                            ef_arena_deckbuilder_ui::BadgeTone::Green => COLOR_EMERALD,
                            ef_arena_deckbuilder_ui::BadgeTone::Red => COLOR_CRIMSON,
                            ef_arena_deckbuilder_ui::BadgeTone::Amber => COLOR_AMBER,
                            ef_arena_deckbuilder_ui::BadgeTone::Teal => COLOR_TEAL,
                        };
                        left.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
                                column_gap: Val::Px(6.0),
                                border: UiRect::all(Val::Px(1.0)),
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_CARD),
                            BorderColor::all(badge_color),
                        ))
                        .with_children(|r| {
                            spawn_label(
                                r,
                                format!(
                                    "[{}] {}  ({})  MV {}  {}",
                                    card.badge.label(),
                                    card.name,
                                    card.color_identity_label,
                                    card.mana_value,
                                    if card.copies_in_deck > 0 {
                                        format!("x{}", card.copies_in_deck)
                                    } else {
                                        String::new()
                                    },
                                ),
                                11.0,
                                badge_color,
                            );
                            r.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: Val::Px(4.0),
                                ..Default::default()
                            })
                            .with_children(|btns| {
                                if card.can_be_commander {
                                    spawn_button(
                                        btns,
                                        "Cmdr",
                                        ArenaButtonAction::DeckbuilderAction(
                                            DeckbuilderInput::SetCommander {
                                                card_name: card.name.clone(),
                                            },
                                        ),
                                        COLOR_GOLD,
                                        COLOR_PANEL_ALT,
                                    );
                                }
                                spawn_button(
                                    btns,
                                    "+Main",
                                    ArenaButtonAction::DeckbuilderAction(
                                        DeckbuilderInput::AddCard {
                                            section: DeckPaneSection::Mainboard,
                                            card_name: card.name.clone(),
                                            quantity: 1,
                                        },
                                    ),
                                    COLOR_EMERALD,
                                    COLOR_PANEL_ALT,
                                );
                                spawn_button(
                                    btns,
                                    "+SB",
                                    ArenaButtonAction::DeckbuilderAction(
                                        DeckbuilderInput::AddCard {
                                            section: DeckPaneSection::Sideboard,
                                            card_name: card.name.clone(),
                                            quantity: 1,
                                        },
                                    ),
                                    COLOR_SAPPHIRE,
                                    COLOR_PANEL_ALT,
                                );
                            });
                        });
                    }
                });

                // RIGHT: Active Decklist + Mana Curve + Clickable Legality Diagnostics
                cols.spawn((
                    Node {
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(8.0)),
                        row_gap: Val::Px(6.0),
                        border: UiRect::all(Val::Px(1.0)),
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_BG),
                    BorderColor::all(COLOR_BORDER_MUTED),
                ))
                .with_children(|right| {
                    // Commander Slot
                    let cmdr_label = deck_view
                        .commander
                        .as_ref()
                        .map_or_else(|| "None".to_owned(), |c| c.name.clone());
                    right
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            ..Default::default()
                        })
                        .with_children(|row| {
                            spawn_label(row, format!("Commander: {cmdr_label}"), 12.0, COLOR_GOLD);
                            if deck_view.commander.is_some() {
                                spawn_button(
                                    row,
                                    "Clear",
                                    ArenaButtonAction::DeckbuilderAction(
                                        DeckbuilderInput::ClearCommander,
                                    ),
                                    COLOR_BORDER_MUTED,
                                    COLOR_CARD,
                                );
                            }
                        });

                    // Mainboard Rows (bounded to keep UI tree clean)
                    spawn_label(
                        right,
                        format!(
                            "Mainboard ({})  |  Sideboard ({})  |  Avg MV: {}",
                            deck_view.count_indicator.mainboard,
                            deck_view.count_indicator.sideboard,
                            analytics.format_avg_mv(),
                        ),
                        11.0,
                        COLOR_TEXT_MUTED,
                    );
                    for entry in deck_view.mainboard.iter().take(6) {
                        right
                            .spawn(Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                ..Default::default()
                            })
                            .with_children(|row| {
                                spawn_label(
                                    row,
                                    format!(
                                        "{}x {} [{}]",
                                        entry.quantity,
                                        entry.name,
                                        entry.badge.label()
                                    ),
                                    11.0,
                                    if entry.badge.is_illegal() {
                                        COLOR_CRIMSON
                                    } else {
                                        COLOR_TEXT
                                    },
                                );
                                row.spawn(Node {
                                    flex_direction: FlexDirection::Row,
                                    column_gap: Val::Px(3.0),
                                    ..Default::default()
                                })
                                .with_children(|btns| {
                                    spawn_button(
                                        btns,
                                        "-",
                                        ArenaButtonAction::DeckbuilderAction(
                                            DeckbuilderInput::DecrementCard {
                                                section: DeckPaneSection::Mainboard,
                                                card_name: entry.name.clone(),
                                            },
                                        ),
                                        COLOR_BORDER_MUTED,
                                        COLOR_CARD,
                                    );
                                    spawn_button(
                                        btns,
                                        "+",
                                        ArenaButtonAction::DeckbuilderAction(
                                            DeckbuilderInput::IncrementCard {
                                                section: DeckPaneSection::Mainboard,
                                                card_name: entry.name.clone(),
                                            },
                                        ),
                                        COLOR_BORDER_MUTED,
                                        COLOR_CARD,
                                    );
                                });
                            });
                    }
                    if deck_view.mainboard.len() > 6 {
                        spawn_label(
                            right,
                            format!("+{} more mainboard entries", deck_view.mainboard.len() - 6),
                            10.0,
                            COLOR_TEXT_MUTED,
                        );
                    }

                    // Mana Curve Histogram (0..=7+)
                    spawn_label(right, "Mana Curve", 12.0, COLOR_SAPPHIRE);
                    let max_bucket = analytics
                        .mana_curve
                        .iter()
                        .copied()
                        .max()
                        .unwrap_or(1)
                        .max(1);
                    right
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            height: Val::Px(46.0),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::FlexEnd,
                            column_gap: Val::Px(4.0),
                            ..Default::default()
                        })
                        .with_children(|chart| {
                            for (idx, &count) in analytics.mana_curve.iter().enumerate() {
                                let bar_h = 6.0 + (count as f32 / max_bucket as f32) * 28.0;
                                chart
                                    .spawn(Node {
                                        flex_grow: 1.0,
                                        flex_direction: FlexDirection::Column,
                                        align_items: AlignItems::Center,
                                        row_gap: Val::Px(1.0),
                                        ..Default::default()
                                    })
                                    .with_children(|col| {
                                        col.spawn((
                                            Node {
                                                width: Val::Percent(80.0),
                                                height: Val::Px(bar_h),
                                                ..Default::default()
                                            },
                                            BackgroundColor(if count > 0 {
                                                COLOR_SAPPHIRE
                                            } else {
                                                COLOR_BORDER_MUTED
                                            }),
                                        ));
                                        let lbl = if idx == 7 {
                                            format!("7+:{count}")
                                        } else {
                                            format!("{idx}:{count}")
                                        };
                                        spawn_label(col, lbl, 9.0, COLOR_TEXT_MUTED);
                                    });
                            }
                        });

                    // Clickable Legality Diagnostics
                    spawn_label(
                        right,
                        format!("Legality Diagnostics ({} issues)", legality.issues.len()),
                        12.0,
                        if legality.is_legal {
                            COLOR_EMERALD
                        } else {
                            COLOR_CRIMSON
                        },
                    );
                    for issue in legality.issues.iter().take(4) {
                        spawn_button(
                            right,
                            format!("[{}] {}", issue.badge.label(), issue.message),
                            ArenaButtonAction::DeckbuilderAction(
                                DeckbuilderInput::ClickDiagnosticIssue { issue_id: issue.id },
                            ),
                            if matches!(
                                issue.severity,
                                ef_arena_deckbuilder_ui::DiagnosticSeverity::Error
                            ) {
                                COLOR_CRIMSON
                            } else {
                                COLOR_TEAL
                            },
                            COLOR_CARD,
                        );
                    }

                    // Saved Decks Quick Load
                    if !db.saved_decks.decks.is_empty() {
                        spawn_label(right, "Saved Decks", 11.0, COLOR_GOLD);
                        right
                            .spawn(Node {
                                flex_direction: FlexDirection::Row,
                                flex_wrap: FlexWrap::Wrap,
                                column_gap: Val::Px(4.0),
                                ..Default::default()
                            })
                            .with_children(|row| {
                                for saved in db.saved_decks.decks.values().take(4) {
                                    spawn_button(
                                        row,
                                        saved.name.clone(),
                                        ArenaButtonAction::DeckbuilderAction(
                                            DeckbuilderInput::LoadSavedDeck {
                                                deck_id: saved.id.clone(),
                                            },
                                        ),
                                        COLOR_GOLD,
                                        COLOR_PANEL_ALT,
                                    );
                                }
                            });
                    }
                });
            });
        });
}
