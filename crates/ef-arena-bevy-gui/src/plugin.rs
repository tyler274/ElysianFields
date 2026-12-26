//! Bevy `0.20.1` plugin, launch configuration, non-blocking network polling, and server runner.

use std::collections::{BTreeMap, VecDeque};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::app::{App, Plugin, Startup, Update};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::ResMut;
use bevy::state::app::{AppExtStates, StatesPlugin};
use bevy::state::state::{NextState, States};
use ef_arena_deckbuilder_ui::{DeckbuilderAction, DeckbuilderInput, DeckbuilderState, LobbyRole};
use ef_arena_gui_state::{
    ArenaGuiState, ArenaScreen, ArenaUiAction, ArenaUiInput, GuiActionIntent, LobbyView,
    ToastSeverity,
};
use ef_commander_live_session::{
    CommanderLiveSession, CustomDeckSubmission, DeckId, LobbyRulesetConfig, RedactedTableSnapshot,
    SeatConfig, SeatRole, SessionConfig, SessionPhase,
};
use ef_commander_tcp_net::{
    ClientNetEvent, LiveTcpClient, LiveTcpPodServer, PodCommandHandler, ServerConfig,
};
use ef_format_ruleset_engine::EffectiveRuleset;
use ef_mtg_rules::{CardKind, TargetRequirement};
use serde::{Deserialize, Serialize};

use crate::adapter::{
    DEFAULT_POD_SEED, LiveSessionPodHandler, SharedLiveSessionPodHandler, deck_id_from_str,
    deck_slug_for_gui, gui_intent_to_client_command, lobby_snapshot_to_gui_view,
    project_match_summary, project_mulligan_view, project_snapshot_to_gui_view, seat_id, seat_u8,
};
use crate::error::ArenaGuiError;
use crate::ruleset_bridge::{
    SAMPLE_MTGA_COMMANDER_IMPORT, annotations_from_effective_ruleset,
    apply_config_to_effective_ruleset, build_deckbuilder_catalog, db_format_from_engine,
    default_effective_ruleset, effective_ruleset_to_config, engine_format_from_slug,
    slugify_deck_name, validate_custom_deck_submission,
};
use crate::ui::{
    arena_handle_button_interactions, arena_handle_keyboard_shortcuts, arena_sync_ui_tree,
    arena_update_button_hover_visuals, setup_arena_ui_root,
};

/// Launch mode configuration for the Bevy 4-player MTG Arena Commander client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArenaGuiLaunchConfig {
    /// Local 1-human vs 3-bot Commander match starting from the Main Menu.
    SoloVsBots {
        /// Local player display name.
        player_name: String,
        /// Selected starter deck slug.
        deck_id: String,
        /// Deterministic shuffle seed.
        seed: u64,
    },
    /// Host a local `EFNT` TCP pod server and automatically join seat 0.
    HostPod {
        /// Bind socket address (for example, `"127.0.0.1:47700"` or `"127.0.0.1:0"`).
        bind_addr: String,
        /// Total pod seat capacity (`2..=4`).
        seats: u8,
        /// Number of AI bot seats to auto-fill when starting (`0..=3`).
        bots: u8,
        /// Host display name.
        player_name: String,
        /// Host deck slug.
        deck_id: String,
    },
    /// Connect as a remote client to an existing `EFNT` TCP pod server.
    JoinPod {
        /// Server socket address (for example, `"127.0.0.1:47700"`).
        server_addr: String,
        /// Local player display name.
        player_name: String,
        /// Selected starter deck slug.
        deck_id: String,
    },
}

impl Default for ArenaGuiLaunchConfig {
    fn default() -> Self {
        Self::SoloVsBots {
            player_name: "Trailblazer".to_owned(),
            deck_id: deck_slug_for_gui(DeckId::AstralExpress).to_owned(),
            seed: DEFAULT_POD_SEED,
        }
    }
}

/// Bevy ECS state mirroring [`ArenaScreen`].
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ArenaBevyScreenState {
    /// Main menu screen.
    #[default]
    MainMenu,
    /// Multiplayer pod lobby screen.
    MultiplayerLobby,
    /// London Mulligan modal screen.
    MulliganModal,
    /// Active 4-player Commander tabletop.
    LiveTabletop,
    /// Post-match summary and rematch screen.
    MatchSummary,
    /// Full MTG Arena-style decklist builder screen.
    Deckbuilder,
}

impl From<ArenaScreen> for ArenaBevyScreenState {
    fn from(screen: ArenaScreen) -> Self {
        match screen {
            ArenaScreen::MainMenu => Self::MainMenu,
            ArenaScreen::MultiplayerLobby => Self::MultiplayerLobby,
            ArenaScreen::MulliganModal => Self::MulliganModal,
            ArenaScreen::LiveTabletop => Self::LiveTabletop,
            ArenaScreen::MatchSummary => Self::MatchSummary,
            ArenaScreen::Deckbuilder => Self::Deckbuilder,
        }
    }
}

/// Central Bevy resource binding the ViewModel, local session, and non-blocking TCP client.
#[derive(Resource)]
pub struct ArenaGuiSessionResource {
    /// Pure-Rust Arena GUI ViewModel and reducer.
    pub gui: ArenaGuiState,
    /// Initial launch mode configuration.
    pub launch_config: ArenaGuiLaunchConfig,
    /// Local player seat index (`0..=3`).
    pub local_seat: u8,
    /// Active local solo Commander session (when playing Solo vs 3 Bots).
    pub solo_session: Option<CommanderLiveSession>,
    /// Embedded pod TCP server (when hosting a pod from the GUI).
    pub host_server: Option<LiveTcpPodServer>,
    /// Shared handle to the embedded host's live pod handler for lobby mutations.
    pub host_handler: Option<Arc<Mutex<LiveSessionPodHandler>>>,
    /// Non-blocking TCP client (when hosting or joining a pod).
    pub tcp_client: Option<Mutex<LiveTcpClient>>,
    /// Most recent redacted snapshot received from local session or server.
    pub last_snapshot: Option<RedactedTableSnapshot>,
    /// Per-card target requirements extracted from the latest snapshot.
    pub card_target_requirements: BTreeMap<u64, TargetRequirement>,
    /// Configured total pod seat capacity for hosting.
    pub configured_seats: u8,
    /// Configured AI bot count for hosting.
    pub configured_bots: u8,
    /// Reconnect token issued by the TCP pod server.
    pub reconnect_token: Option<String>,
    /// Room address displayed in the lobby header.
    pub room_address: String,
    /// Queued UI inputs drained on each Bevy `Update` tick.
    pub pending_inputs: VecDeque<ArenaUiInput>,
    /// Last displayed error/toast text for diagnostics and test inspection.
    pub last_error: Option<String>,
    /// Monotonic revision counter bumped whenever the UI tree should rebuild.
    pub ui_revision: u64,
    /// Last UI revision rendered into Bevy ECS nodes.
    pub rendered_revision: u64,
    /// Number of bot steps permitted per `Update` tick in solo mode.
    pub bot_steps_per_tick: usize,
    /// Whether solo bots advance automatically during `Update`.
    pub auto_step_bots: bool,
    /// Total network events drained from [`LiveTcpClient::poll_event`].
    pub net_events_processed: u64,
    /// Total `Update` ticks processed.
    pub ticks: u64,
    /// Deterministic seed used for local solo matches.
    pub seed: u64,
    /// Full MTG Arena-style deckbuilder ViewModel and reducer.
    pub deckbuilder: DeckbuilderState,
    /// Authoritative effective format + Rule-0 override state currently synced in the lobby.
    pub active_ruleset: EffectiveRuleset,
    /// Local host/admin draft edited in the Lobby Admin Rule-0 Editor panel before clicking Apply.
    pub rule0_draft: LobbyRulesetConfig,
    /// Whether the Lobby Admin Rule-0 Editor panel is expanded.
    pub rule0_panel_open: bool,
    /// Whether the Deckbuilder MTGA Import/Export panel is expanded.
    pub show_mtga_box: bool,
    /// Current MTGA import text buffer shown in the Deckbuilder import/export panel.
    pub mtga_import_buffer: String,
    /// Most recent exported MTGA text generated from the active deck.
    pub mtga_export_preview: String,
    /// Current 0-based page index inside the Deckbuilder collection browser.
    pub collection_page: usize,
    /// Screen to return to when closing the Deckbuilder.
    pub deckbuilder_return_screen: ArenaScreen,
}

