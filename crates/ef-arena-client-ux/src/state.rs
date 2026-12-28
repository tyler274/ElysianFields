//! Unified `ArenaClientUxState` ViewModel and deterministic reducer coordinating the
//! lobby browser, targeting overlay, stack/priority controls, card inspector, zone drawer,
//! blocker-order combat modal, phase stops bar, and CR 903.9a command-zone modal.

use ef_arena_gui_state::{GuiTableView, PhaseStop, ToastSeverity};
use serde::{Deserialize, Serialize};

use crate::combat_modal::{
    AttackerDamageProfile, BlockerOrderEntry, BlockerOrderModal, ConfirmedBlockerOrder,
};
use crate::digest::json_digest;
use crate::inspector::{CardInspectorPanel, InspectableCardView};
use crate::lobby_browser::{
    CreateRoomRequest, LobbyBrowserState, LobbyRoomFormat, RoomSummaryView, SpectatorPolicy,
};
use crate::phase_and_cz::{
    CommandZoneDecision, CommandZonePromptModal, PendingCommandZonePrompt, PhaseStopsBar,
    TurnOwnership,
};
use crate::stack_priority::{FullControlHold, PriorityYieldMode, StackInspectorState};
use crate::targeting::{
    ConfirmedTargetingSelection, TargetAnchor, TargetingConstraints, TargetingOverlay, UiPoint,
};
use crate::zone_drawer::{
    CardTypeTab, DrawerZoneKind, ZoneCardClickOutcome, ZoneCardEntry, ZoneDrawerState,
    ZoneSortOrder,
};

/// Maximum concurrent client UX toast notifications retained.
pub const MAX_UX_TOASTS: usize = 8;
/// Default toast lifetime in deterministic UI ticks (3 seconds at 60 Hz).
pub const DEFAULT_UX_TOAST_TTL_TICKS: u64 = 180;

/// Expiring notification banner owned by [`ArenaClientUxState`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientUxToast {
    /// Monotonic toast ID.
    pub id: u64,
    /// Short machine-readable reason code.
    pub code: String,
    /// Human-readable banner message.
    pub message: String,
    /// Severity level reused from `ef-arena-gui-state`.
    pub severity: ToastSeverity,
    /// Tick when the toast expires.
    pub expires_at_tick: u64,
}

