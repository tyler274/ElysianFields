//! Bevy `0.20.1` plugin, launch configuration, non-blocking network polling, and server runner.

use std::collections::{BTreeMap, VecDeque};
use std::net::SocketAddr;
use std::ops::{Deref, DerefMut};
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
use ef_arena_client_ux::{
    ArenaClientUxState, ClientUxInput, DrawerZoneKind, InspectableCardView, PriorityYieldMode,
    ZoneCardEntry,
};
use ef_arena_deckbuilder_ui::{
    DeckbuilderAction, DeckbuilderInput, DeckbuilderState, DecklistFormat, LobbyRole,
};
use ef_arena_gui_state::{
    ArenaGuiState, ArenaScreen, ArenaUiAction, ArenaUiInput, GuiActionIntent, LobbyView,
    ToastSeverity,
};
use ef_commander_dedicated_server::{
    AutoYieldMode, CreateRoomRequest as DedicatedCreateRoomRequest, DedicatedServerClient,
    DedicatedServerMsg, RoomId, RoomLobbySnapshot, SeatDecklistView, SpectatorTableSnapshot,
};
use ef_commander_live_session::{
    CommanderLiveSession, CustomDeckSubmission, DeckId, LobbyRulesetConfig, RedactedTableSnapshot,
    SeatConfig, SeatRole, SessionConfig, SessionPhase, deck_by_id,
};
use ef_commander_tcp_net::{
    ClientNetEvent, LiveTcpClient, LiveTcpPodServer, PodCommandHandler, ServerConfig,
};
use ef_format_ruleset_engine::{DecklistVisibility, EffectiveRuleset};
use ef_mtg_bot_ai::probability::OpenDecklistCard;
use ef_mtg_deckbuilder::DeckList;
use ef_mtg_rules::{CardKind, TargetRequirement};
use serde::{Deserialize, Serialize};