impl ArenaGuiSessionResource {
    /// Constructs a new session resource initialized from `launch_config`.
    #[must_use]
    pub fn new(launch_config: ArenaGuiLaunchConfig) -> Self {
        let mut gui = ArenaGuiState::new();
        let (seed, room_address, configured_seats, configured_bots) = match &launch_config {
            ArenaGuiLaunchConfig::SoloVsBots {
                player_name,
                deck_id,
                seed,
            } => {
                gui.join_form.player_name = player_name.clone();
                gui.join_form.selected_deck_id =
                    deck_slug_for_gui(deck_id_from_str(deck_id)).to_owned();
                (*seed, "local-solo".to_owned(), 4, 0)
            }
            ArenaGuiLaunchConfig::HostPod {
                bind_addr,
                seats,
                bots,
                player_name,
                deck_id,
            } => {
                gui.join_form.player_name = player_name.clone();
                gui.join_form.server_address = bind_addr.clone();
                gui.join_form.selected_deck_id =
                    deck_slug_for_gui(deck_id_from_str(deck_id)).to_owned();
                (DEFAULT_POD_SEED, bind_addr.clone(), *seats, *bots)
            }
            ArenaGuiLaunchConfig::JoinPod {
                server_addr,
                player_name,
                deck_id,
            } => {
                gui.join_form.player_name = player_name.clone();
                gui.join_form.server_address = server_addr.clone();
                gui.join_form.selected_deck_id =
                    deck_slug_for_gui(deck_id_from_str(deck_id)).to_owned();
                (DEFAULT_POD_SEED, server_addr.clone(), 4, 0)
            }
        };

        let active_ruleset = default_effective_ruleset();
        let rule0_draft = effective_ruleset_to_config(&active_ruleset);
        let catalog = build_deckbuilder_catalog();
        let mut deckbuilder = DeckbuilderState::new(
            catalog,
            db_format_from_engine(active_ruleset.ruleset.format_id),
            "commander-pod-1",
            LobbyRole::Admin,
        );
        let _ = deckbuilder.apply(DeckbuilderInput::SyncFormatAnnotations {
            annotations: annotations_from_effective_ruleset(&active_ruleset),
        });
        let mtga_export_preview = deckbuilder.export_mtga_text();

        Self {
            gui,
            launch_config,
            local_seat: 0,
            solo_session: None,
            host_server: None,
            host_handler: None,
            tcp_client: None,
            last_snapshot: None,
            card_target_requirements: BTreeMap::new(),
            configured_seats,
            configured_bots,
            reconnect_token: None,
            room_address,
            pending_inputs: VecDeque::new(),
            last_error: None,
            ui_revision: 1,
            rendered_revision: 0,
            bot_steps_per_tick: 8,
            auto_step_bots: true,
            net_events_processed: 0,
            ticks: 0,
            seed,
            deckbuilder,
            active_ruleset,
            rule0_draft,
            rule0_panel_open: false,
            show_mtga_box: false,
            mtga_import_buffer: SAMPLE_MTGA_COMMANDER_IMPORT.to_owned(),
            mtga_export_preview,
            collection_page: 0,
            deckbuilder_return_screen: ArenaScreen::MainMenu,
        }
    }

    /// Enqueues a [`ArenaUiInput`] to be applied on the next `Update` tick.
    pub fn queue_input(&mut self, input: ArenaUiInput) {
        self.pending_inputs.push_back(input);
    }

    /// Applies an [`ArenaUiInput`] immediately and dispatches any emitted intents.
    pub fn process_input(&mut self, input: ArenaUiInput) {
        let actions = self.gui.apply(input);
        self.ui_revision = self.ui_revision.saturating_add(1);
        for action in actions {
            match action {
                ArenaUiAction::EmitIntent(intent) => self.dispatch_intent(intent),
                ArenaUiAction::ShowToast(toast) => {
                    if toast.severity == ToastSeverity::RulesViolation {
                        self.last_error = Some(toast.message);
                    }
                }
                ArenaUiAction::FocusScreen(_)
                | ArenaUiAction::PlaySfxCue(_)
                | ArenaUiAction::LogLocal(_) => {}
            }
        }
    }