/// Every user interaction and server snapshot event processed by [`ArenaClientUxState::apply`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientUxInput {
    // --- Dedicated Server Lobby Browser ---
    /// Request a fresh room list from the dedicated server.
    RefreshLobbyRooms,
    /// Apply a refreshed room list snapshot.
    SyncLobbyRooms(Vec<RoomSummaryView>),
    /// Update lobby search query.
    SetLobbySearch(String),
    /// Filter lobby rooms by format (`None` = all formats).
    SetLobbyFormatFilter(Option<LobbyRoomFormat>),
    /// Toggle open-seats-only filter.
    ToggleLobbyOpenSeatsOnly,
    /// Toggle spectatable-only filter.
    ToggleLobbySpectatableOnly,
    /// Toggle public-only filter (hides password-protected rooms).
    ToggleLobbyPublicOnly,
    /// Reset all lobby filters.
    ClearLobbyFilters,
    /// Click Join on a room row.
    ClickJoinRoom { room_id: String },
    /// Update the password input field inside the password prompt modal.
    SetPasswordInput(String),
    /// Submit the open password prompt modal.
    SubmitRoomPassword,
    /// Record a server rejection for the attempted room password.
    RejectRoomPassword { room_id: String, message: String },
    /// Click Spectate on a room row.
    ClickSpectateRoom { room_id: String },
    /// Open or close the Create Room modal.
    SetCreateRoomModalOpen(bool),
    /// Configure the Create Room form fields.
    UpdateCreateRoomForm {
        name: String,
        format: LobbyRoomFormat,
        rule_zero_preset: String,
        chess_clock_secs: u32,
        max_seats: u8,
        spectator_policy: SpectatorPolicy,
        password: String,
    },
    /// Submit the Create Room form.
    SubmitCreateRoom,

    // --- Interactive Targeting Overlay ---
    /// Register or update a viewport coordinate for a target/source anchor.
    RegisterAnchor {
        anchor: TargetAnchor,
        point: UiPoint,
    },
    /// Enter interactive targeting mode.
    BeginTargeting {
        source: TargetAnchor,
        source_name: String,
        prompt: String,
        legal_targets: Vec<TargetAnchor>,
        constraints: TargetingConstraints,
    },
    /// Hover a potential target for live Bezier arrow preview.
    HoverTarget(Option<TargetAnchor>),
    /// Click a target anchor (toggles selection under min/max rules).
    ClickTarget(TargetAnchor),
    /// Confirm the selected targets.
    ConfirmTargeting,
    /// Cancel targeting mode explicitly.
    CancelTargeting,

    // --- Stack Visualizer & Priority Controls ---
    /// Click `Respond` on the stack strip (holds priority / enables step full control).
    ClickRespondToStack,
    /// Click `Resolve Top` (or `Pass Priority` if stack empty).
    ClickResolveTop,
    /// Toggle `Auto-Pass Stack (F2)`.
    PressF2AutoPassStack,
    /// Toggle `Auto-Pass Until End Step (F6)`.
    PressF6AutoPassEndStep,
    /// Toggle `Hold Full Control (Ctrl)`.
    PressCtrlFullControl,
    /// Focus a specific stack item to inspect its outgoing target links.
    FocusStackItem(Option<u64>),
    /// Advance into a new turn (resets F6 and single-step full control).
    NotifyNewTurn,

    // --- Card Zoom & Oracle Hover Inspector ---
    /// Hover a card to preview it in the inspector.
    HoverInspectCard(Option<InspectableCardView>),
    /// Pin a card in the inspector.
    PinInspectCard(InspectableCardView),
    /// Unpin any locked card in the inspector.
    UnpinInspectCard,
    /// Toggle front/back face preview for a double-faced card.
    ToggleInspectorFlipFace,
    /// Adjust inspector zoom percentage (`100..=250`).
    SetInspectorZoom(u16),
    /// Toggle rulings tips inside the inspector.
    ToggleInspectorRulings,

    // --- Zone Drawer Viewer ---
    /// Load or refresh cached cards for a seat's zone (redacts opponent libraries).
    SyncZoneCards {
        seat: u8,
        zone: DrawerZoneKind,
        cards: Vec<ZoneCardEntry>,
    },
    /// Open a zone drawer tab for `target_seat`.
    OpenZoneDrawer {
        target_seat: u8,
        zone: DrawerZoneKind,
    },
    /// Begin a server-authorized local tutor search in the player's own library.
    BeginTutorSearch { library_cards: Vec<ZoneCardEntry> },
    /// End any active tutor search and purge cached private library entries.
    EndTutorSearch,
    /// Close the zone drawer.
    CloseZoneDrawer,
    /// Set zone drawer search text.
    SetZoneSearch(String),
    /// Select a card-type filter tab inside the zone drawer.
    SetZoneTypeTab(CardTypeTab),
    /// Set sorting inside the zone drawer.
    SetZoneSortOrder(ZoneSortOrder),
    /// Click a card entry inside the open zone drawer.
    ClickZoneCard { object_id: u64 },

    // --- Combat Blocker Damage Assignment Order Modal ---
    /// Open the blocker-order modal for an attacker blocked by multiple creatures.
    OpenBlockerOrderModal {
        attacker_id: u64,
        attacker_name: String,
        attacker_power: i32,
        defender_seat: u8,
        profile: AttackerDamageProfile,
        blockers: Vec<BlockerOrderEntry>,
    },
    /// Move a blocker one slot earlier in the damage queue.
    MoveBlockerUp { blocker_id: u64 },
    /// Move a blocker one slot later in the damage queue.
    MoveBlockerDown { blocker_id: u64 },
    /// Move a blocker directly to `target_index`.
    MoveBlockerTo {
        blocker_id: u64,
        target_index: usize,
    },
    /// Override damage assigned to a specific blocker.
    SetBlockerManualDamage { blocker_id: u64, damage: i32 },
    /// Clear manual damage overrides and restore auto lethal split.
    ResetBlockerDamageAuto,
    /// Confirm the blocker order and damage assignment.
    ConfirmBlockerOrder,

    // --- Phase Stops & CR 903.9a Command-Zone Prompt ---
    /// Toggle a phase stop on either the own-turn or opponent-turn track.
    TogglePhaseStop {
        owner: TurnOwnership,
        stop: PhaseStop,
    },
    /// Enqueue a CR 903.9a command-zone replacement modal prompt.
    EnqueueCommandZonePrompt(PendingCommandZonePrompt),
    /// Resolve the active CR 903.9a prompt.
    ChooseCommandZoneAction { decision: CommandZoneDecision },

    // --- Global Snapshot, Hotkeys & Clock ---
    /// Synchronize stack, phase, turn ownership, and priority directly from a `GuiTableView`.
    SyncFromTableView(Box<GuiTableView>),
    /// Handle the Escape key (closes the topmost transient modal/overlay cleanly).
    PressEscape,
    /// Advance deterministic UI clock ticks (expires old toasts).
    AdvanceTicks { delta: u64 },
}