use crate::adapter::{
    DEFAULT_POD_SEED, LiveSessionPodHandler, SharedLiveSessionPodHandler, deck_id_from_str,
    deck_slug_for_gui, dedicated_room_summary_to_ux, engine_format_from_lobby_ux,
    gui_intent_to_client_command, lobby_snapshot_to_gui_view, normalize_dedicated_snapshot,
    project_match_summary_for_seat, project_mulligan_view, project_snapshot_to_gui_view, seat_id,
    seat_u8, spectator_snapshot_to_redacted,
};
use crate::arena_polish::ArenaPolishResource;
use crate::desktop_hub::DesktopModeHubResource;
use crate::error::ArenaGuiError;
use crate::g73_suite::ArenaFullSuiteResource;
use crate::g76_ux::G76UxResource;
use crate::g77_g78_ux::G77G78UxPlugin;
use crate::kinetic_stage::KineticMenuStagePlugin;
use crate::odds_persona_hud::{OddsPersonaHudResource, open_decklist_cards_from_blueprint};
use crate::replicon_ecs_bridge::{RepliconEcsBridgePlugin, sync_arena_snapshot_to_ecs_tabletop};
use crate::ruleset_bridge::{
    SAMPLE_MTGA_COMMANDER_IMPORT, annotations_from_effective_ruleset,
    apply_config_to_effective_ruleset, apply_config_to_effective_ruleset_with_visibility,
    build_deckbuilder_catalog, db_format_from_engine, default_effective_ruleset,
    effective_ruleset_to_config, engine_format_from_slug, lobby_ruleset_override_from_config,
    raw_decklist_to_deck_list, slugify_deck_name, validate_custom_deck_submission,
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
    /// Open the Dedicated Server Lobby Browser and connect to a multi-room server.
    ConnectDedicatedServer {
        /// Dedicated server socket address (for example, `"127.0.0.1:7799"`).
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

/// Bevy `Resource` wrapping [`ArenaClientUxState`] alongside [`ArenaGuiSessionResource`].
#[derive(Resource, Debug, Clone)]
pub struct ArenaClientUxResource(pub ArenaClientUxState);

impl ArenaClientUxResource {
    /// Creates a new UX state resource bound to `local_seat`.
    #[must_use]
    pub fn new(local_seat: u8) -> Self {
        Self(ArenaClientUxState::new(local_seat))
    }
}

impl Default for ArenaClientUxResource {
    fn default() -> Self {
        Self::new(0)
    }
}

impl Deref for ArenaClientUxResource {
    type Target = ArenaClientUxState;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for ArenaClientUxResource {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Central Bevy resource binding the ViewModel, local session, and non-blocking TCP client.
#[allow(clippy::struct_excessive_bools)]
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
    /// Inbound seat-authenticated Politics actions received from the TCP server.
    pub pending_politics_inbound: VecDeque<(u8, String)>,
    /// Deferred flag instructing `sync_tcp_politics_system` to clear per-match Politics state.
    pub pending_politics_reset: bool,
    /// Deferred flag instructing `sync_tcp_politics_system` to re-broadcast seat-owned Politics
    /// deals so a freshly reconnected peer catches up on deals and `next_deal_id`.
    pub pending_politics_resync: bool,
    /// Last displayed error/toast text for diagnostics and test inspection.
    pub last_error: Option<String>,
    /// Monotonic revision counter bumped whenever the UI tree should rebuild.
    pub ui_revision: u64,
    /// Last UI revision rendered into Bevy ECS nodes.
    pub rendered_revision: u64,
    /// Monotonic counter incremented each time an authoritative table snapshot is applied.
    pub snapshot_revision: u64,
    /// Snapshot revision awaiting server ack after a networked `PrimaryAction` (`PassPriority`).
    pub pending_primary_ack_rev: Option<u64>,
    /// Number of duplicate networked `PrimaryAction` dispatches suppressed while awaiting ack.
    pub primary_ack_suppressed_count: u64,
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
    /// Active Desktop Deckbuilder 3-archetype quick-load preset slug, if selected.
    pub active_deck_archetype: Option<&'static str>,
    /// Active Desktop Deckbuilder quick-toggle card kind filter (`All`, `Lands`, `Nonlands`).
    pub deckbuilder_kind_filter: crate::ui::DeckbuilderQuickKindFilter,
    /// Most recent exported MTGA text generated from the active deck.
    pub mtga_export_preview: String,
    /// Current 0-based page index inside the Deckbuilder collection browser.
    pub collection_page: usize,
    /// Screen to return to when closing the Deckbuilder.
    pub deckbuilder_return_screen: ArenaScreen,
    /// Non-blocking client connected to a multi-room [`ef_commander_dedicated_server::DedicatedCommanderServer`].
    pub dedicated_client: Option<Mutex<DedicatedServerClient>>,
    /// Dedicated server address shown in the Lobby Browser address bar.
    pub dedicated_server_addr: String,
    /// Whether the Dedicated Server Lobby Browser overlay is currently open.
    pub lobby_browser_open: bool,
    /// Whether the dedicated server TCP connection is active.
    pub dedicated_connected: bool,
    /// Currently joined/spectated room ID on the dedicated server.
    pub dedicated_room_id: Option<RoomId>,
    /// True when watching the active dedicated room as a redacted spectator.
    pub dedicated_spectating: bool,
    /// Reconnect token issued by the dedicated server for mid-game recovery.
    pub dedicated_reconnect_token: Option<String>,
    /// Latest lobby snapshot received from the dedicated server.
    pub dedicated_lobby: Option<RoomLobbySnapshot>,
    /// Latest strictly redacted spectator snapshot received from the dedicated server.
    pub last_spectator_snapshot: Option<SpectatorTableSnapshot>,
    /// Optional custom imported 100-card [`DeckList`] sent when creating/joining dedicated rooms.
    pub last_custom_deck_submitted: Option<DeckList>,
    /// Whether the most recent `last_snapshot` came from a 0-based `DedicatedCommanderServer`.
    pub dedicated_active_match: bool,
    /// Active peer/bot decklist visibility policy (`Closed` default).
    pub decklist_visibility: DecklistVisibility,
    /// Staged decklist visibility policy inside the Lobby Admin Rule-0 draft before Apply.
    pub rule0_draft_decklist_visibility: DecklistVisibility,
    /// Latest per-viewer projected seat decklists from the dedicated server.
    pub seat_decklists: Vec<SeatDecklistView>,
    /// Bot decklists exposed only during Singleplayer matches when `decklist_visibility == Open`.
    pub solo_bot_decklists: BTreeMap<u8, Vec<OpenDecklistCard>>,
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
            ArenaGuiLaunchConfig::ConnectDedicatedServer {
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
        let (dedicated_server_addr, lobby_browser_open) = match &launch_config {
            ArenaGuiLaunchConfig::ConnectDedicatedServer { server_addr, .. } => {
                (server_addr.clone(), true)
            }
            _ => ("127.0.0.1:7799".to_owned(), false),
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
            pending_politics_inbound: VecDeque::new(),
            pending_politics_reset: false,
            pending_politics_resync: false,
            last_error: None,
            ui_revision: 1,
            rendered_revision: 0,
            snapshot_revision: 0,
            pending_primary_ack_rev: None,
            primary_ack_suppressed_count: 0,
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
            active_deck_archetype: None,
            deckbuilder_kind_filter: crate::ui::DeckbuilderQuickKindFilter::All,
            mtga_export_preview,
            collection_page: 0,
            deckbuilder_return_screen: ArenaScreen::MainMenu,
            dedicated_client: None,
            dedicated_server_addr,
            lobby_browser_open,
            dedicated_connected: false,
            dedicated_room_id: None,
            dedicated_spectating: false,
            dedicated_reconnect_token: None,
            dedicated_lobby: None,
            last_spectator_snapshot: None,
            last_custom_deck_submitted: None,
            dedicated_active_match: false,
            decklist_visibility: DecklistVisibility::Closed,
            rule0_draft_decklist_visibility: DecklistVisibility::Closed,
            seat_decklists: Vec::new(),
            solo_bot_decklists: BTreeMap::new(),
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
        self.refresh_solo_bot_decklists(&bot_decks);
        self.refresh_solo_snapshot();
        Ok(())
    }

    /// Loads the deterministic mid-combat + 4-spell-stack showcase match (`G147.2`)
    /// onto `LiveTabletop` with automatic bot stepping paused so combat and stack
    /// targeting arrows stay live for inspection and Vulkan visual QA.
    pub fn start_combat_stack_showcase(&mut self, seed: u64) -> Result<(), ArenaGuiError> {
        self.disconnect_network();
        let session = CommanderLiveSession::new_mid_combat_stack_showcase(seed)?;
        self.seed = seed;
        self.local_seat = 0;
        self.room_address = "combat-stack-showcase".to_owned();
        self.auto_step_bots = false;
        self.solo_session = Some(session);
        self.refresh_solo_snapshot();
        self.gui.screen = ArenaScreen::LiveTabletop;
        self.gui.toasts.clear();
        self.ui_revision = self.ui_revision.saturating_add(1);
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

    /// Returns `true` when a networked `PrimaryAction` (`PassPriority`) is awaiting server ack.
    #[must_use]
    pub const fn is_awaiting_primary_ack(&self) -> bool {
        self.pending_primary_ack_rev.is_some()
    }

    /// Clears any pending networked `PrimaryAction` ack guard.
    pub fn clear_pending_primary_ack(&mut self) {
        self.pending_primary_ack_rev = None;
    }

    /// Gracefully stops any active TCP client and embedded host server.
    pub fn disconnect_network(&mut self) {
        self.pending_primary_ack_rev = None;
        self.pending_politics_inbound.clear();
        self.pending_politics_reset = true;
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
                } else if let Some(client_mutex) = self.tcp_client.as_ref() {
                    let send_res = client_mutex
                        .lock()
                        .map_err(|err| format!("client lock poisoned: {err}"))
                        .and_then(|mut c| c.send_request_rematch().map_err(|err| err.to_string()));
                    if let Err(err) = send_res {
                        self.push_rules_error("NET_SEND_FAILED", err);
                    }
                    self.ui_revision = self.ui_revision.saturating_add(1);
                } else {
                    self.disconnect_network();
                    self.solo_bot_decklists.clear();
                    self.seat_decklists.clear();
                    self.last_snapshot = None;
                    self.last_spectator_snapshot = None;
                    self.card_target_requirements.clear();
                    self.gui.screen = ArenaScreen::MainMenu;
                    self.gui.lobby = LobbyView::default();
                    let _ = self.gui.apply(ArenaUiInput::PushToast {
                        code: "REMATCH_UNSUPPORTED".to_owned(),
                        message: "Multiplayer rematch is unavailable without an active TCP pod. Host or join a new pod from the menu.".to_owned(),
                        severity: ToastSeverity::Info,
                        ttl_ticks: None,
                    });
                    self.ui_revision = self.ui_revision.saturating_add(1);
                }
            }
            GuiActionIntent::ReturnToMenu => {
                self.solo_session = None;
                self.solo_bot_decklists.clear();
                self.seat_decklists.clear();
                self.last_snapshot = None;
                self.last_spectator_snapshot = None;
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
                        .and_then(|cfg| {
                            apply_config_to_effective_ruleset_with_visibility(
                                0,
                                self.local_seat,
                                &cfg,
                                self.rule0_draft_decklist_visibility,
                            )
                        }) {
                        Ok(effective) => {
                            let label = effective.ruleset.display_name.clone();
                            let vis = effective.decklist_visibility;
                            self.sync_ruleset_to_gui_and_deckbuilder(effective);
                            self.set_decklist_visibility(vis);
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
                if let Ok(parsed_deck) = raw_decklist_to_deck_list(&mtga_text, None) {
                    let mut named = parsed_deck;
                    if named.name.as_deref().is_none_or(|n| n.trim().is_empty())
                        && !deck_name.trim().is_empty()
                    {
                        named.name = Some(deck_name.trim().to_owned());
                    }
                    self.last_custom_deck_submitted = Some(named);
                }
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
        let is_pass_priority = matches!(
            command,
            ef_commander_live_session::ClientCommand::PassPriority
        );
        if self.dedicated_active_match
            && !self.dedicated_spectating
            && let Some(client_mutex) = self.dedicated_client.as_ref()
        {
            if is_pass_priority && self.pending_primary_ack_rev == Some(self.snapshot_revision) {
                self.primary_ack_suppressed_count =
                    self.primary_ack_suppressed_count.saturating_add(1);
                return;
            }
            let send_res = client_mutex
                .lock()
                .map_err(|err| format!("dedicated client lock poisoned: {err}"))
                .and_then(|mut c| c.submit_command(command).map_err(|err| err.to_string()));
            match send_res {
                Ok(()) => {
                    if is_pass_priority {
                        self.pending_primary_ack_rev = Some(self.snapshot_revision);
                        self.ui_revision = self.ui_revision.saturating_add(1);
                    }
                }
                Err(err) => {
                    self.push_rules_error("DEDICATED_SEND_FAILED", err);
                }
            }
            return;
        }
        if let Some(client_mutex) = self.tcp_client.as_ref() {
            if is_pass_priority && self.pending_primary_ack_rev == Some(self.snapshot_revision) {
                self.primary_ack_suppressed_count =
                    self.primary_ack_suppressed_count.saturating_add(1);
                return;
            }
            match serde_json::to_string(&command) {
                Ok(payload) => {
                    let send_res = client_mutex
                        .lock()
                        .map_err(|err| format!("client lock poisoned: {err}"))
                        .and_then(|mut c| {
                            c.send_command_json(payload).map_err(|err| err.to_string())
                        });
                    match send_res {
                        Ok(()) => {
                            if is_pass_priority {
                                self.pending_primary_ack_rev = Some(self.snapshot_revision);
                                self.ui_revision = self.ui_revision.saturating_add(1);
                            }
                        }
                        Err(err) => {
                            self.push_rules_error("NET_SEND_FAILED", err);
                        }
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
        if session.admin_seat().0 == 0 {
            if let Ok(raw) =
                session.snapshot_for(ef_mtg_rules::PlayerId(u32::from(self.local_seat)))
            {
                self.apply_redacted_snapshot(crate::adapter::normalize_dedicated_snapshot(raw));
            }
        } else if let Ok(snapshot) = session.snapshot_for(seat_id(self.local_seat)) {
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
                ClientNetEvent::LobbyUpdated(mut lobby) => {
                    // Preserve authoritative local host bot mutations (AddBot/RemoveBot) when an
                    // in-flight TCP LobbyUpdated frame arrives from before the handler mutation,
                    // while keeping the server's fresh connected/ready state for remote human seats.
                    if let Some(handler_mutex) = self.host_handler.as_ref()
                        && let Ok(handler) = handler_mutex.lock()
                    {
                        let handler_lobby = handler.lobby_snapshot();
                        lobby.seats.retain(|s| !s.is_bot);
                        for bot in handler_lobby.seats.into_iter().filter(|s| s.is_bot) {
                            if !lobby.seats.iter().any(|s| s.seat == bot.seat) {
                                lobby.seats.push(bot);
                            }
                        }
                        lobby.seats.sort_by_key(|s| s.seat);
                    }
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
                ClientNetEvent::MatchStarted { snapshot_json } => {
                    self.gui.summary = None;
                    self.gui.table = None;
                    self.gui.mulligan = ef_arena_gui_state::MulliganView::default();
                    self.gui.target_mode = ef_arena_gui_state::TargetMode::Inactive;
                    self.gui.attacker_assignments.clear();
                    self.gui.blocker_assignments.clear();
                    self.last_snapshot = None;
                    self.card_target_requirements.clear();
                    self.pending_primary_ack_rev = None;
                    self.pending_politics_inbound.clear();
                    self.pending_politics_reset = true;
                    self.apply_snapshot_json(&snapshot_json);
                }
                ClientNetEvent::Snapshot { snapshot_json, .. } => {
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
                        u16::from(seat) + 1
                    )));
                    self.ui_revision = self.ui_revision.saturating_add(1);
                }
                ClientNetEvent::PeerReconnected { seat } => {
                    self.pending_politics_resync = true;
                    let _ = self.gui.apply(ArenaUiInput::AppendActionLog(format!(
                        "Seat {} reconnected.",
                        u16::from(seat) + 1
                    )));
                    self.ui_revision = self.ui_revision.saturating_add(1);
                }
                ClientNetEvent::PoliticsBroadcast {
                    from_seat,
                    payload_json,
                } => {
                    self.pending_politics_inbound
                        .push_back((from_seat, payload_json));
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
                if local_eliminated
                    && let Some(summary) =
                        project_match_summary_for_seat(&snapshot, self.local_seat)
                {
                    let _ = self.gui.apply(ArenaUiInput::ShowMatchSummary(summary));
                }
            }
            SessionPhase::GameOver { .. } => {
                let _ = self
                    .gui
                    .apply(ArenaUiInput::ApplyTableSnapshot(Box::new(table_view)));
                if let Some(summary) = project_match_summary_for_seat(&snapshot, self.local_seat) {
                    let _ = self.gui.apply(ArenaUiInput::ShowMatchSummary(summary));
                }
            }
        }
        self.last_snapshot = Some(snapshot);
        self.snapshot_revision = self.snapshot_revision.saturating_add(1);
        self.pending_primary_ack_rev = None;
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
        let safe_code = scrub_ascii_diag(code);
        let safe_message = scrub_ascii_diag(&message);
        let _ = self.gui.apply(ArenaUiInput::PushToast {
            code: safe_code,
            message: safe_message,
            severity,
            ttl_ticks: None,
        });
        self.ui_revision = self.ui_revision.saturating_add(1);
    }

    /// Pushes a rules-violation error toast into [`ArenaGuiState`] and records `last_error`.
    pub fn push_rules_error(&mut self, code: &str, message: String) {
        self.pending_primary_ack_rev = None;
        let safe_code = scrub_ascii_diag(code);
        let safe_message = scrub_ascii_diag(&message);
        self.last_error = Some(safe_message.clone());
        let _ = self.gui.apply(ArenaUiInput::PushToast {
            code: safe_code,
            message: safe_message,
            severity: ToastSeverity::RulesViolation,
            ttl_ticks: None,
        });
        self.ui_revision = self.ui_revision.saturating_add(1);
    }

    /// Dispatches an input into the embedded MTG Arena [`DeckbuilderState`] and updates previews.
    pub fn apply_deckbuilder_input(&mut self, input: DeckbuilderInput) {
        let actions = self.deckbuilder.apply(input);
        self.mtga_export_preview = self.deckbuilder.export_current_format();
        for action in actions {
            match action {
                DeckbuilderAction::DeckExported { text } => {
                    self.mtga_export_preview = text.clone();
                    self.mtga_import_buffer = text;
                    self.show_mtga_box = true;
                    let fmt_label = self.deckbuilder.export_format.as_str();
                    self.push_toast_notice(
                        "DECK_EXPORTED",
                        format!("Exported active decklist as {fmt_label}."),
                        ToastSeverity::Info,
                    );
                }
                DeckbuilderAction::ExportFormatChanged { format } => {
                    self.mtga_export_preview = self.deckbuilder.export_current_format();
                    self.push_toast_notice(
                        "EXPORT_FORMAT_CHANGED",
                        format!("Export format set to {}.", format.as_str()),
                        ToastSeverity::Info,
                    );
                }
                DeckbuilderAction::ImportFailed { message, .. } => {
                    self.push_rules_error("DECK_IMPORT_FAILED", message);
                }
                DeckbuilderAction::OperationFailed { message } => {
                    self.push_rules_error("DECKBUILDER_ERROR", message);
                }
                DeckbuilderAction::RejectedNonAdmin { message, .. } => {
                    self.push_rules_error("RULE0_NOT_ADMIN", message);
                }
                DeckbuilderAction::DeckImported { name, .. } => {
                    let fmt_suffix = self
                        .deckbuilder
                        .detected_import_format
                        .map_or_else(String::new, |fmt| format!(" ({})", fmt.as_str()));
                    self.push_toast_notice(
                        "DECK_IMPORTED",
                        format!("Imported deck '{name}'{fmt_suffix}."),
                        ToastSeverity::Info,
                    );
                    let warnings = self.deckbuilder.import_warnings.clone();
                    for warning in warnings.iter().take(4) {
                        self.push_toast_notice(
                            "IMPORT_WARNING",
                            warning.clone(),
                            ToastSeverity::Warning,
                        );
                    }
                    if warnings.len() > 4 {
                        self.push_toast_notice(
                            "IMPORT_WARNING",
                            format!("+{} more import warning(s).", warnings.len() - 4),
                            ToastSeverity::Warning,
                        );
                    }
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
            u32::try_from(effective.ruleset.starting_life.max(1)).unwrap_or(1);
        self.deckbuilder.rule0_editor.overrides.max_mana_value =
            effective.ruleset.deck_size.max_mana_value;
        let _ = self
            .deckbuilder
            .apply(DeckbuilderInput::SyncFormatAnnotations { annotations });
        self.rule0_draft = cfg;
        self.decklist_visibility = effective.decklist_visibility;
        self.rule0_draft_decklist_visibility = effective.decklist_visibility;
        if effective.decklist_visibility == DecklistVisibility::Closed {
            self.purge_redacted_seat_decklists();
            self.solo_bot_decklists.clear();
        }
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

    /// Imports a raw universal decklist into the embedded Deckbuilder and pre-selects it for lobby play.
    pub fn load_imported_decklist(&mut self, raw: String, format_hint: Option<DecklistFormat>) {
        self.mtga_import_buffer.clone_from(&raw);
        self.show_mtga_box = true;
        if let Ok(parsed_deck) = raw_decklist_to_deck_list(&raw, format_hint) {
            self.last_custom_deck_submitted = Some(parsed_deck);
        }
        self.apply_deckbuilder_input(DeckbuilderInput::ImportUniversalDecklist {
            text: raw,
            format_hint,
        });
        if self.deckbuilder.detected_import_format.is_some() {
            let slug = self.active_custom_deck_slug();
            self.gui.join_form.selected_deck_id = slug;
        }
        self.ui_revision = self.ui_revision.saturating_add(1);
    }

    /// Explicitly attaches a parsed custom [`DeckList`] to be sent when creating or joining
    /// a dedicated server room.
    pub fn set_custom_deck_for_server(&mut self, deck: Option<DeckList>) {
        self.last_custom_deck_submitted = deck;
        self.ui_revision = self.ui_revision.saturating_add(1);
    }

    /// Connects to a multi-room [`ef_commander_dedicated_server::DedicatedCommanderServer`] and requests `ListRooms`.
    pub fn connect_dedicated_server(&mut self, server_addr: &str) -> Result<(), ArenaGuiError> {
        self.disconnect_dedicated_server();
        let addr: SocketAddr = server_addr.parse().map_err(|err| {
            ArenaGuiError::InvalidConfig(format!("invalid dedicated server address: {err}"))
        })?;
        let mut client = DedicatedServerClient::connect_with_timeout(addr, Duration::from_secs(2))?;
        client.list_rooms()?;
        self.dedicated_server_addr = server_addr.to_owned();
        self.dedicated_connected = true;
        self.dedicated_client = Some(Mutex::new(client));
        self.ui_revision = self.ui_revision.saturating_add(1);
        Ok(())
    }

    /// Cleanly disconnects from any connected dedicated server.
    pub fn disconnect_dedicated_server(&mut self) {
        if let Some(client_mutex) = self.dedicated_client.take()
            && let Ok(mut client) = client_mutex.into_inner()
        {
            client.disconnect();
        }
        self.dedicated_connected = false;
        self.dedicated_room_id = None;
        self.dedicated_spectating = false;
        self.dedicated_reconnect_token = None;
        self.dedicated_lobby = None;
        self.dedicated_active_match = false;
        self.last_spectator_snapshot = None;
        self.seat_decklists.clear();
        self.ui_revision = self.ui_revision.saturating_add(1);
    }

    /// Requests a fresh room list from the connected dedicated server.
    pub fn refresh_dedicated_rooms(&mut self) {
        let Some(client_mutex) = self.dedicated_client.as_ref() else {
            return;
        };
        let res = client_mutex
            .lock()
            .map_err(|err| format!("dedicated client lock poisoned: {err}"))
            .and_then(|mut c| c.list_rooms().map_err(|err| err.to_string()));
        if let Err(err) = res {
            self.push_rules_error("LOBBY_REFRESH_FAILED", err);
        }
    }

    /// Sends a `CreateRoom` request to the connected dedicated server, attaching any imported custom deck.
    pub fn send_dedicated_create_room(&mut self, ux_req: &ef_arena_client_ux::CreateRoomRequest) {
        let Some(client_mutex) = self.dedicated_client.as_ref() else {
            self.push_rules_error(
                "NOT_CONNECTED",
                "Connect to a dedicated server before creating a room.".to_owned(),
            );
            return;
        };
        let creator_name = if self.gui.join_form.player_name.trim().is_empty() {
            "Stelle".to_owned()
        } else {
            self.gui.join_form.player_name.clone()
        };
        let req = DedicatedCreateRoomRequest {
            name: ux_req.name.clone(),
            format: engine_format_from_lobby_ux(ux_req.format),
            max_seats: ux_req.max_seats.clamp(2, 4),
            password: ux_req.password.clone(),
            allow_spectators: ux_req.allow_spectators,
            chess_clock_secs: u64::from(ux_req.chess_clock_secs),
            creator_name,
            deck_id: deck_id_from_str(&self.gui.join_form.selected_deck_id),
            submitted_deck: self.last_custom_deck_submitted.clone(),
            seed: Some(self.seed),
        };
        let res = client_mutex
            .lock()
            .map_err(|err| format!("dedicated client lock poisoned: {err}"))
            .and_then(|mut c| c.create_room(req).map_err(|err| err.to_string()));
        if let Err(err) = res {
            self.push_rules_error("CREATE_ROOM_FAILED", err);
        }
    }

    /// Sends a `JoinRoom` request to the connected dedicated server, attaching any imported custom deck.
    pub fn send_dedicated_join_room(&mut self, room_id: &str, password: Option<String>) {
        let Some(client_mutex) = self.dedicated_client.as_ref() else {
            self.push_rules_error(
                "NOT_CONNECTED",
                "Connect to a dedicated server before joining a room.".to_owned(),
            );
            return;
        };
        let player_name = if self.gui.join_form.player_name.trim().is_empty() {
            "Stelle".to_owned()
        } else {
            self.gui.join_form.player_name.clone()
        };
        let deck_id = deck_id_from_str(&self.gui.join_form.selected_deck_id);
        let custom_deck = self.last_custom_deck_submitted.clone();
        let res = client_mutex
            .lock()
            .map_err(|err| format!("dedicated client lock poisoned: {err}"))
            .and_then(|mut c| {
                c.join_room(
                    RoomId::new(room_id),
                    player_name,
                    password,
                    deck_id,
                    custom_deck,
                )
                .map_err(|err| err.to_string())
            });
        if let Err(err) = res {
            self.push_rules_error("JOIN_ROOM_FAILED", err);
        }
    }

    /// Sends a `SpectateRoom` request to the connected dedicated server.
    pub fn send_dedicated_spectate_room(&mut self, room_id: &str) {
        let Some(client_mutex) = self.dedicated_client.as_ref() else {
            self.push_rules_error(
                "NOT_CONNECTED",
                "Connect to a dedicated server before spectating a room.".to_owned(),
            );
            return;
        };
        let name = if self.gui.join_form.player_name.trim().is_empty() {
            "Spectator".to_owned()
        } else {
            self.gui.join_form.player_name.clone()
        };
        let res = client_mutex
            .lock()
            .map_err(|err| format!("dedicated client lock poisoned: {err}"))
            .and_then(|mut c| {
                c.spectate_room(RoomId::new(room_id), name)
                    .map_err(|err| err.to_string())
            });
        if let Err(err) = res {
            self.push_rules_error("SPECTATE_FAILED", err);
        }
    }

    /// Sends an auto-yield mode (`None` / `F2` / `F6`) update to the dedicated server if connected.
    pub fn send_dedicated_set_auto_yield(&mut self, mode: PriorityYieldMode) {
        let Some(client_mutex) = self.dedicated_client.as_ref() else {
            return;
        };
        if !self.dedicated_active_match || self.dedicated_spectating {
            return;
        }
        let wire_mode = match mode {
            PriorityYieldMode::None => AutoYieldMode::None,
            PriorityYieldMode::AutoPassStackF2 => AutoYieldMode::PassUntilStackResolves,
            PriorityYieldMode::AutoPassUntilEndStepF6 => AutoYieldMode::PassUntilEndStep,
        };
        let res = client_mutex
            .lock()
            .map_err(|err| format!("dedicated client lock poisoned: {err}"))
            .and_then(|mut c| c.set_auto_yield(wire_mode).map_err(|err| err.to_string()));
        if let Err(err) = res {
            self.push_rules_error("AUTO_YIELD_FAILED", err);
        }
    }

    /// Sends a room lobby command (`SetReady`, `SetBotSeat`, `StartMatch`, `LeaveRoom`) to the dedicated server.
    pub fn send_dedicated_lobby_action(&mut self, action: DedicatedLobbyCommand) {
        let Some(client_mutex) = self.dedicated_client.as_ref() else {
            return;
        };
        let res = client_mutex
            .lock()
            .map_err(|err| format!("dedicated client lock poisoned: {err}"))
            .and_then(|mut c| match action {
                DedicatedLobbyCommand::ToggleReady => {
                    let current = self
                        .dedicated_lobby
                        .as_ref()
                        .and_then(|l| l.seats.iter().find(|s| s.seat == self.local_seat))
                        .is_some_and(|s| s.ready);
                    c.set_ready(!current).map_err(|err| err.to_string())
                }
                DedicatedLobbyCommand::AddBot => {
                    let next_open = self.dedicated_lobby.as_ref().and_then(|l| {
                        (0..l.max_seats).find(|idx| !l.seats.iter().any(|s| s.seat == *idx))
                    });
                    if let Some(seat) = next_open {
                        c.set_bot_seat(
                            seat,
                            true,
                            Some(format!("Bot {}", u16::from(seat) + 1)),
                            None,
                        )
                        .map_err(|err| err.to_string())
                    } else {
                        Err("No open seats available for a bot.".to_owned())
                    }
                }
                DedicatedLobbyCommand::StartMatch => c.start_match().map_err(|err| err.to_string()),
                DedicatedLobbyCommand::LeaveRoom => c.leave_room().map_err(|err| err.to_string()),
                DedicatedLobbyCommand::ToggleDecklistVisibility => {
                    let next = match self.decklist_visibility {
                        DecklistVisibility::Closed => DecklistVisibility::Open,
                        DecklistVisibility::Open => DecklistVisibility::Closed,
                    };
                    lobby_ruleset_override_from_config(&self.rule0_draft, next)
                        .and_then(|ov| c.update_rule0(ov).map_err(|err| err.to_string()))
                }
                DedicatedLobbyCommand::RequestSeatDecklists => {
                    c.request_seat_decklists().map_err(|err| err.to_string())
                }
            });
        if let Err(err) = res {
            self.push_rules_error("LOBBY_ACTION_FAILED", err);
        }
    }

    /// Drains non-blocking events from [`DedicatedServerClient`] and updates GUI + UX states.
    pub fn poll_dedicated_events(&mut self, ux: &mut ArenaClientUxState) -> usize {
        let mut drained = Vec::new();
        let still_connected = if let Some(client_mutex) = self.dedicated_client.as_ref()
            && let Ok(mut client) = client_mutex.lock()
        {
            while let Some(msg) = client.poll_event() {
                drained.push(msg);
            }
            client.is_connected()
        } else {
            false
        };
        if self.dedicated_client.is_some() && !still_connected {
            self.dedicated_connected = false;
        }

        let count = drained.len();
        for msg in drained {
            self.net_events_processed = self.net_events_processed.saturating_add(1);
            match msg {
                DedicatedServerMsg::RoomList { rooms } => {
                    let views = rooms.iter().map(dedicated_room_summary_to_ux).collect();
                    let _ = ux.apply(ClientUxInput::SyncLobbyRooms(views));
                    self.ui_revision = self.ui_revision.saturating_add(1);
                }
                DedicatedServerMsg::RoomCreated {
                    room_id,
                    seat,
                    reconnect_token,
                    lobby,
                }
                | DedicatedServerMsg::JoinedRoom {
                    room_id,
                    seat,
                    reconnect_token,
                    lobby,
                } => {
                    self.local_seat = seat;
                    ux.local_seat = seat;
                    ux.stack_inspector.local_seat = seat;
                    ux.zone_drawer.local_seat = seat;
                    self.dedicated_room_id = Some(room_id.clone());
                    self.dedicated_spectating = false;
                    self.dedicated_reconnect_token = Some(reconnect_token);
                    let effective = lobby.effective_ruleset.clone();
                    self.dedicated_lobby = Some(lobby);
                    self.sync_ruleset_to_gui_and_deckbuilder(effective);
                    self.push_toast_notice(
                        "ROOM_JOINED",
                        format!(
                            "Joined room {} as Seat {}.",
                            room_id.as_str(),
                            u16::from(seat) + 1
                        ),
                        ToastSeverity::Info,
                    );
                }
                DedicatedServerMsg::SpectatingRoom {
                    room_id,
                    lobby,
                    match_started,
                    snapshot,
                    ..
                } => {
                    self.dedicated_room_id = Some(room_id.clone());
                    self.dedicated_spectating = true;
                    let effective = lobby.effective_ruleset.clone();
                    self.dedicated_lobby = Some(lobby);
                    self.sync_ruleset_to_gui_and_deckbuilder(effective);
                    if match_started && let Some(spec) = snapshot {
                        self.apply_spectator_snapshot(spec, ux);
                    }
                    self.push_toast_notice(
                        "SPECTATING",
                        format!(
                            "Spectating room {} (hidden hands redacted).",
                            room_id.as_str()
                        ),
                        ToastSeverity::Info,
                    );
                }
                DedicatedServerMsg::ReconnectedRoom {
                    room_id,
                    seat,
                    reconnect_token,
                    lobby,
                    match_started,
                    snapshot,
                    ..
                } => {
                    self.local_seat = seat;
                    ux.local_seat = seat;
                    self.dedicated_room_id = Some(room_id);
                    self.dedicated_spectating = false;
                    self.dedicated_reconnect_token = Some(reconnect_token);
                    let effective = lobby.effective_ruleset.clone();
                    self.dedicated_lobby = Some(lobby);
                    self.sync_ruleset_to_gui_and_deckbuilder(effective);
                    if match_started && let Some(snap) = snapshot {
                        self.dedicated_active_match = true;
                        self.lobby_browser_open = false;
                        self.apply_redacted_snapshot(normalize_dedicated_snapshot(snap));
                        self.sync_snapshot_into_ux(ux);
                    }
                    self.ui_revision = self.ui_revision.saturating_add(1);
                }
                DedicatedServerMsg::LeftRoom { .. } => {
                    self.dedicated_room_id = None;
                    self.dedicated_spectating = false;
                    self.dedicated_reconnect_token = None;
                    self.dedicated_lobby = None;
                    self.dedicated_active_match = false;
                    self.last_spectator_snapshot = None;
                    self.seat_decklists.clear();
                    self.refresh_dedicated_rooms();
                    self.ui_revision = self.ui_revision.saturating_add(1);
                }
                DedicatedServerMsg::LobbyUpdated { lobby } => {
                    let effective = lobby.effective_ruleset.clone();
                    self.dedicated_lobby = Some(lobby);
                    self.sync_ruleset_to_gui_and_deckbuilder(effective);
                    self.ui_revision = self.ui_revision.saturating_add(1);
                }
                DedicatedServerMsg::SeatDecklists {
                    visibility,
                    entries,
                } => {
                    self.apply_seat_decklists(visibility, entries);
                }
                DedicatedServerMsg::MatchStarted { seat, snapshot, .. } => {
                    self.local_seat = seat;
                    ux.local_seat = seat;
                    ux.stack_inspector.local_seat = seat;
                    ux.zone_drawer.local_seat = seat;
                    self.dedicated_active_match = true;
                    self.dedicated_spectating = false;
                    self.lobby_browser_open = false;
                    self.solo_session = None;
                    self.apply_redacted_snapshot(normalize_dedicated_snapshot(snapshot));
                    self.sync_snapshot_into_ux(ux);
                }
                DedicatedServerMsg::PlayerSnapshot { snapshot, .. } => {
                    self.dedicated_active_match = true;
                    self.apply_redacted_snapshot(normalize_dedicated_snapshot(snapshot));
                    self.sync_snapshot_into_ux(ux);
                }
                DedicatedServerMsg::SpectatorMatchStarted { snapshot, .. }
                | DedicatedServerMsg::SpectatorSnapshot { snapshot, .. } => {
                    self.apply_spectator_snapshot(snapshot, ux);
                }
                DedicatedServerMsg::CommandRejected { reason }
                | DedicatedServerMsg::AdminActionRejected { reason } => {
                    self.push_rules_error("SERVER_REJECTED", reason);
                }
                DedicatedServerMsg::Error { message } => {
                    if let Some(prompt) = ux.lobby_browser.password_prompt.as_ref() {
                        let room_id = prompt.room_id.clone();
                        let _ = ux.apply(ClientUxInput::RejectRoomPassword {
                            room_id,
                            message: message.clone(),
                        });
                    }
                    self.push_rules_error("SERVER_ERROR", message);
                }
                DedicatedServerMsg::ServerShuttingDown => {
                    self.dedicated_connected = false;
                    self.push_toast_notice(
                        "SERVER_SHUTDOWN",
                        "Dedicated server shut down.".to_owned(),
                        ToastSeverity::Warning,
                    );
                }
                _ => {}
            }
        }
        count
    }

    fn apply_spectator_snapshot(
        &mut self,
        spec: SpectatorTableSnapshot,
        ux: &mut ArenaClientUxState,
    ) {
        self.lobby_browser_open = false;
        self.dedicated_active_match = true;
        self.dedicated_spectating = true;
        let redacted = spectator_snapshot_to_redacted(&spec);
        self.last_spectator_snapshot = Some(spec);
        self.apply_redacted_snapshot(redacted);
        self.sync_snapshot_into_ux(ux);
    }

    /// Synchronizes current [`ArenaGuiState`] table, stack, phase stops, and zones into [`ArenaClientUxState`].
    pub fn sync_snapshot_into_ux(&self, ux: &mut ArenaClientUxState) {
        ux.local_seat = self.local_seat;
        ux.zone_drawer.local_seat = self.local_seat;
        ux.stack_inspector.local_seat = self.local_seat;

        let Some(table) = self.gui.table.as_ref() else {
            return;
        };
        let _ = ux.apply(ClientUxInput::SyncFromTableView(Box::new(table.clone())));

        // Sync Graveyard, Exile, and Command Zone cards for local seat from authoritative snapshot.
        let to_zone_entry =
            |card: &ef_arena_gui_state::GuiCardView, zone: DrawerZoneKind| ZoneCardEntry {
                object_id: card.object_id,
                name: card.name.clone(),
                mana_cost: card.mana_cost.clone(),
                mana_value: card.mana_value,
                type_line: card.type_line.clone(),
                oracle_text: card.oracle_text.clone(),
                color_identity: card.color_identity.clone(),
                owner_seat: card.owner_seat,
                zone,
                commander_tax: card.commander_tax,
            };

        let lp = &table.local_player;
        let (graveyard_cards, exile_cards) = if let Some(snap) = self.last_snapshot.as_ref() {
            let gy = snap
                .seats
                .iter()
                .find(|s| seat_u8(s.player) == lp.seat)
                .map(|s| {
                    s.graveyard
                        .iter()
                        .map(|c| {
                            let tax = s
                                .commander_tax
                                .get(&c.object_id.0.to_string())
                                .copied()
                                .unwrap_or(0);
                            let gv = crate::adapter::card_view_to_gui(
                                c,
                                ef_arena_gui_state::CardZone::Graveyard,
                                tax,
                                ef_arena_gui_state::LegalityStatus::NotPlayable,
                                &std::collections::BTreeSet::new(),
                                &std::collections::BTreeSet::new(),
                            );
                            to_zone_entry(&gv, DrawerZoneKind::Graveyard)
                        })
                        .collect()
                })
                .unwrap_or_default();
            let ex = snap
                .exile_zone
                .iter()
                .map(|c| {
                    let gv = crate::adapter::card_view_to_gui(
                        c,
                        ef_arena_gui_state::CardZone::Exile,
                        0,
                        ef_arena_gui_state::LegalityStatus::NotPlayable,
                        &std::collections::BTreeSet::new(),
                        &std::collections::BTreeSet::new(),
                    );
                    to_zone_entry(&gv, DrawerZoneKind::Exile)
                })
                .collect();
            (gy, ex)
        } else {
            (Vec::new(), Vec::new())
        };
        let _ = ux.apply(ClientUxInput::SyncZoneCards {
            seat: lp.seat,
            zone: DrawerZoneKind::Graveyard,
            cards: graveyard_cards,
        });
        let _ = ux.apply(ClientUxInput::SyncZoneCards {
            seat: lp.seat,
            zone: DrawerZoneKind::Exile,
            cards: exile_cards,
        });
        let _ = ux.apply(ClientUxInput::SyncZoneCards {
            seat: lp.seat,
            zone: DrawerZoneKind::CommandZone,
            cards: lp
                .commanders
                .iter()
                .map(|c| to_zone_entry(c, DrawerZoneKind::CommandZone))
                .collect(),
        });

        // Sync hovered/pinned inspector card metadata if ArenaGuiState has an inspected card.
        if let Some(inspected) = self.gui.inspected_card() {
            let view = InspectableCardView::from_gui_card(inspected);
            let _ = ux.apply(ClientUxInput::HoverInspectCard(Some(view)));
        }
    }

    /// Returns a human-readable deck slug derived from the active Deckbuilder deck title.
    #[must_use]
    pub fn active_custom_deck_slug(&self) -> String {
        format!("custom:{}", slugify_deck_name(&self.deckbuilder.deck_name))
    }

    /// Updates [`DecklistVisibility`] for Singleplayer or local Rule-0 editing.
    ///
    /// Fails closed when transitioning to [`DecklistVisibility::Closed`]: purges cached
    /// non-owning `seat_decklists` entries and clears `solo_bot_decklists`.
    pub fn set_decklist_visibility(&mut self, visibility: DecklistVisibility) {
        self.decklist_visibility = visibility;
        self.rule0_draft_decklist_visibility = visibility;
        self.rule0_draft.decklist_visibility_open = visibility == DecklistVisibility::Open;
        if visibility == DecklistVisibility::Closed {
            self.solo_bot_decklists.clear();
            self.purge_redacted_seat_decklists();
        } else if self.solo_session.is_some() {
            let bot_decks = [
                DeckId::BelobogCitadel,
                DeckId::XianzhouLuofu,
                DeckId::PenaconyReverie,
            ];
            self.refresh_solo_bot_decklists(&bot_decks);
        }
        if self.dedicated_room_id.is_none()
            && let Ok(effective) = apply_config_to_effective_ruleset_with_visibility(
                self.gui.lobby.host_seat,
                self.gui.lobby.host_seat,
                &self.rule0_draft,
                visibility,
            )
        {
            self.active_ruleset = effective;
            self.apply_active_ruleset_bracket();
        }
        self.ui_revision = self.ui_revision.saturating_add(1);
    }

    /// Toggles [`DecklistVisibility`] between `Closed` and `Open` and returns the new value.
    pub fn toggle_decklist_visibility(&mut self) -> DecklistVisibility {
        let next = match self.decklist_visibility {
            DecklistVisibility::Closed => DecklistVisibility::Open,
            DecklistVisibility::Open => DecklistVisibility::Closed,
        };
        self.set_decklist_visibility(next);
        next
    }

    /// Toggles the staged Rule-0 draft `DecklistVisibility` (`Closed` <-> `Open`).
    pub fn toggle_rule0_draft_decklist_visibility(&mut self) -> DecklistVisibility {
        self.rule0_draft_decklist_visibility = match self.rule0_draft_decklist_visibility {
            DecklistVisibility::Closed => DecklistVisibility::Open,
            DecklistVisibility::Open => DecklistVisibility::Closed,
        };
        self.rule0_draft.decklist_visibility_open =
            self.rule0_draft_decklist_visibility == DecklistVisibility::Open;
        self.ui_revision = self.ui_revision.saturating_add(1);
        self.rule0_draft_decklist_visibility
    }

    /// Requests per-viewer projected seat decklists from the active dedicated server.
    pub fn request_dedicated_seat_decklists(&mut self) {
        self.send_dedicated_lobby_action(DedicatedLobbyCommand::RequestSeatDecklists);
    }

    /// Sends a dedicated-server `UpdateRule0Override` changing `decklist_visibility` while
    /// preserving all other draft Rule-0 settings.
    pub fn send_dedicated_decklist_visibility(&mut self, visibility: DecklistVisibility) {
        let Some(client_mutex) = self.dedicated_client.as_ref() else {
            return;
        };
        let res =
            lobby_ruleset_override_from_config(&self.rule0_draft, visibility).and_then(|ov| {
                client_mutex
                    .lock()
                    .map_err(|err| format!("dedicated client lock poisoned: {err}"))
                    .and_then(|mut c| c.update_rule0(ov).map_err(|err| err.to_string()))
            });
        if let Err(err) = res {
            self.push_rules_error("DECKLIST_VISIBILITY_FAILED", err);
        }
    }

    /// Applies server-projected [`SeatDecklistView`] entries with client-side fail-closed
    /// redaction whenever `visibility == DecklistVisibility::Closed`.
    pub fn apply_seat_decklists(
        &mut self,
        visibility: DecklistVisibility,
        entries: Vec<SeatDecklistView>,
    ) {
        self.decklist_visibility = visibility;
        self.rule0_draft_decklist_visibility = visibility;
        let local_seat = self.local_seat;
        self.seat_decklists = entries
            .into_iter()
            .map(|mut entry| {
                let is_owner = !self.dedicated_spectating && entry.seat == local_seat;
                let allow_details = is_owner || visibility == DecklistVisibility::Open;
                if !allow_details || entry.decklist_redacted {
                    entry.custom_deck_name = None;
                    entry.visible_decklist = None;
                    entry.decklist_redacted = true;
                }
                entry
            })
            .collect();
        self.ui_revision = self.ui_revision.saturating_add(1);
    }

    /// Synchronizes decklist visibility and validated opponent/bot decklists into
    /// [`OddsPersonaHudResource`], strictly failing closed when `Closed`.
    pub fn sync_decklist_visibility_to_odds(&self, odds: &mut OddsPersonaHudResource) {
        if self.solo_session.is_some() {
            odds.seat_decklist_meta.clear();
            if self.decklist_visibility == DecklistVisibility::Open {
                odds.sync_open_opponent_decklists(
                    DecklistVisibility::Open,
                    self.solo_bot_decklists.clone(),
                );
            } else {
                odds.sync_open_opponent_decklists(DecklistVisibility::Closed, BTreeMap::new());
            }
        } else if !self.seat_decklists.is_empty() || self.dedicated_room_id.is_some() {
            let local_viewer = if self.dedicated_spectating {
                u8::MAX
            } else {
                self.local_seat
            };
            odds.sync_seat_decklists(local_viewer, self.decklist_visibility, &self.seat_decklists);
        } else {
            odds.set_decklist_visibility(self.decklist_visibility);
        }
    }

    fn refresh_solo_bot_decklists(&mut self, bot_decks: &[DeckId; 3]) {
        self.solo_bot_decklists.clear();
        if self.decklist_visibility != DecklistVisibility::Open {
            return;
        }
        for (idx, deck_id) in bot_decks.iter().enumerate() {
            let seat = u8::try_from(idx + 1).unwrap_or(u8::MAX);
            let bp = deck_by_id(*deck_id);
            let cards = open_decklist_cards_from_blueprint(&bp);
            if !cards.is_empty() {
                self.solo_bot_decklists.insert(seat, cards);
            }
        }
    }

    fn purge_redacted_seat_decklists(&mut self) {
        let local_seat = self.local_seat;
        for entry in &mut self.seat_decklists {
            let is_owner = !self.dedicated_spectating && entry.seat == local_seat;
            if !is_owner {
                entry.custom_deck_name = None;
                entry.visible_decklist = None;
                entry.decklist_redacted = true;
            }
        }
    }

    /// Serializes and dispatches `rule0_draft` through the dedicated server or Lobby Admin
    /// ruleset pipeline.
    pub fn apply_rule0_draft(&mut self) {
        if self.dedicated_client.is_some() && self.dedicated_room_id.is_some() {
            let vis = self.rule0_draft_decklist_visibility;
            self.send_dedicated_decklist_visibility(vis);
            return;
        }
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

/// Lobby actions sent to a connected multi-room [`ef_commander_dedicated_server::DedicatedCommanderServer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DedicatedLobbyCommand {
    /// Toggle ready status for the local seat.
    ToggleReady,
    /// Lobby Admin: fill the first open seat with an AI bot.
    AddBot,
    /// Lobby Admin: start the match.
    StartMatch,
    /// Leave the active room.
    LeaveRoom,
    /// Lobby Admin: toggle peer decklist visibility (`Closed` <-> `Open`).
    ToggleDecklistVisibility,
    /// Request per-viewer projected seat decklists for the active room.
    RequestSeatDecklists,
}

/// Optional live GPU renderer toggles forwarded from `ef-game-app` CLI flags.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ArenaNativeRenderOptions {
    /// Enable `EfSolariLivePlugin` (`--solari`, requires `solari-live` feature).
    pub solari: bool,
    /// Enable `EfVirtualGeometryMeshletPlugin` (`--meshlet`, requires `meshlet-live` feature).
    pub meshlet: bool,
}

impl Plugin for ArenaBevyGuiPlugin {
    fn build(&self, app: &mut App) {
        let mut resource = ArenaGuiSessionResource::new(self.config.clone());
        let ux_resource = ArenaClientUxResource::new(resource.local_seat);
        if let ArenaGuiLaunchConfig::ConnectDedicatedServer { server_addr, .. } = &self.config {
            let addr = server_addr.clone();
            if let Err(err) = resource.connect_dedicated_server(&addr) {
                resource.push_rules_error("CONNECT_SERVER_FAILED", err.to_string());
            }
        }
        #[cfg(feature = "native-window")]
        app.add_plugins((
            crate::tabletop_3d_bridge::ArenaTabletop3dBridgePlugin,
            ef_live_window_bridge::LiveWindowBridgePlugin::for_target(
                ef_render_viewport_plan::PlatformRenderTarget::DesktopHardwareRt,
                ef_bevy_renderer::HardwareExecutionLabel::DesktopRtGpu,
            ),
            ef_render_pathtrace::RenderPathtraceBevyPlugin::default(),
            // Converged G85 native render/GPU plugins (gated behind native-window):
            ef_arena_table_ux::ArenaTableUxBevyPlugin,
            ef_card_summon_3d_fx::CardSummon3dFxBevyPlugin,
            ef_procedural_card_art::ProceduralCardArtBevyPlugin::default(),
            ef_render_viewport_plan::RenderViewportPlanBevyPlugin,
            ef_shader_lab::ShaderLabBevyPlugin::default(),
            ef_upscaler_framegen_bridge::UpscalerFramegenBevyPlugin::default(),
            ef_vfx_timeline::VfxTimelineBevyPlugin,
            ef_viewport_wgpu_bridge::ViewportWgpuBridgeBevyPlugin::default(),
        ));
        app.insert_resource(resource)
            .insert_resource(ux_resource)
            .init_resource::<DesktopModeHubResource>()
            .init_resource::<ArenaPolishResource>()
            .init_resource::<ArenaFullSuiteResource>()
            .init_resource::<G76UxResource>()
            .init_resource::<OddsPersonaHudResource>()
            .add_plugins((
                G77G78UxPlugin,
                KineticMenuStagePlugin::default(),
                RepliconEcsBridgePlugin,
                crate::g115_unified_mount::G115UnifiedMountPlugin,
                crate::g124_tabletop_ux_bridge::G124TabletopUxBridgePlugin,
                crate::g124_progression_audio_bridge::G124ProgressionAudioBridgePlugin,
            ));
        if !app.is_plugin_added::<crate::g125_meta_deck_bridge::G125MetaDeckBridgePlugin>() {
            app.add_plugins(crate::g125_meta_deck_bridge::G125MetaDeckBridgePlugin);
        }
        if !app.is_plugin_added::<crate::g125_board_combat_tutorial_bridge::G125BoardCombatTutorialBridgePlugin>() {
            app.add_plugins(crate::g125_board_combat_tutorial_bridge::G125BoardCombatTutorialBridgePlugin);
        }
        if !app
            .is_plugin_added::<crate::g127_dlss5_neural_gui_bridge::G127Dlss5NeuralGuiBridgePlugin>(
            )
        {
            app.add_plugins(crate::g127_dlss5_neural_gui_bridge::G127Dlss5NeuralGuiBridgePlugin);
        }
        if !app
            .is_plugin_added::<crate::g128_cloud_gateway_hud_bridge::G128CloudGatewayHudBridgePlugin>(
            )
        {
            app.add_plugins(crate::g128_cloud_gateway_hud_bridge::G128CloudGatewayHudBridgePlugin);
        }
        if !app.is_plugin_added::<crate::g126_live_settings_autopass_bridge::G126LiveSettingsAutopassBridgePlugin>() {
            app.add_plugins(crate::g126_live_settings_autopass_bridge::G126LiveSettingsAutopassBridgePlugin);
        }
        if !app.is_plugin_added::<crate::modal_parity_panels::ModalParityPlugin>() {
            app.add_plugins(crate::modal_parity_panels::ModalParityPlugin);
        }
        if !app.is_plugin_added::<crate::keyword_inspector_strip::KeywordInspectorPlugin>() {
            app.add_plugins(crate::keyword_inspector_strip::KeywordInspectorPlugin);
        }
        if !app
            .is_plugin_added::<crate::g143_analytics_hover_bridge::G143AnalyticsHoverBridgePlugin>()
        {
            app.add_plugins(crate::g143_analytics_hover_bridge::G143AnalyticsHoverBridgePlugin);
        }
        if !app.is_plugin_added::<crate::g144_weather_hud_bridge::G144WeatherHudBridgePlugin>() {
            app.add_plugins(crate::g144_weather_hud_bridge::G144WeatherHudBridgePlugin);
        }
        // Converged G81 Bevy 0.20.1 subsystem plugins (headless-safe defaults):
        app.add_plugins((
            ef_bevy_rules_ecs::MtgRulesEcsPlugin::default(),
            ef_gpu_ecs_swarms::EfGpuTokenSwarmPlugin::default(),
            ef_stem_mixer_hud::EfStemMixerBevyPlugin::default(),
            ef_vfx_summon::SummonVfxPlugin,
            ef_vrm_stage::StageTheaterPlugin,
            ef_holo_summon_director::HoloSummonDirectorPlugin,
            ef_cloth_hair_sim::ClothHairSimPlugin,
            ef_tabletop_3d::Tabletop3dPlugin,
            ef_roguelike_ui::RoguelikeUiPlugin,
            ef_game_shell::ElysianGameShellPlugin,
        ))
        // Converged G84 Bevy 0.20.1 game subsystem plugins (headless-safe defaults):
        .add_plugins((
            ef_arena_board_presets::BoardPresetsBevyPlugin,
            ef_arena_onboarding_quests::OnboardingQuestsBevyPlugin,
            ef_asset_streaming::AssetStreamingBevyPlugin::default(),
            ef_combat_choreography_ux::CombatChoreographyBevyPlugin,
            ef_commander_politics_hud::CommanderPoliticsHudBevyPlugin,
            ef_cosmetics_playmats::CosmeticsPlaymatsBevyPlugin,
            ef_draft_sealed_gui_ux::DraftSealedBevyPlugin,
            ef_library_scry_tutor_ux::LibraryScryTutorBevyPlugin,
            ef_live_match_spectator_hud::SpectatorHudBevyPlugin,
        ))
        .add_plugins((
            ef_roguelike_bevy_screens::RoguelikeScreensBevyPlugin,
            ef_scene_studio::SceneStudioPlugin,
            ef_sideboard_bo3_ux::SideboardBo3BevyPlugin,
            ef_stack_trigger_ux::StackTriggerHudBevyPlugin,
            ef_story_campaign_ux::StoryCampaignBevyPlugin,
            ef_tabletop_hand_layout::TabletopHandLayoutBevyPlugin,
            ef_targeting_arrow_ux::TargetingArrowBevyPlugin,
            ef_turn_phase_cinema_ux::TurnPhaseCinemaBevyPlugin,
        ))
        // Converged G85 Bevy 0.20.1 game subsystem plugins (headless-safe defaults):
        .add_plugins((
            ef_arena_playable_slice::ArenaPlayableSliceBevyPlugin,
            ef_arena_telemetry_hud::ArenaTelemetryHudBevyPlugin,
            ef_arena_ux::ArenaUxBevyPlugin,
            ef_crossplatform_perf_hud::CrossplatformPerfHudBevyPlugin,
            ef_desktop_wasm_runner::DesktopWasmRunnerBevyPlugin::default(),
            ef_interactive_tutorial_flow::InteractiveTutorialBevyPlugin,
            ef_mobile_touch_shell::MobileTouchShellBevyPlugin::default(),
            ef_replay_match_theater::ReplayMatchTheaterBevyPlugin,
            ef_rig_anim::RigAnimBevyPlugin,
            ef_stage3d_theater_player::Stage3dTheaterBevyPlugin,
            ef_tabletop_hud_ux::TabletopHudUxBevyPlugin,
            ef_tabletop_shortcuts_a11y::TabletopShortcutsA11yBevyPlugin,
            ef_vrm_summon_rig_bridge::VrmSummonRigBevyPlugin,
        ));

        #[cfg(feature = "audio-live")]
        app.add_plugins((
            ef_audio_playback_bridge::EfAudioPlaybackBevyPlugin,
            ef_audio_director::AudioDirectorBevyPlugin,
            ef_card_art_audio_pipeline::CardArtAudioPipelineBevyPlugin::default(),
            ef_spatial_audio_director::SpatialAudioDirectorBevyPlugin,
            ef_tabletop_audio_haptics::TabletopAudioHapticsBevyPlugin,
            ef_voice_cast_bridge::VoiceCastBridgeBevyPlugin::default(),
            ef_voice_emote_director::VoiceEmoteDirectorBevyPlugin,
        ));
        #[cfg(not(feature = "audio-live"))]
        app.add_plugins(ef_audio_playback_bridge::EfAudioPlaybackPlugin);

        #[cfg(feature = "solari-live")]
        app.add_plugins((
            ef_neural_render_frontier::NeuralRenderFrontierBevyPlugin::default(),
            ef_solari_lighting::EfSolariLivePlugin::default(),
        ));
        #[cfg(feature = "meshlet-live")]
        app.add_plugins(ef_virtual_geometry::EfVirtualGeometryMeshletPlugin::default());

        app.init_state::<ArenaBevyScreenState>()
            .add_systems(
                Startup,
                (
                    setup_arena_ui_root,
                    crate::modal_parity_panels::setup_modal_parity_toggle_bar,
                    crate::modal_parity_panels::setup_modal_parity_overlay_root,
                    setup_native_camera_if_enabled,
                ),
            )
            .add_systems(
                bevy::app::PostStartup,
                (
                    hide_headless_companion_shell_nodes,
                    hide_g85_companion_hud_roots,
                ),
            )
            .add_systems(
                Update,
                (
                    arena_handle_keyboard_shortcuts,
                    crate::modal_parity_panels::modal_parity_toggle_hotkey_system,
                    crate::modal_parity_panels::modal_parity_toggle_button_system,
                    crate::modal_parity_panels::modal_parity_inner_button_system,
                    crate::modal_parity_panels::modal_parity_escape_hotkey_system,
                    arena_handle_button_interactions,
                    arena_update_button_hover_visuals,
                    arena_tick_session_and_network,
                    sync_tcp_politics_system,
                    sync_arena_snapshot_to_ecs_tabletop,
                    arena_sync_screen_state,
                    crate::keyword_inspector_strip::clear_keyword_inspector_on_screen_change,
                    crate::keyword_inspector_strip::sync_inspected_card_to_keyword_inspector,
                    arena_sync_ui_tree,
                    crate::modal_parity_panels::sync_modal_parity_overlay_system,
                )
                    .chain(),
            )
            .configure_sets(
                Update,
                (
                    crate::g143_analytics_hover_bridge::G143AnalyticsHoverSystems::SyncDeckAnalytics
                        .after(arena_sync_screen_state),
                    crate::g143_analytics_hover_bridge::G143AnalyticsHoverSystems::SyncCardHoverExplainer
                        .before(arena_sync_ui_tree),
                    crate::g144_weather_hud_bridge::G144WeatherHudSystems::SyncWeatherHud
                        .after(arena_sync_screen_state)
                        .before(arena_sync_ui_tree),
                ),
            );
    }
}

/// Keeps companion headless plugin UI marker nodes live in ECS without drawing
/// stray placeholder text over the primary MTG Arena Commander HUD.
#[allow(clippy::type_complexity)]
fn hide_headless_companion_shell_nodes(
    mut shell_nodes: bevy::ecs::system::Query<
        &mut bevy::ui::Node,
        bevy::ecs::query::Or<(
            bevy::ecs::query::With<ef_game_shell::ShellRootNode>,
            bevy::ecs::query::With<ef_roguelike_ui::PlaneMapPanelNode>,
            bevy::ecs::query::With<ef_roguelike_ui::DivergentHudPanelNode>,
            bevy::ecs::query::With<ef_roguelike_ui::CurrencyShopPanelNode>,
            bevy::ecs::query::With<ef_roguelike_ui::TrashyRaccoonPanelNode>,
            bevy::ecs::query::With<ef_roguelike_ui::OnboardingHintsPanelNode>,
        )>,
    >,
    mut companion_hud_roots: bevy::ecs::system::Query<
        &mut bevy::ui::Node,
        (
            bevy::ecs::query::Or<(
                bevy::ecs::query::With<ef_arena_onboarding_quests::OnboardingUiRoot>,
                bevy::ecs::query::With<ef_commander_politics_hud::PoliticsHudRoot>,
                bevy::ecs::query::With<ef_draft_sealed_gui_ux::LimitedUiRoot>,
                bevy::ecs::query::With<ef_library_scry_tutor_ux::LibraryModalRoot>,
                bevy::ecs::query::With<ef_live_match_spectator_hud::SpectatorHudRoot>,
                bevy::ecs::query::With<ef_roguelike_bevy_screens::RoguelikeUiRoot>,
                bevy::ecs::query::With<ef_sideboard_bo3_ux::SideboardHudRoot>,
                bevy::ecs::query::With<ef_stack_trigger_ux::StackTowerRoot>,
                bevy::ecs::query::With<ef_story_campaign_ux::StoryCampaignUiRoot>,
            )>,
            bevy::ecs::query::Without<ef_game_shell::ShellRootNode>,
            bevy::ecs::query::Without<ef_roguelike_ui::PlaneMapPanelNode>,
            bevy::ecs::query::Without<ef_roguelike_ui::DivergentHudPanelNode>,
            bevy::ecs::query::Without<ef_roguelike_ui::CurrencyShopPanelNode>,
            bevy::ecs::query::Without<ef_roguelike_ui::TrashyRaccoonPanelNode>,
            bevy::ecs::query::Without<ef_roguelike_ui::OnboardingHintsPanelNode>,
        ),
    >,
) {
    for mut node in &mut shell_nodes {
        node.display = bevy::ui::Display::None;
    }
    for mut node in &mut companion_hud_roots {
        node.display = bevy::ui::Display::None;
    }
}

/// Keeps G85 companion HUD plugin marker roots live in ECS without drawing
/// stray placeholder overlays over the primary MTG Arena Commander HUD.
#[allow(clippy::type_complexity)]
fn hide_g85_companion_hud_roots(
    mut g85_hud_roots: bevy::ecs::system::Query<
        &mut bevy::ui::Node,
        bevy::ecs::query::Or<(
            bevy::ecs::query::With<ef_arena_playable_slice::bevy_plugin::PlayableSliceHudRoot>,
            bevy::ecs::query::With<ef_arena_telemetry_hud::bevy_plugin::TelemetryHudRoot>,
            bevy::ecs::query::With<ef_arena_ux::bevy_plugin::ArenaUxHudRoot>,
            bevy::ecs::query::With<ef_arena_ux::bevy_plugin::ArenaUxTooltipNode>,
            bevy::ecs::query::With<ef_crossplatform_perf_hud::bevy_plugin::PerfHudRoot>,
            bevy::ecs::query::With<ef_replay_match_theater::ReplayTheaterRoot>,
            bevy::ecs::query::With<ef_tabletop_hud_ux::TabletopHudRoot>,
        )>,
    >,
) {
    for mut node in &mut g85_hud_roots {
        node.display = bevy::ui::Display::None;
    }
}

#[cfg(feature = "native-window")]
fn setup_native_camera_if_enabled(mut commands: bevy::ecs::system::Commands) {
    // Camera3d (spawned by EfTabletop3dScenePlugin) renders at order 0.
    // Camera2d renders the transparent Bevy UI overlay cleanly on top at order 1
    // with ClearColorConfig::None so the live 3D PBR battlefield is never wiped!
    commands.spawn((
        bevy::prelude::Camera2d,
        bevy::camera::Camera {
            order: 1,
            clear_color: bevy::camera::ClearColorConfig::None,
            ..Default::default()
        },
        bevy::core_pipeline::tonemapping::Tonemapping::None,
        bevy::ui::IsDefaultUiCamera,
    ));
}

#[cfg(not(feature = "native-window"))]
fn setup_native_camera_if_enabled() {}

fn arena_tick_session_and_network(
    mut session: ResMut<ArenaGuiSessionResource>,
    mut ux: ResMut<ArenaClientUxResource>,
    mut hub: ResMut<DesktopModeHubResource>,
    mut polish: ResMut<ArenaPolishResource>,
    mut suite: ResMut<ArenaFullSuiteResource>,
    mut odds_persona: ResMut<OddsPersonaHudResource>,
) {
    session.ticks = session.ticks.saturating_add(1);
    let _ = ux.apply(ClientUxInput::AdvanceTicks { delta: 1 });
    let toasts_before = session.gui.toasts.len();
    let _ = session.gui.apply(ArenaUiInput::AdvanceTicks { delta: 1 });
    if session.gui.toasts.len() != toasts_before {
        session.ui_revision = session.ui_revision.saturating_add(1);
    }

    let rev_before = session.ui_revision;
    while let Some(input) = session.pending_inputs.pop_front() {
        session.process_input(input);
    }

    let _ = session.poll_network_events();
    let _ = session.poll_dedicated_events(&mut ux.0);
    let bot_steps = session.step_solo_bots();
    let state_changed = session.ui_revision != rev_before || bot_steps > 0;
    let vis_changed = odds_persona.decklist_visibility != session.decklist_visibility;
    let needs_odds_table_sync =
        session.gui.table.is_some() && odds_persona.odds_view_model.is_none();
    if state_changed || vis_changed || needs_odds_table_sync {
        session.sync_decklist_visibility_to_odds(&mut odds_persona);
        if state_changed {
            session.sync_snapshot_into_ux(&mut ux.0);
        }
        if let Some(table) = session.gui.table.as_ref() {
            if state_changed {
                hub.update_hand_fan_and_auto_tap(table);
                polish.sync_from_live_table(table);
                suite.sync_from_live_table(table);
            }
            odds_persona.sync_from_table(table, session.last_snapshot.as_ref());
        }
        if state_changed
            && let Some(toast) = session.gui.toasts.last()
            && toast.severity == ToastSeverity::RulesViolation
        {
            hub.record_rules_error_coach_tip(&toast.code, &toast.message);
        }
    }
}

fn sync_tcp_politics_system(
    mut session: ResMut<ArenaGuiSessionResource>,
    mut modal_state: ResMut<crate::modal_parity_panels::DesktopModalParityState>,
) {
    if session.pending_politics_reset {
        session.pending_politics_reset = false;
        session.pending_politics_resync = false;
        modal_state.politics.reset_for_new_match();
    }
    let tcp_active = session.tcp_client.is_some();
    if modal_state.politics.tcp_relay_active != tcp_active {
        modal_state.politics.tcp_relay_active = tcp_active;
    }
    if modal_state.politics.local_seat != session.local_seat {
        modal_state.politics.local_seat = session.local_seat;
    }
    if session.pending_politics_resync {
        session.pending_politics_resync = false;
        if tcp_active {
            let local_seat = session.local_seat;
            let mut replay = Vec::new();
            for deal in &modal_state.politics.deals {
                if deal.from_seat == local_seat {
                    replay.push(crate::modal_parity_panels::TcpPoliticsAction::ProposeDeal {
                        deal_id: deal.deal_id,
                        target_seat: deal.target_seat,
                        summary: deal.summary.clone(),
                        turns: deal.turns,
                    });
                }
                if deal.target_seat == local_seat
                    && deal.status != crate::modal_parity_panels::PoliticsDealStatus::Pending
                {
                    replay.push(crate::modal_parity_panels::TcpPoliticsAction::RespondDeal {
                        deal_id: deal.deal_id,
                        accepted: deal.status
                            == crate::modal_parity_panels::PoliticsDealStatus::Accepted,
                    });
                }
            }
            modal_state.politics.pending_outbound.extend(replay);
        }
    }

    if !modal_state.politics.pending_outbound.is_empty() {
        let outbound = std::mem::take(&mut modal_state.politics.pending_outbound);
        let mut errors: Vec<(&'static str, String)> = Vec::new();
        if let Some(client_mutex) = session.tcp_client.as_ref() {
            for act in outbound {
                match serde_json::to_string(&act) {
                    Ok(json) => {
                        let send_res = client_mutex
                            .lock()
                            .map_err(|err| format!("client lock poisoned: {err}"))
                            .and_then(|mut c| {
                                c.send_politics_action(json).map_err(|err| err.to_string())
                            });
                        if let Err(err) = send_res {
                            errors.push(("NET_SEND_FAILED", err));
                        }
                    }
                    Err(err) => {
                        errors.push(("POLITICS_ENCODE_ERROR", err.to_string()));
                    }
                }
            }
        }
        for (code, err) in errors {
            session.push_rules_error(code, err);
        }
    }

    while let Some((from_seat, payload_json)) = session.pending_politics_inbound.pop_front() {
        match serde_json::from_str::<crate::modal_parity_panels::TcpPoliticsAction>(&payload_json) {
            Ok(action) => {
                modal_state.politics.apply_tcp_action(from_seat, action);
            }
            Err(err) => {
                session.push_rules_error("POLITICS_PARSE_ERROR", err.to_string());
            }
        }
    }
}

fn arena_sync_screen_state(
    session: ResMut<ArenaGuiSessionResource>,
    mut next_state: ResMut<NextState<ArenaBevyScreenState>>,
) {
    next_state.set(ArenaBevyScreenState::from(session.gui.screen));
}

/// Builds a headless Bevy `0.20.1` `App` with `MinimalPlugins`, `StatesPlugin`, and [`ArenaBevyGuiPlugin`].
pub fn build_headless_arena_app(config: ArenaGuiLaunchConfig) -> App {
    build_headless_arena_app_with_deck(config, None)
}

/// Builds a headless Bevy `0.20.1` `App`, optionally preloading an imported universal decklist.
pub fn build_headless_arena_app_with_deck(
    config: ArenaGuiLaunchConfig,
    initial_decklist: Option<(String, Option<DecklistFormat>)>,
) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        ArenaBevyGuiPlugin::new(config),
    ));
    if let Some((raw, hint)) = initial_decklist {
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .load_imported_decklist(raw, hint);
    }
    app.finish();
    app.cleanup();
    app
}

/// Launches the native 1280x720+ windowed Bevy `0.20.1` MTG Arena Commander GUI.
#[cfg(feature = "native-window")]
pub fn run_native_arena_gui(config: ArenaGuiLaunchConfig) -> Result<(), ArenaGuiError> {
    run_native_arena_gui_with_deck(config, None)
}

/// Launches the native windowed Bevy MTG Arena Commander GUI, optionally preloading an imported decklist.
#[cfg(feature = "native-window")]
pub fn run_native_arena_gui_with_deck(
    config: ArenaGuiLaunchConfig,
    initial_decklist: Option<(String, Option<DecklistFormat>)>,
) -> Result<(), ArenaGuiError> {
    run_native_arena_gui_inner(
        config,
        initial_decklist,
        None,
        ArenaNativeRenderOptions::default(),
        None,
    )
}

/// Launches the native windowed Bevy MTG Arena Commander GUI with explicit render options.
#[cfg(feature = "native-window")]
pub fn run_native_arena_gui_with_options(
    config: ArenaGuiLaunchConfig,
    initial_decklist: Option<(String, Option<DecklistFormat>)>,
    options: ArenaNativeRenderOptions,
) -> Result<(), ArenaGuiError> {
    run_native_arena_gui_inner(config, initial_decklist, None, options, None)
}

/// Launches the native windowed Bevy MTG Arena Commander GUI with explicit render options
/// and a caller-supplied startup plugin/service hook invoked before `App::run`.
#[cfg(feature = "native-window")]
pub fn run_native_arena_gui_with_options_and_setup(
    config: ArenaGuiLaunchConfig,
    initial_decklist: Option<(String, Option<DecklistFormat>)>,
    options: ArenaNativeRenderOptions,
    setup: fn(&mut App),
) -> Result<(), ArenaGuiError> {
    run_native_arena_gui_inner(config, initial_decklist, None, options, Some(setup))
}

/// Launches the native `1440x900` Bevy GUI, runs the automated GPU screenshot QA tour
/// into `output_dir`, writes `desktop_qa_report.json`, and exits cleanly.
#[cfg(feature = "native-window")]
pub fn run_native_arena_gui_visual_qa(
    config: ArenaGuiLaunchConfig,
    initial_decklist: Option<(String, Option<DecklistFormat>)>,
    output_dir: std::path::PathBuf,
) -> Result<(), ArenaGuiError> {
    run_native_arena_gui_inner(
        config,
        initial_decklist,
        Some(output_dir),
        ArenaNativeRenderOptions::default(),
        None,
    )
}

/// Resolves the workspace `assets/` root path deterministically without hardcoded
/// absolute paths, checking `BEVY_ASSET_ROOT`, `./assets`, and ancestors of the
/// current executable directory for `assets/ui/art`.
#[must_use]
pub fn resolve_assets_root_path() -> std::path::PathBuf {
    let env_root = std::env::var_os("BEVY_ASSET_ROOT").map(std::path::PathBuf::from);
    let cwd = std::env::current_dir().ok();
    let exe = std::env::current_exe().ok();
    resolve_assets_root_from_candidates(env_root.as_deref(), cwd.as_deref(), exe.as_deref())
}

/// Pure helper backing [`resolve_assets_root_path`] for deterministic unit testing.
#[must_use]
pub fn resolve_assets_root_from_candidates(
    env_root: Option<&std::path::Path>,
    cwd: Option<&std::path::Path>,
    exe: Option<&std::path::Path>,
) -> std::path::PathBuf {
    let has_ui_art = |root: &std::path::Path| root.join("ui").join("art").is_dir();

    if let Some(root) = env_root
        && !root.as_os_str().is_empty()
        && (has_ui_art(root) || root.is_dir())
    {
        return root.to_path_buf();
    }

    if let Some(dir) = cwd {
        let candidate = dir.join("assets");
        if has_ui_art(&candidate) {
            return candidate;
        }
    }

    if let Some(exe_path) = exe {
        for ancestor in exe_path.ancestors().skip(1) {
            let candidate = ancestor.join("assets");
            if has_ui_art(&candidate) {
                return candidate;
            }
        }
    }

    std::path::PathBuf::from("assets")
}

/// Launches the native `1440x900` Bevy GUI visual QA tour with explicit render options.
#[cfg(feature = "native-window")]
pub fn run_native_arena_gui_visual_qa_with_options(
    config: ArenaGuiLaunchConfig,
    initial_decklist: Option<(String, Option<DecklistFormat>)>,
    output_dir: std::path::PathBuf,
    options: ArenaNativeRenderOptions,
) -> Result<(), ArenaGuiError> {
    run_native_arena_gui_inner(config, initial_decklist, Some(output_dir), options, None)
}

/// Launches the native `1440x900` Bevy GUI visual QA tour with explicit render options
/// and a caller-supplied startup plugin/service hook invoked before `App::run`.
#[cfg(feature = "native-window")]
pub fn run_native_arena_gui_visual_qa_with_options_and_setup(
    config: ArenaGuiLaunchConfig,
    initial_decklist: Option<(String, Option<DecklistFormat>)>,
    output_dir: std::path::PathBuf,
    options: ArenaNativeRenderOptions,
    setup: fn(&mut App),
) -> Result<(), ArenaGuiError> {
    run_native_arena_gui_inner(
        config,
        initial_decklist,
        Some(output_dir),
        options,
        Some(setup),
    )
}

#[cfg(feature = "native-window")]
fn run_native_arena_gui_inner(
    config: ArenaGuiLaunchConfig,
    initial_decklist: Option<(String, Option<DecklistFormat>)>,
    visual_qa_dir: Option<std::path::PathBuf>,
    render_options: ArenaNativeRenderOptions,
    setup: Option<fn(&mut App)>,
) -> Result<(), ArenaGuiError> {
    use bevy::prelude::{DefaultPlugins, PluginGroup};
    use bevy::window::{Window, WindowPlugin};

    let resolution = if visual_qa_dir.is_some() {
        (
            crate::visual_qa::VISUAL_QA_WIDTH,
            crate::visual_qa::VISUAL_QA_HEIGHT,
        )
    } else {
        (1280, 720)
    };

    let assets_root = resolve_assets_root_path();
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(bevy::asset::AssetPlugin {
                file_path: assets_root.to_string_lossy().into_owned(),
                ..Default::default()
            })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Elysian Fields - MTG Arena Commander".to_owned(),
                    resolution: resolution.into(),
                    ..Default::default()
                }),
                ..Default::default()
            }),
    )
    .add_plugins(ArenaBevyGuiPlugin::new(config));

    if !app.is_plugin_added::<ef_bevy_renderer::VisualFidelityCoordinatorPlugin>() {
        app.add_plugins(ef_bevy_renderer::VisualFidelityCoordinatorPlugin);
    }

    if let Some(attach) = setup {
        attach(&mut app);
    }

    if render_options.solari {
        #[cfg(feature = "solari-live")]
        {
            if !app.is_plugin_added::<ef_solari_lighting::EfSolariLivePlugin>() {
                app.add_plugins(ef_solari_lighting::EfSolariLivePlugin::default());
            }
        }
        #[cfg(not(feature = "solari-live"))]
        {
            return Err(ArenaGuiError::InvalidConfig(
                "--solari requires building with `--features solari-live`".to_owned(),
            ));
        }
    }

    if render_options.meshlet {
        #[cfg(feature = "meshlet-live")]
        {
            if !app.is_plugin_added::<ef_virtual_geometry::EfVirtualGeometryMeshletPlugin>() {
                app.add_plugins(ef_virtual_geometry::EfVirtualGeometryMeshletPlugin::default());
            }
        }
        #[cfg(not(feature = "meshlet-live"))]
        {
            return Err(ArenaGuiError::InvalidConfig(
                "--meshlet requires building with `--features meshlet-live`".to_owned(),
            ));
        }
    }

    if let Some(dir) = visual_qa_dir {
        app.add_plugins(crate::visual_qa::DesktopVisualQaPlugin::new(dir));
    }

    if let Some((raw, hint)) = initial_decklist {
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .load_imported_decklist(raw, hint);
    }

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

fn scrub_ascii_diag(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii() && (0x20..=0x7E).contains(&(c as u8)) {
                c
            } else {
                '?'
            }
        })
        .collect()
}