    /// Starts a local 1-human vs 3-bot Commander session immediately.
    pub fn start_solo_match(&mut self, deck_slug: &str) -> Result<(), ArenaGuiError> {
        self.disconnect_network();
        let human_deck = deck_id_from_str(deck_slug);
        let player_name = if self.gui.join_form.player_name.trim().is_empty() {
            "Trailblazer".to_owned()
        } else {
            self.gui.join_form.player_name.clone()
        };
        let bot_decks = [
            DeckId::BelobogCitadel,
            DeckId::XianzhouLuofu,
            DeckId::PenaconyReverie,
        ];
        let seats = vec![
            SeatConfig {
                seat: seat_id(0),
                display_name: player_name,
                role: SeatRole::Human,
                deck: human_deck,
            },
            SeatConfig {
                seat: seat_id(1),
                display_name: "March Bot".to_owned(),
                role: SeatRole::Bot,
                deck: bot_decks[0],
            },
            SeatConfig {
                seat: seat_id(2),
                display_name: "Dan Heng Bot".to_owned(),
                role: SeatRole::Bot,
                deck: bot_decks[1],
            },
            SeatConfig {
                seat: seat_id(3),
                display_name: "Welt Bot".to_owned(),
                role: SeatRole::Bot,
                deck: bot_decks[2],
            },
        ];

        let ruleset_cfg = effective_ruleset_to_config(&self.active_ruleset);
        let session = CommanderLiveSession::new_with_ruleset(
            SessionConfig::new(self.seed, seats),
            ruleset_cfg,
        )?;
        self.local_seat = 0;
        self.room_address = "local-solo".to_owned();
        self.solo_session = Some(session);
        self.refresh_solo_snapshot();
        Ok(())
    }

    /// Binds an embedded [`LiveTcpPodServer`] and joins seat 0 as a non-blocking client.
    pub fn host_pod(
        &mut self,
        bind_addr: &str,
        max_seats: u8,
        bots: u8,
        player_name: &str,
        deck_id: &str,
    ) -> Result<SocketAddr, ArenaGuiError> {
        self.disconnect_network();
        self.solo_session = None;

        let addr: SocketAddr = bind_addr
            .parse()
            .map_err(|err| ArenaGuiError::InvalidConfig(format!("invalid bind address: {err}")))?;
        let handler = LiveSessionPodHandler::new("commander-pod-1", max_seats, bots, self.seed);
        let shared_handler = Arc::new(Mutex::new(handler));
        let server = LiveTcpPodServer::bind(
            addr,
            SharedLiveSessionPodHandler(Arc::clone(&shared_handler)),
        )?;
        let bound = server.local_addr();

        let mut client = LiveTcpClient::connect_with_timeout(bound, Duration::from_secs(2))?;
        client.send_join(player_name, deck_id)?;

        self.room_address = bound.to_string();
        self.host_server = Some(server);
        self.host_handler = Some(shared_handler);
        self.tcp_client = Some(Mutex::new(client));
        self.ui_revision = self.ui_revision.saturating_add(1);
        Ok(bound)
    }

    /// Connects a non-blocking [`LiveTcpClient`] to a remote pod server and sends `Join`.
    pub fn join_pod(
        &mut self,
        server_addr: &str,
        player_name: &str,
        deck_id: &str,
    ) -> Result<(), ArenaGuiError> {
        self.disconnect_network();
        self.solo_session = None;

        let addr: SocketAddr = server_addr.parse().map_err(|err| {
            ArenaGuiError::InvalidConfig(format!("invalid server address: {err}"))
        })?;
        let mut client = LiveTcpClient::connect_with_timeout(addr, Duration::from_secs(2))?;
        client.send_join(player_name, deck_id)?;

        self.room_address = server_addr.to_owned();
        self.tcp_client = Some(Mutex::new(client));
        self.ui_revision = self.ui_revision.saturating_add(1);
        Ok(())
    }

    /// Gracefully stops any active TCP client and embedded host server.
    pub fn disconnect_network(&mut self) {
        if let Some(client_mutex) = self.tcp_client.take()
            && let Ok(mut client) = client_mutex.into_inner()
        {
            client.disconnect();
        }
        if let Some(mut server) = self.host_server.take() {
            server.shutdown();
        }
        self.host_handler = None;
        self.reconnect_token = None;
    }

    /// Sends a `StartMatch` message directly over the connected TCP client, if any.
    pub fn send_start_match(&self) -> Result<(), ArenaGuiError> {
        let Some(client_mutex) = &self.tcp_client else {
            return Err(ArenaGuiError::CommandRejected(
                "not connected to a pod server".to_owned(),
            ));
        };
        let mut client = client_mutex.lock().map_err(|err| {
            ArenaGuiError::CommandRejected(format!("client lock poisoned: {err}"))
        })?;
        client.send_start_match()?;
        Ok(())
    }