/// Outbound actions emitted by [`ArenaClientUxState::apply`] for `ef-arena-bevy-gui` and networking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientUxAction {
    /// Fetch room list from the dedicated server.
    RequestRoomList,
    /// Join a dedicated server room.
    JoinRoom {
        room_id: String,
        password: Option<String>,
    },
    /// Spectate a dedicated server room (strict hand redaction enforced server-side).
    SpectateRoom { room_id: String },
    /// Create a new room on the dedicated server.
    CreateRoom(CreateRoomRequest),
    /// Submit confirmed targeting selection.
    ConfirmTargets(ConfirmedTargetingSelection),
    /// Hold priority to respond to the stack.
    RespondToStack,
    /// Resolve the top stack entry (or pass priority when stack is empty).
    ResolveTopOfStack,
    /// Notify dedicated server of updated auto-yield mode (`F2` / `F6` / `None`).
    SetPriorityYieldMode(PriorityYieldMode),
    /// Notify frontend of full-control hold state change.
    SetFullControl(FullControlHold),
    /// Inspect/pin a card object requested from a zone drawer.
    InspectObjectId { object_id: u64 },
    /// Pick a card during an active library tutor search.
    PickTutorCard { object_id: u64, name: String },
    /// Submit confirmed combat blocker order and damage split.
    ConfirmBlockerOrder(ConfirmedBlockerOrder),
    /// Submit CR 903.9a command-zone choice.
    ResolveCommandZoneChoice {
        prompt_id: u64,
        commander_id: u64,
        decision: CommandZoneDecision,
    },
    /// Notify frontend of an updated phase-stop preference.
    PhaseStopChanged {
        owner: TurnOwnership,
        stop: PhaseStop,
        enabled: bool,
    },
    /// Display a toast banner.
    ShowToast(ClientUxToast),
    /// Play a UI sound cue.
    PlaySfxCue(String),
}

/// Unified pure-Rust ViewModel for the MTG Arena multiplayer client UX.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaClientUxState {
    /// Local player seat index (`0..=3`).
    pub local_seat: u8,
    /// Dedicated server lobby browser state.
    pub lobby_browser: LobbyBrowserState,
    /// Interactive targeting arrows and multi-target selector.
    pub targeting: TargetingOverlay,
    /// LIFO stack visualizer and F2/F6/Ctrl priority controls.
    pub stack_inspector: StackInspectorState,
    /// Floating card zoom and oracle hover inspector (supports DFC flip).
    pub card_inspector: CardInspectorPanel,
    /// Graveyard / Exile / Command Zone / Tutor Library drawer viewer.
    pub zone_drawer: ZoneDrawerState,
    /// Multi-blocker combat damage order and trample preview modal.
    pub blocker_order: BlockerOrderModal,
    /// Dual-track own/opponent turn phase stop bar.
    pub phase_stops: PhaseStopsBar,
    /// CR 903.9a Command-Zone replacement choice modal queue.
    pub command_zone_prompt: CommandZonePromptModal,
    /// Expiring notification toasts.
    pub toasts: Vec<ClientUxToast>,
    /// Deterministic UI tick clock.
    pub current_tick: u64,
    next_toast_id: u64,
}