    /// Dispatches an outbound [`GuiActionIntent`] to the local session or TCP client.
    pub fn dispatch_intent(&mut self, intent: GuiActionIntent) {
        match intent {
            GuiActionIntent::StartSoloMatch { deck_id } => {
                if let Err(err) = self.start_solo_match(&deck_id) {
                    self.push_rules_error("SOLO_START_FAILED", err.to_string());
                }
            }
            GuiActionIntent::HostPod {
                player_name,
                deck_id,
                address,
            } => {
                let seats = self.configured_seats;
                let bots = self.configured_bots;
                if let Err(err) = self.host_pod(&address, seats, bots, &player_name, &deck_id) {
                    self.gui.screen = ArenaScreen::MainMenu;
                    self.gui.lobby = LobbyView::default();
                    self.push_rules_error("HOST_FAILED", err.to_string());
                }
            }
            GuiActionIntent::JoinPod {
                address,
                player_name,
                deck_id,
            } => {
                if let Err(err) = self.join_pod(&address, &player_name, &deck_id) {
                    self.push_rules_error("JOIN_FAILED", err.to_string());
                }
            }
            GuiActionIntent::SetReady { ready } => {
                if let Some(handler_mutex) = self.host_handler.as_ref()
                    && let Ok(mut handler) = handler_mutex.lock()
                {
                    handler.set_seat_ready(self.local_seat, ready);
                }
                if let Some(client_mutex) = self.tcp_client.as_ref() {
                    let send_res = client_mutex
                        .lock()
                        .map_err(|err| format!("client lock poisoned: {err}"))
                        .and_then(|mut c| c.send_set_ready(ready).map_err(|err| err.to_string()));
                    if let Err(err) = send_res {
                        self.push_rules_error("NET_SEND_FAILED", err);
                    }
                }
            }
            GuiActionIntent::StartMatch => {
                if let Some(client_mutex) = self.tcp_client.as_ref() {
                    let send_res = client_mutex
                        .lock()
                        .map_err(|err| format!("client lock poisoned: {err}"))
                        .and_then(|mut c| c.send_start_match().map_err(|err| err.to_string()));
                    if let Err(err) = send_res {
                        self.push_rules_error("NET_SEND_FAILED", err);
                    }
                }
            }
            GuiActionIntent::RequestRematch => {
                let deck_slug = self.gui.join_form.selected_deck_id.clone();
                if self.solo_session.is_some() {
                    self.seed = self.seed.wrapping_add(1);
                    if let Err(err) = self.start_solo_match(&deck_slug) {
                        self.push_rules_error("REMATCH_FAILED", err.to_string());
                    }
                } else {
                    self.disconnect_network();
                    self.last_snapshot = None;
                    self.card_target_requirements.clear();
                    self.gui.screen = ArenaScreen::MainMenu;
                    self.gui.lobby = LobbyView::default();
                    let _ = self.gui.apply(ArenaUiInput::PushToast {
                        code: "REMATCH_UNSUPPORTED".to_owned(),
                        message: "Multiplayer rematch is unavailable on a finished TCP pod. Host or join a new pod from the menu.".to_owned(),
                        severity: ToastSeverity::Info,
                        ttl_ticks: None,
                    });
                    self.ui_revision = self.ui_revision.saturating_add(1);
                }
            }
            GuiActionIntent::ReturnToMenu => {
                self.solo_session = None;
                self.last_snapshot = None;
                self.card_target_requirements.clear();
                self.disconnect_network();
                self.ui_revision = self.ui_revision.saturating_add(1);
            }
            GuiActionIntent::AddBot => {
                if let Some(handler_mutex) = self.host_handler.clone() {
                    let result = handler_mutex
                        .lock()
                        .map_err(|err| format!("pod handler lock poisoned: {err}"))
                        .and_then(|mut handler| {
                            handler.add_next_bot()?;
                            Ok(handler.lobby_snapshot())
                        });
                    match result {
                        Ok(lobby) => {
                            self.gui.lobby = lobby_snapshot_to_gui_view(
                                &lobby,
                                self.local_seat,
                                &self.room_address,
                            );
                            self.ui_revision = self.ui_revision.saturating_add(1);
                        }
                        Err(err) => self.push_rules_error("ADD_BOT_FAILED", err),
                    }
                } else if self.tcp_client.is_some() {
                    self.push_toast_notice(
                        "HOST_LOCAL_ONLY",
                        "Adding bots is only supported on the embedded pod host.".to_owned(),
                        ToastSeverity::Warning,
                    );
                }
            }
            GuiActionIntent::RemoveBot { seat } => {
                if let Some(handler_mutex) = self.host_handler.clone() {
                    let result = handler_mutex
                        .lock()
                        .map_err(|err| format!("pod handler lock poisoned: {err}"))
                        .and_then(|mut handler| {
                            handler.remove_bot(seat)?;
                            Ok(handler.lobby_snapshot())
                        });
                    match result {
                        Ok(lobby) => {
                            self.gui.lobby = lobby_snapshot_to_gui_view(
                                &lobby,
                                self.local_seat,
                                &self.room_address,
                            );
                            self.ui_revision = self.ui_revision.saturating_add(1);
                        }
                        Err(err) => self.push_rules_error("REMOVE_BOT_FAILED", err),
                    }
                } else if self.tcp_client.is_some() {
                    self.push_toast_notice(
                        "HOST_LOCAL_ONLY",
                        "Removing bots is only supported on the embedded pod host.".to_owned(),
                        ToastSeverity::Warning,
                    );
                }
            }
            GuiActionIntent::SelectDeck { deck_id } => {
                if let Some(handler_mutex) = self.host_handler.clone() {
                    let result = handler_mutex
                        .lock()
                        .map_err(|err| format!("pod handler lock poisoned: {err}"))
                        .and_then(|mut handler| {
                            handler.set_seat_deck(self.local_seat, deck_id)?;
                            Ok(handler.lobby_snapshot())
                        });
                    match result {
                        Ok(lobby) => {
                            self.gui.lobby = lobby_snapshot_to_gui_view(
                                &lobby,
                                self.local_seat,
                                &self.room_address,
                            );
                            self.ui_revision = self.ui_revision.saturating_add(1);
                        }
                        Err(err) => {
                            if self.gui.screen == ArenaScreen::MultiplayerLobby {
                                self.push_toast_notice(
                                    "DECK_SYNC_FAILED",
                                    err,
                                    ToastSeverity::Warning,
                                );
                            }
                        }
                    }
                } else if self.tcp_client.is_some()
                    && self.gui.screen == ArenaScreen::MultiplayerLobby
                {
                    self.push_toast_notice(
                        "DECK_SYNC_UNAVAILABLE",
                        "Deck changes on a remote pod require rejoining the lobby.".to_owned(),
                        ToastSeverity::Warning,
                    );
                }
            }
            GuiActionIntent::ActivateAbility { .. } => {}
            GuiActionIntent::ApplyLobbyRuleset { ruleset_json } => {
                if let Some(client_mutex) = self.tcp_client.as_ref() {
                    let send_res = client_mutex
                        .lock()
                        .map_err(|err| format!("client lock poisoned: {err}"))
                        .and_then(|mut c| {
                            c.send_update_lobby_ruleset(ruleset_json)
                                .map_err(|err| err.to_string())
                        });
                    if let Err(err) = send_res {
                        self.push_rules_error("NET_SEND_FAILED", err);
                    }
                } else {
                    match serde_json::from_str::<LobbyRulesetConfig>(&ruleset_json)
                        .map_err(|err| format!("invalid ruleset JSON: {err}"))
                        .and_then(|cfg| apply_config_to_effective_ruleset(0, self.local_seat, &cfg))
                    {
                        Ok(effective) => {
                            let label = effective.ruleset.display_name.clone();
                            self.sync_ruleset_to_gui_and_deckbuilder(effective);
                            self.push_toast_notice(
                                "RULE0_APPLIED",
                                format!("Ruleset updated: {label}"),
                                ToastSeverity::Info,
                            );
                        }
                        Err(err) => self.push_rules_error("RULE0_REJECTED", err),
                    }
                }
            }
            GuiActionIntent::SubmitCustomDeck {
                deck_name,
                mtga_text,
            } => {
                let submission = CustomDeckSubmission {
                    name: deck_name,
                    commander_name: self.deckbuilder.commander.as_ref().map(|c| c.name.clone()),
                    partner_name: self
                        .deckbuilder
                        .partner_commander
                        .as_ref()
                        .map(|c| c.name.clone()),
                    main_deck: Vec::new(),
                    sideboard: Vec::new(),
                    mtga_text: Some(mtga_text),
                };
                if let Some(client_mutex) = self.tcp_client.as_ref() {
                    match serde_json::to_string(&submission) {
                        Ok(deck_json) => {
                            let send_res = client_mutex
                                .lock()
                                .map_err(|err| format!("client lock poisoned: {err}"))
                                .and_then(|mut c| {
                                    c.send_submit_custom_deck(deck_json)
                                        .map_err(|err| err.to_string())
                                });
                            if let Err(err) = send_res {
                                self.push_rules_error("NET_SEND_FAILED", err);
                            }
                        }
                        Err(err) => self.push_rules_error("SERIALIZE_FAILED", err.to_string()),
                    }
                } else {
                    match validate_custom_deck_submission(
                        &submission,
                        &self.active_ruleset,
                        &self.deckbuilder.catalog,
                    ) {
                        Ok((slug, name)) => {
                            self.gui.join_form.selected_deck_id = slug;
                            self.push_toast_notice(
                                "CUSTOM_DECK_OK",
                                format!(
                                    "Deck '{name}' is legal in {}!",
                                    self.active_ruleset.ruleset.display_name
                                ),
                                ToastSeverity::Info,
                            );
                        }
                        Err(err) => self.push_rules_error("DECK_ILLEGAL", err),
                    }
                }
            }
            gameplay => {
                if let Some(command) = gui_intent_to_client_command(gameplay) {
                    self.submit_gameplay_command(command);
                }
            }
        }
    }

    fn submit_gameplay_command(&mut self, command: ef_commander_live_session::ClientCommand) {
        if let Some(client_mutex) = self.tcp_client.as_ref() {
            match serde_json::to_string(&command) {
                Ok(payload) => {
                    let send_res = client_mutex
                        .lock()
                        .map_err(|err| format!("client lock poisoned: {err}"))
                        .and_then(|mut c| {
                            c.send_command_json(payload).map_err(|err| err.to_string())
                        });
                    if let Err(err) = send_res {
                        self.push_rules_error("NET_SEND_FAILED", err);
                    }
                }
                Err(err) => {
                    self.push_rules_error("SERIALIZE_FAILED", err.to_string());
                }
            }
            return;
        }

        if let Some(session) = self.solo_session.as_mut() {
            match session.submit_command(seat_id(self.local_seat), command) {
                Ok(_outcome) => {
                    self.last_error = None;
                    self.refresh_solo_snapshot();
                }
                Err(reason) => {
                    self.push_rules_error("RULES_VIOLATION", reason.message());
                }
            }
        }
    }

    /// Refreshes the GUI ViewModel from the local solo session's redacted snapshot.
    pub fn refresh_solo_snapshot(&mut self) {
        let Some(session) = &self.solo_session else {
            return;
        };
        if let Ok(snapshot) = session.snapshot_for(seat_id(self.local_seat)) {
            self.apply_redacted_snapshot(snapshot);
        }
    }

    /// Advances deterministic bot actions inside a solo session (bounded by `bot_steps_per_tick`).
    pub fn step_solo_bots(&mut self) -> usize {
        if !self.auto_step_bots {
            return 0;
        }
        let Some(session) = self.solo_session.as_mut() else {
            return 0;
        };
        let steps = session
            .run_bots_until_human_or_end(self.bot_steps_per_tick)
            .unwrap_or(0);
        if steps > 0 {
            self.refresh_solo_snapshot();
        }
        steps
    }

    /// Drains all currently queued [`ClientNetEvent`]s without blocking the UI thread.
    pub fn poll_network_events(&mut self) -> usize {
        let mut drained = Vec::new();
        if let Some(client_mutex) = self.tcp_client.as_ref()
            && let Ok(mut client) = client_mutex.lock()
        {
            while let Some(ev) = client.poll_event() {
                drained.push(ev);
            }
        }

        let count = drained.len();
        for ev in drained {
            self.net_events_processed = self.net_events_processed.saturating_add(1);
            match ev {
                ClientNetEvent::Connected {
                    seat,
                    reconnect_token,
                    lobby,
                } => {
                    self.local_seat = seat;
                    self.reconnect_token = Some(reconnect_token);
                    let view = lobby_snapshot_to_gui_view(&lobby, seat, &self.room_address);
                    self.sync_deckbuilder_role(view.local_is_host());
                    let _ = self.gui.apply(ArenaUiInput::SyncLobby(view));
                    self.apply_active_ruleset_bracket();
                    self.ui_revision = self.ui_revision.saturating_add(1);
                }
                ClientNetEvent::Reconnected {
                    seat,
                    reconnect_token,
                    lobby,
                    match_started,
                    snapshot_json,
                } => {
                    self.local_seat = seat;
                    self.reconnect_token = Some(reconnect_token);
                    let view = lobby_snapshot_to_gui_view(&lobby, seat, &self.room_address);
                    self.sync_deckbuilder_role(view.local_is_host());
                    let _ = self.gui.apply(ArenaUiInput::SyncLobby(view));
                    self.apply_active_ruleset_bracket();
                    if match_started && let Some(json) = snapshot_json {
                        self.apply_snapshot_json(&json);
                    }
                    self.ui_revision = self.ui_revision.saturating_add(1);
                }
                ClientNetEvent::LobbyUpdated(lobby) => {
                    let view =
                        lobby_snapshot_to_gui_view(&lobby, self.local_seat, &self.room_address);
                    self.sync_deckbuilder_role(view.local_is_host());
                    let _ = self.gui.apply(ArenaUiInput::SyncLobby(view));
                    self.apply_active_ruleset_bracket();
                    self.ui_revision = self.ui_revision.saturating_add(1);
                }
                ClientNetEvent::RulesetUpdated { ruleset_json } => {
                    match serde_json::from_str::<LobbyRulesetConfig>(&ruleset_json) {
                        Ok(cfg) => {
                            let admin_seat = self.gui.lobby.host_seat;
                            match apply_config_to_effective_ruleset(admin_seat, admin_seat, &cfg) {
                                Ok(effective) => {
                                    let badge =
                                        effective_ruleset_to_config(&effective).display_badge();
                                    self.sync_ruleset_to_gui_and_deckbuilder(effective);
                                    self.push_toast_notice(
                                        "RULE0_SYNC",
                                        format!("Lobby ruleset: {badge}"),
                                        ToastSeverity::Info,
                                    );
                                }
                                Err(err) => {
                                    self.push_rules_error("RULE0_SYNC_ERROR", err);
                                }
                            }
                        }
                        Err(err) => {
                            self.push_rules_error("RULE0_PARSE_ERROR", err.to_string());
                        }
                    }
                }
                ClientNetEvent::CustomDeckAccepted {
                    seat,
                    deck_id,
                    deck_name,
                } => {
                    if seat == self.local_seat {
                        self.gui.join_form.selected_deck_id = deck_id;
                    }
                    self.push_toast_notice(
                        "CUSTOM_DECK_OK",
                        format!("Seat {seat} locked in custom deck '{deck_name}'."),
                        ToastSeverity::Info,
                    );
                }
                ClientNetEvent::MatchStarted { snapshot_json }
                | ClientNetEvent::Snapshot { snapshot_json, .. } => {
                    self.apply_snapshot_json(&snapshot_json);
                }
                ClientNetEvent::CommandRejected { reason } => {
                    self.push_rules_error("RULES_VIOLATION", reason);
                }
                ClientNetEvent::Error { message } => {
                    self.push_rules_error("SERVER_ERROR", message);
                }
                ClientNetEvent::Disconnected { reason } => {
                    self.push_rules_error("DISCONNECTED", reason);
                }
                ClientNetEvent::PeerDisconnected { seat } => {
                    let _ = self.gui.apply(ArenaUiInput::AppendActionLog(format!(
                        "Seat {} disconnected.",
                        seat + 1
                    )));
                    self.ui_revision = self.ui_revision.saturating_add(1);
                }
                ClientNetEvent::PeerReconnected { seat } => {
                    let _ = self.gui.apply(ArenaUiInput::AppendActionLog(format!(
                        "Seat {} reconnected.",
                        seat + 1
                    )));
                    self.ui_revision = self.ui_revision.saturating_add(1);
                }
                ClientNetEvent::Pong { .. } => {}
            }
        }
        count
    }