impl Default for ArenaClientUxState {
    fn default() -> Self {
        Self::new(0)
    }
}

impl ArenaClientUxState {
    /// Creates a fresh [`ArenaClientUxState`] for `local_seat`.
    #[must_use]
    pub fn new(local_seat: u8) -> Self {
        Self {
            local_seat,
            lobby_browser: LobbyBrowserState::new(),
            targeting: TargetingOverlay::new(),
            stack_inspector: StackInspectorState::new(local_seat),
            card_inspector: CardInspectorPanel::new(),
            zone_drawer: ZoneDrawerState::new(local_seat),
            blocker_order: BlockerOrderModal::new(),
            phase_stops: PhaseStopsBar::new(),
            command_zone_prompt: CommandZonePromptModal::new(),
            toasts: Vec::new(),
            current_tick: 0,
            next_toast_id: 1,
        }
    }

    /// Processes a single [`ClientUxInput`] deterministically and returns emitted actions.
    pub fn apply(&mut self, input: ClientUxInput) -> Vec<ClientUxAction> {
        let mut actions = Vec::new();
        match input {
            // --- Lobby Browser ---
            ClientUxInput::RefreshLobbyRooms => {
                self.lobby_browser.begin_refresh();
                actions.push(ClientUxAction::RequestRoomList);
            }
            ClientUxInput::SyncLobbyRooms(rooms) => {
                self.lobby_browser.apply_refresh(rooms, self.current_tick);
            }
            ClientUxInput::SetLobbySearch(query) => {
                self.lobby_browser.filter.search_query = query;
            }
            ClientUxInput::SetLobbyFormatFilter(fmt) => {
                self.lobby_browser.filter.format = fmt;
            }
            ClientUxInput::ToggleLobbyOpenSeatsOnly => {
                self.lobby_browser.filter.open_seats_only =
                    !self.lobby_browser.filter.open_seats_only;
            }
            ClientUxInput::ToggleLobbySpectatableOnly => {
                self.lobby_browser.filter.spectatable_only =
                    !self.lobby_browser.filter.spectatable_only;
            }
            ClientUxInput::ToggleLobbyPublicOnly => {
                self.lobby_browser.filter.public_only = !self.lobby_browser.filter.public_only;
            }
            ClientUxInput::ClearLobbyFilters => {
                self.lobby_browser.clear_filters();
            }
            ClientUxInput::ClickJoinRoom { room_id } => {
                match self.lobby_browser.request_join(&room_id) {
                    Ok(Some(id)) => {
                        actions.push(ClientUxAction::JoinRoom {
                            room_id: id,
                            password: None,
                        });
                    }
                    Ok(None) => {
                        actions.push(ClientUxAction::PlaySfxCue("ui_modal_open".to_string()));
                    }
                    Err(err) => {
                        self.push_toast(
                            "JOIN_DENIED",
                            err.to_string(),
                            ToastSeverity::Warning,
                            &mut actions,
                        );
                    }
                }
            }
            ClientUxInput::SetPasswordInput(pw) => {
                if let Some(modal) = self.lobby_browser.password_prompt.as_mut() {
                    modal.entered_password = pw;
                    modal.error_message = None;
                }
            }
            ClientUxInput::SubmitRoomPassword => match self.lobby_browser.submit_password() {
                Ok((room_id, password)) => {
                    actions.push(ClientUxAction::JoinRoom {
                        room_id,
                        password: Some(password),
                    });
                }
                Err(err) => {
                    self.push_toast(
                        "PASSWORD_INVALID",
                        err.to_string(),
                        ToastSeverity::Warning,
                        &mut actions,
                    );
                }
            },
            ClientUxInput::RejectRoomPassword { room_id, message } => {
                self.lobby_browser.reject_password(&room_id, message);
                actions.push(ClientUxAction::PlaySfxCue("ui_error".to_string()));
            }
            ClientUxInput::ClickSpectateRoom { room_id } => {
                match self.lobby_browser.request_spectate(&room_id) {
                    Ok(id) => actions.push(ClientUxAction::SpectateRoom { room_id: id }),
                    Err(err) => {
                        self.push_toast(
                            "SPECTATE_DENIED",
                            err.to_string(),
                            ToastSeverity::Warning,
                            &mut actions,
                        );
                    }
                }
            }
            ClientUxInput::SetCreateRoomModalOpen(open) => {
                self.lobby_browser.create_modal_open = open;
            }
            ClientUxInput::UpdateCreateRoomForm {
                name,
                format,
                rule_zero_preset,
                chess_clock_secs,
                max_seats,
                spectator_policy,
                password,
            } => {
                self.lobby_browser.create_form.name = name;
                self.lobby_browser.create_form.format = format;
                self.lobby_browser.create_form.rule_zero_preset = rule_zero_preset;
                self.lobby_browser.create_form.chess_clock_secs = chess_clock_secs;
                self.lobby_browser.create_form.max_seats = max_seats;
                self.lobby_browser.create_form.spectator_policy = spectator_policy;
                self.lobby_browser.create_form.password = password;
            }
            ClientUxInput::SubmitCreateRoom => match self.lobby_browser.submit_create_room() {
                Ok(req) => actions.push(ClientUxAction::CreateRoom(req)),
                Err(err) => {
                    self.push_toast(
                        "INVALID_ROOM",
                        err.to_string(),
                        ToastSeverity::RulesViolation,
                        &mut actions,
                    );
                }
            },

            // --- Targeting Overlay ---
            ClientUxInput::RegisterAnchor { anchor, point } => {
                self.targeting.register_anchor(&anchor, point);
            }
            ClientUxInput::BeginTargeting {
                source,
                source_name,
                prompt,
                legal_targets,
                constraints,
            } => {
                if let Err(err) =
                    self.targeting
                        .begin(source, source_name, prompt, legal_targets, constraints)
                {
                    self.push_toast(
                        "TARGETING_FAILED",
                        err.to_string(),
                        ToastSeverity::RulesViolation,
                        &mut actions,
                    );
                } else {
                    actions.push(ClientUxAction::PlaySfxCue("ui_target_open".to_string()));
                }
            }
            ClientUxInput::HoverTarget(anchor) => {
                self.targeting.hover_target(anchor);
            }
            ClientUxInput::ClickTarget(anchor) => match self.targeting.toggle_target(anchor) {
                Ok(selected) => {
                    let cue = if selected {
                        "ui_target_select"
                    } else {
                        "ui_target_deselect"
                    };
                    actions.push(ClientUxAction::PlaySfxCue(cue.to_string()));
                }
                Err(err) => {
                    self.push_toast(
                        "ILLEGAL_TARGET",
                        err.to_string(),
                        ToastSeverity::RulesViolation,
                        &mut actions,
                    );
                }
            },
            ClientUxInput::ConfirmTargeting => match self.targeting.confirm() {
                Ok(selection) => {
                    actions.push(ClientUxAction::ConfirmTargets(selection));
                    actions.push(ClientUxAction::PlaySfxCue("ui_target_confirm".to_string()));
                }
                Err(err) => {
                    self.push_toast(
                        "TARGET_COUNT_INVALID",
                        err.to_string(),
                        ToastSeverity::RulesViolation,
                        &mut actions,
                    );
                }
            },
            ClientUxInput::CancelTargeting => {
                self.targeting.cancel();
                actions.push(ClientUxAction::PlaySfxCue("ui_cancel".to_string()));
            }

            // --- Stack & Priority ---
            ClientUxInput::ClickRespondToStack => {
                if self.stack_inspector.local_has_priority()
                    && !self.stack_inspector.entries.is_empty()
                {
                    self.stack_inspector.yield_mode = PriorityYieldMode::None;
                    self.stack_inspector.full_control = FullControlHold::HoldStep;
                    actions.push(ClientUxAction::RespondToStack);
                    actions.push(ClientUxAction::SetFullControl(FullControlHold::HoldStep));
                } else {
                    self.push_toast(
                        "CANNOT_RESPOND",
                        "Cannot respond without priority and an active stack.".to_string(),
                        ToastSeverity::Warning,
                        &mut actions,
                    );
                }
            }
            ClientUxInput::ClickResolveTop => {
                if self.stack_inspector.local_has_priority() {
                    actions.push(ClientUxAction::ResolveTopOfStack);
                } else {
                    self.push_toast(
                        "NO_PRIORITY",
                        "You do not currently hold priority.".to_string(),
                        ToastSeverity::Warning,
                        &mut actions,
                    );
                }
            }
            ClientUxInput::PressF2AutoPassStack => {
                let mode = self.stack_inspector.toggle_auto_pass_stack_f2();
                actions.push(ClientUxAction::SetPriorityYieldMode(mode));
                actions.push(ClientUxAction::SetFullControl(
                    self.stack_inspector.full_control,
                ));
            }
            ClientUxInput::PressF6AutoPassEndStep => {
                let mode = self.stack_inspector.toggle_auto_pass_end_step_f6();
                actions.push(ClientUxAction::SetPriorityYieldMode(mode));
                actions.push(ClientUxAction::SetFullControl(
                    self.stack_inspector.full_control,
                ));
            }
            ClientUxInput::PressCtrlFullControl => {
                let fc = self.stack_inspector.toggle_full_control();
                actions.push(ClientUxAction::SetFullControl(fc));
                if fc.is_active() {
                    actions.push(ClientUxAction::SetPriorityYieldMode(
                        PriorityYieldMode::None,
                    ));
                }
            }
            ClientUxInput::FocusStackItem(stack_id) => {
                self.stack_inspector.focused_stack_id = stack_id;
            }
            ClientUxInput::NotifyNewTurn => {
                self.stack_inspector.on_new_turn();
                actions.push(ClientUxAction::SetPriorityYieldMode(
                    self.stack_inspector.yield_mode,
                ));
                actions.push(ClientUxAction::SetFullControl(
                    self.stack_inspector.full_control,
                ));
            }

            // --- Card Inspector ---
            ClientUxInput::HoverInspectCard(card) => match card {
                Some(c) => self.card_inspector.hover(c),
                None => self.card_inspector.clear_hover(),
            },
            ClientUxInput::PinInspectCard(card) => {
                self.card_inspector.pin(card);
                actions.push(ClientUxAction::PlaySfxCue("ui_card_pin".to_string()));
            }
            ClientUxInput::UnpinInspectCard => {
                self.card_inspector.unpin();
            }
            ClientUxInput::ToggleInspectorFlipFace => {
                if self.card_inspector.toggle_flip_face() {
                    actions.push(ClientUxAction::PlaySfxCue("ui_card_flip".to_string()));
                }
            }
            ClientUxInput::SetInspectorZoom(percent) => {
                self.card_inspector.set_zoom_percent(percent);
            }
            ClientUxInput::ToggleInspectorRulings => {
                self.card_inspector.toggle_rulings();
            }

            // --- Zone Drawer ---
            ClientUxInput::SyncZoneCards { seat, zone, cards } => {
                if let Err(err) = self.zone_drawer.set_zone_cards(seat, zone, cards) {
                    self.push_toast(
                        "ZONE_REDACTED",
                        err.to_string(),
                        ToastSeverity::RulesViolation,
                        &mut actions,
                    );
                }
            }
            ClientUxInput::OpenZoneDrawer { target_seat, zone } => {
                if let Err(err) = self.zone_drawer.open_zone(target_seat, zone) {
                    self.push_toast(
                        "ZONE_ACCESS_DENIED",
                        err.to_string(),
                        ToastSeverity::RulesViolation,
                        &mut actions,
                    );
                } else {
                    actions.push(ClientUxAction::PlaySfxCue("ui_drawer_open".to_string()));
                }
            }
            ClientUxInput::BeginTutorSearch { library_cards } => {
                self.zone_drawer.begin_tutor_search(library_cards);
                actions.push(ClientUxAction::PlaySfxCue("ui_drawer_open".to_string()));
            }
            ClientUxInput::EndTutorSearch => {
                self.zone_drawer.end_tutor_search();
            }
            ClientUxInput::CloseZoneDrawer => {
                self.zone_drawer.close();
            }
            ClientUxInput::SetZoneSearch(query) => {
                self.zone_drawer.search_query = query;
            }
            ClientUxInput::SetZoneTypeTab(tab) => {
                self.zone_drawer.active_tab = tab;
            }
            ClientUxInput::SetZoneSortOrder(order) => {
                self.zone_drawer.sort_order = order;
            }
            ClientUxInput::ClickZoneCard { object_id } => {
                if let Some(outcome) = self
                    .zone_drawer
                    .click_card(object_id, self.targeting.active)
                {
                    match outcome {
                        ZoneCardClickOutcome::SelectTarget(anchor) => {
                            actions.extend(self.apply(ClientUxInput::ClickTarget(anchor)));
                        }
                        ZoneCardClickOutcome::SelectTutorCard { object_id, name } => {
                            actions.push(ClientUxAction::PickTutorCard { object_id, name });
                        }
                        ZoneCardClickOutcome::InspectCard { object_id } => {
                            actions.push(ClientUxAction::InspectObjectId { object_id });
                        }
                    }
                }
            }

            // --- Blocker Order Modal ---
            ClientUxInput::OpenBlockerOrderModal {
                attacker_id,
                attacker_name,
                attacker_power,
                defender_seat,
                profile,
                blockers,
            } => {
                self.blocker_order.open_for(
                    attacker_id,
                    attacker_name,
                    attacker_power,
                    defender_seat,
                    profile,
                    blockers,
                );
                actions.push(ClientUxAction::PlaySfxCue("ui_modal_open".to_string()));
            }
            ClientUxInput::MoveBlockerUp { blocker_id } => {
                let _ = self.blocker_order.move_up(blocker_id);
            }
            ClientUxInput::MoveBlockerDown { blocker_id } => {
                let _ = self.blocker_order.move_down(blocker_id);
            }
            ClientUxInput::MoveBlockerTo {
                blocker_id,
                target_index,
            } => {
                let _ = self.blocker_order.move_to_index(blocker_id, target_index);
            }
            ClientUxInput::SetBlockerManualDamage { blocker_id, damage } => {
                if let Err(err) = self.blocker_order.set_manual_damage(blocker_id, damage) {
                    self.push_toast(
                        "BLOCKER_ORDER_ERROR",
                        err.to_string(),
                        ToastSeverity::RulesViolation,
                        &mut actions,
                    );
                }
            }
            ClientUxInput::ResetBlockerDamageAuto => {
                self.blocker_order.clear_manual_overrides();
            }
            ClientUxInput::ConfirmBlockerOrder => match self.blocker_order.confirm() {
                Ok(order) => {
                    actions.push(ClientUxAction::ConfirmBlockerOrder(order));
                    actions.push(ClientUxAction::PlaySfxCue("ui_combat_confirm".to_string()));
                }
                Err(err) => {
                    self.push_toast(
                        "ILLEGAL_DAMAGE_SPLIT",
                        err.to_string(),
                        ToastSeverity::RulesViolation,
                        &mut actions,
                    );
                }
            },

            // --- Phase Stops & CR 903.9a ---
            ClientUxInput::TogglePhaseStop { owner, stop } => {
                let enabled = self.phase_stops.toggle(owner, stop);
                actions.push(ClientUxAction::PhaseStopChanged {
                    owner,
                    stop,
                    enabled,
                });
                actions.push(ClientUxAction::PlaySfxCue("ui_stop_toggle".to_string()));
            }
            ClientUxInput::EnqueueCommandZonePrompt(prompt) => {
                self.command_zone_prompt.enqueue(prompt);
                actions.push(ClientUxAction::PlaySfxCue("ui_modal_open".to_string()));
            }
            ClientUxInput::ChooseCommandZoneAction { decision } => {
                if let Some((prompt, choice)) = self.command_zone_prompt.resolve_active(decision) {
                    actions.push(ClientUxAction::ResolveCommandZoneChoice {
                        prompt_id: prompt.prompt_id,
                        commander_id: prompt.commander_id,
                        decision: choice,
                    });
                    actions.push(ClientUxAction::PlaySfxCue("ui_modal_confirm".to_string()));
                }
            }

            // --- Global Sync & Hotkeys ---
            ClientUxInput::SyncFromTableView(table) => {
                self.sync_from_table_view(&table);
            }
            ClientUxInput::PressEscape => {
                if self.targeting.active {
                    self.targeting.cancel();
                    actions.push(ClientUxAction::PlaySfxCue("ui_cancel".to_string()));
                } else if self.lobby_browser.password_prompt.is_some() {
                    self.lobby_browser.password_prompt = None;
                } else if self.lobby_browser.create_modal_open {
                    self.lobby_browser.create_modal_open = false;
                } else if self.blocker_order.open {
                    self.blocker_order.close();
                } else if self.zone_drawer.open {
                    self.zone_drawer.close();
                } else if self.card_inspector.pinned_card.is_some() {
                    self.card_inspector.unpin();
                }
            }
            ClientUxInput::AdvanceTicks { delta } => {
                self.current_tick = self.current_tick.saturating_add(delta);
                let now = self.current_tick;
                self.toasts.retain(|t| t.expires_at_tick > now);
            }
        }
        actions
    }