    /// Parses a strictly redacted snapshot JSON payload and projects it into the GUI ViewModel.
    pub fn apply_snapshot_json(&mut self, json: &str) {
        match serde_json::from_str::<RedactedTableSnapshot>(json) {
            Ok(snapshot) => self.apply_redacted_snapshot(snapshot),
            Err(err) => {
                self.push_rules_error("SNAPSHOT_PARSE_ERROR", err.to_string());
            }
        }
    }

    /// Projects a [`RedactedTableSnapshot`] directly into [`ArenaGuiState`] and advances screens.
    pub fn apply_redacted_snapshot(&mut self, snapshot: RedactedTableSnapshot) {
        let phase = snapshot.session_phase;
        let table_view = project_snapshot_to_gui_view(&snapshot, self.local_seat);

        self.card_target_requirements.clear();
        for card in &snapshot.viewer_hand {
            if !matches!(card.target_requirement, TargetRequirement::None) {
                self.card_target_requirements
                    .insert(card.object_id.0, card.target_requirement);
            }
        }
        if let Some(local_seat_view) = snapshot
            .seats
            .iter()
            .find(|s| seat_u8(s.player) == self.local_seat)
        {
            for card in &local_seat_view.command_zone {
                if !matches!(card.target_requirement, TargetRequirement::None) {
                    self.card_target_requirements
                        .insert(card.object_id.0, card.target_requirement);
                }
            }
        }

        match phase {
            SessionPhase::Mulligan => {
                let mut mulligan_view = project_mulligan_view(&snapshot, self.local_seat);
                if self.gui.screen == ArenaScreen::MulliganModal
                    && self.gui.mulligan.mulligan_count == mulligan_view.mulligan_count
                    && !self.gui.mulligan.selected_bottom_ids.is_empty()
                {
                    let preserved: Vec<u64> = self
                        .gui
                        .mulligan
                        .selected_bottom_ids
                        .iter()
                        .copied()
                        .filter(|id| mulligan_view.hand.iter().any(|c| c.object_id == *id))
                        .take(mulligan_view.bottom_required as usize)
                        .collect();
                    mulligan_view.selected_bottom_ids = preserved;
                }
                let _ = self.gui.apply(ArenaUiInput::SyncMulligan(mulligan_view));
                self.gui.table = Some(table_view);
            }
            SessionPhase::ActiveGame => {
                let local_eliminated = snapshot
                    .seats
                    .iter()
                    .find(|s| seat_u8(s.player) == self.local_seat)
                    .is_some_and(|s| s.status != ef_mtg_rules::PlayerStatus::Active);
                let _ = self
                    .gui
                    .apply(ArenaUiInput::ApplyTableSnapshot(Box::new(table_view)));
                if local_eliminated && let Some(summary) = project_match_summary(&snapshot) {
                    let _ = self.gui.apply(ArenaUiInput::ShowMatchSummary(summary));
                }
            }
            SessionPhase::GameOver { .. } => {
                let _ = self
                    .gui
                    .apply(ArenaUiInput::ApplyTableSnapshot(Box::new(table_view)));
                if let Some(summary) = project_match_summary(&snapshot) {
                    let _ = self.gui.apply(ArenaUiInput::ShowMatchSummary(summary));
                }
            }
        }
        self.last_snapshot = Some(snapshot);
        self.ui_revision = self.ui_revision.saturating_add(1);
    }

    /// Computes `(required_targets, valid_target_ids)` for a hand spell or commander card.
    #[must_use]
    pub fn target_prompt_for(&self, card_id: u64) -> Option<(u8, Vec<u64>)> {
        let req = *self.card_target_requirements.get(&card_id)?;
        if matches!(req, TargetRequirement::None) {
            return None;
        }
        let valid_ids: Vec<u64> = match (&self.last_snapshot, req) {
            (Some(snap), TargetRequirement::Creature) => snap
                .seats
                .iter()
                .flat_map(|s| s.battlefield.iter())
                .filter(|c| c.kind == CardKind::Creature)
                .map(|c| c.object_id.0)
                .collect(),
            (Some(snap), TargetRequirement::AnyPermanent) => snap
                .seats
                .iter()
                .flat_map(|s| s.battlefield.iter())
                .map(|c| c.object_id.0)
                .collect(),
            (Some(snap), TargetRequirement::StackItem) => snap
                .stack_top_to_bottom
                .iter()
                .map(|item| item.stack_item_id.0)
                .collect(),
            (Some(snap), TargetRequirement::Opponent) => snap
                .seats
                .iter()
                .filter(|s| {
                    seat_u8(s.player) != self.local_seat
                        && s.status == ef_mtg_rules::PlayerStatus::Active
                })
                .map(|s| u64::from(s.player.0))
                .collect(),
            (Some(snap), TargetRequirement::AnyPlayer) => snap
                .seats
                .iter()
                .filter(|s| s.status == ef_mtg_rules::PlayerStatus::Active)
                .map(|s| u64::from(s.player.0))
                .collect(),
            (None, _) => Vec::new(),
            (_, TargetRequirement::None) => return None,
        };
        Some((1, valid_ids))
    }

    /// Pushes a non-fatal toast notification into [`ArenaGuiState`] and bumps `ui_revision`.
    pub fn push_toast_notice(&mut self, code: &str, message: String, severity: ToastSeverity) {
        let _ = self.gui.apply(ArenaUiInput::PushToast {
            code: code.to_owned(),
            message,
            severity,
            ttl_ticks: None,
        });
        self.ui_revision = self.ui_revision.saturating_add(1);
    }

    /// Pushes a rules-violation error toast into [`ArenaGuiState`] and records `last_error`.
    pub fn push_rules_error(&mut self, code: &str, message: String) {
        self.last_error = Some(message.clone());
        let _ = self.gui.apply(ArenaUiInput::PushToast {
            code: code.to_owned(),
            message,
            severity: ToastSeverity::RulesViolation,
            ttl_ticks: None,
        });
        self.ui_revision = self.ui_revision.saturating_add(1);
    }

    /// Dispatches an input into the embedded MTG Arena [`DeckbuilderState`] and updates previews.
    pub fn apply_deckbuilder_input(&mut self, input: DeckbuilderInput) {
        let actions = self.deckbuilder.apply(input);
        self.mtga_export_preview = self.deckbuilder.export_mtga_text();
        for action in actions {
            match action {
                DeckbuilderAction::DeckExported { text } => {
                    self.mtga_export_preview = text.clone();
                    self.mtga_import_buffer = text;
                    self.show_mtga_box = true;
                    self.push_toast_notice(
                        "MTGA_EXPORTED",
                        "Exported active decklist to MTGA text panel.".to_owned(),
                        ToastSeverity::Info,
                    );
                }
                DeckbuilderAction::ImportFailed { message, .. } => {
                    self.push_rules_error("MTGA_IMPORT_FAILED", message);
                }
                DeckbuilderAction::OperationFailed { message } => {
                    self.push_rules_error("DECKBUILDER_ERROR", message);
                }
                DeckbuilderAction::RejectedNonAdmin { message, .. } => {
                    self.push_rules_error("RULE0_NOT_ADMIN", message);
                }
                DeckbuilderAction::DeckImported { name, .. } => {
                    self.push_toast_notice(
                        "DECK_IMPORTED",
                        format!("Imported deck '{name}'."),
                        ToastSeverity::Info,
                    );
                }
                DeckbuilderAction::SavedDeckUpdated { name, .. } => {
                    self.push_toast_notice(
                        "DECK_SAVED",
                        format!("Saved deck '{name}'."),
                        ToastSeverity::Info,
                    );
                }
                DeckbuilderAction::JumpedToDiagnostic { card_name, .. } => {
                    self.collection_page = 0;
                    let label = card_name.unwrap_or_else(|| "deck diagnostics".to_owned());
                    self.push_toast_notice(
                        "DIAGNOSTIC_JUMP",
                        format!("Jumped to '{label}'."),
                        ToastSeverity::Info,
                    );
                }
                DeckbuilderAction::FormatChanged { format } => {
                    let engine_fmt = crate::ruleset_bridge::engine_format_from_db(format);
                    let effective = EffectiveRuleset::from_base(
                        ef_format_ruleset_engine::builtin_ruleset(engine_fmt),
                    );
                    let _ = self
                        .deckbuilder
                        .apply(DeckbuilderInput::SyncFormatAnnotations {
                            annotations: annotations_from_effective_ruleset(&effective),
                        });
                }
                _ => {}
            }
        }
        self.ui_revision = self.ui_revision.saturating_add(1);
    }

    /// Synchronizes an authoritative [`EffectiveRuleset`] into the Lobby View, Rule-0 draft,
    /// and Deckbuilder legality engine so badges update immediately.
    pub fn sync_ruleset_to_gui_and_deckbuilder(&mut self, effective: EffectiveRuleset) {
        let cfg = effective_ruleset_to_config(&effective);
        let label = effective.ruleset.display_name.clone();
        let _ = self.gui.apply(ArenaUiInput::SyncLobbyRuleset {
            format_id: cfg.format_id.clone(),
            label,
            diff_badges: cfg.diff_badges.clone(),
            ruleset_hash: cfg.effective_ruleset_hash,
        });
        let db_fmt = db_format_from_engine(effective.ruleset.format_id);
        self.deckbuilder.format = db_fmt;
        self.deckbuilder.annotations = annotations_from_effective_ruleset(&effective);
        self.deckbuilder.rule0_editor.overrides.banlist_policy = if effective.banlist_disabled {
            ef_arena_deckbuilder_ui::BanlistPolicy::Disabled
        } else {
            ef_arena_deckbuilder_ui::BanlistPolicy::Enforced
        };
        self.deckbuilder
            .rule0_editor
            .overrides
            .color_identity_policy = if effective
            .ruleset
            .commander
            .color_identity
            .enforce_color_identity
        {
            ef_arena_deckbuilder_ui::ColorIdentityPolicy::Enforced
        } else {
            ef_arena_deckbuilder_ui::ColorIdentityPolicy::Ignored
        };
        self.deckbuilder.rule0_editor.overrides.unbanned_cards = effective
            .unbanned_cards
            .iter()
            .map(|c| c.to_ascii_lowercase())
            .collect();
        self.deckbuilder.rule0_editor.overrides.house_banned_cards = effective
            .house_banned_cards
            .iter()
            .map(|c| c.to_ascii_lowercase())
            .collect();
        self.deckbuilder
            .rule0_editor
            .overrides
            .house_restricted_cards = effective
            .house_restricted_cards
            .iter()
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let annotations = annotations_from_effective_ruleset(&effective);
        self.deckbuilder.rule0_editor.overrides.hybrid_mana_policy = if effective
            .ruleset
            .commander
            .color_identity
            .hybrid_counts_as_either_color
        {
            ef_arena_deckbuilder_ui::HybridManaPolicy::EitherColor
        } else {
            ef_arena_deckbuilder_ui::HybridManaPolicy::BothColors
        };
        self.deckbuilder
            .rule0_editor
            .overrides
            .planeswalker_commander_policy =
            if effective.ruleset.commander.allow_planeswalker_commander {
                ef_arena_deckbuilder_ui::PlaneswalkerCommanderPolicy::Allowed
            } else {
                ef_arena_deckbuilder_ui::PlaneswalkerCommanderPolicy::Restricted
            };
        self.deckbuilder
            .rule0_editor
            .overrides
            .creature_commander_policy = if effective.ruleset.commander.allow_any_creature_commander
        {
            ef_arena_deckbuilder_ui::CreatureCommanderPolicy::AnyCreature
        } else {
            ef_arena_deckbuilder_ui::CreatureCommanderPolicy::LegendaryOnly
        };
        self.deckbuilder.rule0_editor.overrides.commander_tax_policy =
            if effective.ruleset.commander.free_commander_tax {
                ef_arena_deckbuilder_ui::CommanderTaxPolicy::Free
            } else {
                ef_arena_deckbuilder_ui::CommanderTaxPolicy::StandardPlusTwo
            };
        self.deckbuilder.rule0_editor.overrides.copy_limit = effective.ruleset.deck_size.copy_limit;
        self.deckbuilder.rule0_editor.overrides.min_deck_size =
            effective.ruleset.deck_size.min_deck_size;
        self.deckbuilder.rule0_editor.overrides.max_deck_size =
            effective.ruleset.deck_size.max_deck_size;
        self.deckbuilder.rule0_editor.overrides.starting_life =
            effective.ruleset.starting_life.max(1) as u32;
        self.deckbuilder.rule0_editor.overrides.max_mana_value =
            effective.ruleset.deck_size.max_mana_value;
        let _ = self
            .deckbuilder
            .apply(DeckbuilderInput::SyncFormatAnnotations { annotations });
        self.rule0_draft = cfg;
        self.active_ruleset = effective;
        self.ui_revision = self.ui_revision.saturating_add(1);
    }