    /// Synchronizes stack items, priority seat, and phase-stop indicator directly from a
    /// `GuiTableView` snapshot so `ef-arena-bevy-gui` can mount this state with minimal glue.
    pub fn sync_from_table_view(&mut self, table: &GuiTableView) {
        if self.local_seat != table.local_player.seat {
            self.zone_drawer.end_tutor_search();
        }
        self.local_seat = table.local_player.seat;
        self.stack_inspector.local_seat = table.local_player.seat;
        self.zone_drawer.local_seat = table.local_player.seat;
        self.stack_inspector
            .sync_from_gui_stack(&table.stack, table.priority_seat);
        self.phase_stops.sync_current_step(
            table.current_phase,
            table.active_seat == table.local_player.seat,
        );
    }

    /// Computes a deterministic 64-bit FNV-1a digest of the entire client UX state.
    #[must_use]
    pub fn deterministic_digest(&self) -> u64 {
        json_digest(self)
    }

    fn push_toast(
        &mut self,
        code: &str,
        message: String,
        severity: ToastSeverity,
        actions: &mut Vec<ClientUxAction>,
    ) {
        let toast = ClientUxToast {
            id: self.next_toast_id,
            code: code.to_string(),
            message,
            severity,
            expires_at_tick: self.current_tick.saturating_add(DEFAULT_UX_TOAST_TTL_TICKS),
        };
        self.next_toast_id = self.next_toast_id.saturating_add(1);
        while self.toasts.len() >= MAX_UX_TOASTS {
            self.toasts.remove(0);
        }
        self.toasts.push(toast.clone());
        actions.push(ClientUxAction::ShowToast(toast));
    }
}