    fn apply_active_ruleset_bracket(&mut self) {
        let cfg = effective_ruleset_to_config(&self.active_ruleset);
        let label = self.active_ruleset.ruleset.display_name.clone();
        let _ = self.gui.apply(ArenaUiInput::SyncLobbyRuleset {
            format_id: cfg.format_id,
            label,
            diff_badges: cfg.diff_badges,
            ruleset_hash: cfg.effective_ruleset_hash,
        });
    }

    fn sync_deckbuilder_role(&mut self, is_admin: bool) {
        self.deckbuilder.rule0_editor.role = if is_admin {
            LobbyRole::Admin
        } else {
            LobbyRole::Player
        };
    }

    /// Returns a human-readable deck slug derived from the active Deckbuilder deck title.
    #[must_use]
    pub fn active_custom_deck_slug(&self) -> String {
        format!("custom:{}", slugify_deck_name(&self.deckbuilder.deck_name))
    }

    /// Serializes and dispatches `rule0_draft` through the Lobby Admin ruleset pipeline.
    pub fn apply_rule0_draft(&mut self) {
        let draft = self.rule0_draft.clone();
        match serde_json::to_string(&draft) {
            Ok(ruleset_json) => {
                self.process_input(ArenaUiInput::ApplyLobbyRulesetRequested { ruleset_json });
            }
            Err(err) => self.push_rules_error("SERIALIZE_FAILED", err.to_string()),
        }
    }

    /// Ensures the active draft format matches the baseline rules of `format_slug`.
    pub fn set_rule0_draft_format(&mut self, format_slug: &str) {
        let fmt = engine_format_from_slug(format_slug);
        self.rule0_draft = crate::ruleset_bridge::baseline_config_for_format(fmt);
        self.ui_revision = self.ui_revision.saturating_add(1);
    }
}

/// Bevy `0.20.1` plugin mounting the 4-player MTG Arena Commander GUI.
///
/// Works cleanly in both headless (`MinimalPlugins` + `StatesPlugin`) and native window
/// (`DefaultPlugins` + `Camera2d`) builds.
pub struct ArenaBevyGuiPlugin {
    /// Launch configuration controlling Solo, Host, or Join startup defaults.
    pub config: ArenaGuiLaunchConfig,
}

impl ArenaBevyGuiPlugin {
    /// Creates a plugin instance configured with `config`.
    #[must_use]
    pub const fn new(config: ArenaGuiLaunchConfig) -> Self {
        Self { config }
    }
}

impl Default for ArenaBevyGuiPlugin {
    fn default() -> Self {
        Self::new(ArenaGuiLaunchConfig::default())
    }
}

impl Plugin for ArenaBevyGuiPlugin {
    fn build(&self, app: &mut App) {
        let resource = ArenaGuiSessionResource::new(self.config.clone());
        app.insert_resource(resource)
            .init_state::<ArenaBevyScreenState>()
            .add_systems(
                Startup,
                (setup_arena_ui_root, setup_native_camera_if_enabled),
            )
            .add_systems(
                Update,
                (
                    arena_handle_keyboard_shortcuts,
                    arena_handle_button_interactions,
                    arena_update_button_hover_visuals,
                    arena_tick_session_and_network,
                    arena_sync_screen_state,
                    arena_sync_ui_tree,
                )
                    .chain(),
            );
    }
}

#[cfg(feature = "native-window")]
fn setup_native_camera_if_enabled(mut commands: bevy::ecs::system::Commands) {
    commands.spawn(bevy::prelude::Camera2d);
}

#[cfg(not(feature = "native-window"))]
fn setup_native_camera_if_enabled() {}

fn arena_tick_session_and_network(mut session: ResMut<ArenaGuiSessionResource>) {
    session.ticks = session.ticks.saturating_add(1);
    let toasts_before = session.gui.toasts.len();
    let _ = session.gui.apply(ArenaUiInput::AdvanceTicks { delta: 1 });
    if session.gui.toasts.len() != toasts_before {
        session.ui_revision = session.ui_revision.saturating_add(1);
    }

    while let Some(input) = session.pending_inputs.pop_front() {
        session.process_input(input);
    }

    let _ = session.poll_network_events();
    let _ = session.step_solo_bots();
}

fn arena_sync_screen_state(
    session: ResMut<ArenaGuiSessionResource>,
    mut next_state: ResMut<NextState<ArenaBevyScreenState>>,
) {
    next_state.set(ArenaBevyScreenState::from(session.gui.screen));
}

/// Builds a headless Bevy `0.20.1` `App` with `MinimalPlugins`, `StatesPlugin`, and [`ArenaBevyGuiPlugin`].
pub fn build_headless_arena_app(config: ArenaGuiLaunchConfig) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        ArenaBevyGuiPlugin::new(config),
    ));
    app
}

/// Launches the native 1280×720+ windowed Bevy `0.20.1` MTG Arena Commander GUI.
#[cfg(feature = "native-window")]
pub fn run_native_arena_gui(config: ArenaGuiLaunchConfig) -> Result<(), ArenaGuiError> {
    use bevy::prelude::{DefaultPlugins, PluginGroup};
    use bevy::window::{Window, WindowPlugin};

    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "Elysian Fields — MTG Arena Commander".to_owned(),
            resolution: (1280, 720).into(),
            ..Default::default()
        }),
        ..Default::default()
    }))
    .add_plugins(ArenaBevyGuiPlugin::new(config));

    let _ = app.run();
    Ok(())
}

/// Runs a headless `EFNT` TCP pod server backed by [`LiveSessionPodHandler`] until interrupted.
pub fn run_headless_pod_server(bind_addr: &str, seats: u8, bots: u8) -> Result<(), ArenaGuiError> {
    let addr: SocketAddr = bind_addr
        .parse()
        .map_err(|err| ArenaGuiError::InvalidConfig(format!("invalid bind address: {err}")))?;
    let handler = LiveSessionPodHandler::new("commander-pod-1", seats, bots, DEFAULT_POD_SEED);
    let server_cfg = ServerConfig {
        max_seats: seats.clamp(2, 4),
        ..ServerConfig::default()
    };
    let mut server = LiveTcpPodServer::bind_with_config(addr, server_cfg, handler)?;
    let stop_flag = Arc::new(AtomicBool::new(false));

    while server.is_running() && !stop_flag.load(Ordering::Acquire) {
        std::thread::sleep(Duration::from_millis(50));
    }

    server.shutdown();
    Ok(())
}
