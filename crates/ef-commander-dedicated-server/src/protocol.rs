//! Dedicated-server `EFNT` wire messages, room lobby DTOs, and spectator-safe snapshots.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ef_commander_live_session::{
    CardView, ClientCommand, CombatView, CommanderDamageEntry, DeckId, EmoteLogEntry,
    RedactedTableSnapshot, SeatRole, SessionLogEntry, SessionPhase, StackItemView,
};
use ef_commander_tcp_net::{
    CHANNEL_CONTROL, CHANNEL_SYNC, FRAME_MAGIC, FrameHeader, HEADER_LEN, HEADER_PREFIX_LEN,
    MAX_JSON_NESTING_DEPTH, PROTOCOL_VERSION, SERVER_SEAT_ID, TcpNetError, compute_frame_checksum,
    encode_raw_frame, validate_channel_id, validate_json_nesting_depth, validate_seat_id,
};
use ef_format_ruleset_engine::{
    AnteRulesetMode, DecklistVisibility, EffectiveRuleset, ForgedVariantPolicy, FormatId,
    LobbyRulesetOverride, Rule0DiffEntry,
};
use ef_mtg_deckbuilder::DeckList;
use ef_mtg_rules::{ManaPool, Phase, PlayerId, PlayerStatus};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::ante::{AnteEscrowState, AnteSeatStatus, AnteSettlementLedger, AnteStakeItem};

/// Default maximum payload bytes per `EFNT` frame on the dedicated server (256 KiB).
///
/// Sized above the single-pod default so full `.efreplay` JSONL exports fit cleanly
/// inside a single checksummed wire frame while still bounding memory usage.
pub const DEFAULT_MAX_PAYLOAD_BYTES: usize = 256 * 1024;

/// Stable identifier for an isolated Commander room hosted by the server.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RoomId(pub String);

impl RoomId {
    /// Creates a new [`RoomId`] from any string-like value.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Returns the string slice representation of this room identifier.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Display for RoomId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Server-side priority auto-yield mode selectable per seat.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum AutoYieldMode {
    /// Manual priority passes only.
    #[default]
    None,
    /// F6: automatically pass priority until the End step begins (then clears).
    PassUntilEndStep,
    /// F2: automatically pass priority while the stack is non-empty (clears when empty).
    PassUntilStackResolves,
}

/// Parameters for creating a new isolated room on the dedicated server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateRoomRequest {
    /// Human-readable room title shown in the lobby browser.
    pub name: String,
    /// Base MTG/HSR format ruleset enforced for this room.
    pub format: FormatId,
    /// Maximum number of player seats (`2..=4`).
    pub max_seats: u8,
    /// Optional password protecting `JoinRoom`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// Whether spectators are permitted to observe this room.
    #[serde(default = "default_true")]
    pub allow_spectators: bool,
    /// Per-seat chess clock duration in seconds (`0` disables chess clocks).
    #[serde(default)]
    pub chess_clock_secs: u64,
    /// Display name for the creator (seated as seat 0 / Lobby Admin).
    pub creator_name: String,
    /// Initial starter deck blueprint for the creator.
    pub deck_id: DeckId,
    /// Optional custom decklist submitted for Rule-0 validation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub submitted_deck: Option<DeckList>,
    /// Optional deterministic RNG seed for match setup and replays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
}

const fn default_true() -> bool {
    true
}

/// Public summary of a single seat inside a room lobby snapshot.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomSeatView {
    /// Seat index (`0..4`).
    pub seat: u8,
    /// Display name of the player or bot.
    pub player_name: String,
    /// Selected live-session Commander deck blueprint.
    pub deck_id: DeckId,
    /// Optional custom deck name submitted for Rule-0 validation.
    /// Redacted (`None`) for non-owners when room `DecklistVisibility` is `closed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_deck_name: Option<String>,
    /// Whether the server host has validated this seat's deck against the effective ruleset.
    #[serde(default)]
    pub deck_validated: bool,
    /// Total card count of this seat's active deck (commander + companion + mainboard).
    #[serde(default)]
    pub deck_card_count: usize,
    /// `true` when this seat's decklist details are redacted for the recipient viewer.
    #[serde(default = "default_true")]
    pub decklist_redacted: bool,
    /// Whether this seat is controlled by an AI bot.
    pub is_bot: bool,
    /// Whether this seat currently has an active TCP connection.
    pub connected: bool,
    /// Whether this seat has marked itself ready.
    pub ready: bool,
    /// Whether this seat currently holds Lobby Admin authority.
    pub is_admin: bool,
    /// Remaining chess-clock time in milliseconds (`0` when clock disabled or expired).
    pub remaining_clock_ms: u64,
    /// Current server-side priority auto-yield setting.
    pub auto_yield: AutoYieldMode,
    /// Arena-style smart auto-pass when this seat has zero meaningful non-pass legal moves.
    #[serde(default = "default_true")]
    pub auto_pass_no_moves: bool,
}

/// Per-viewer decklist projection for a single occupied seat.
///
/// Under [`DecklistVisibility::Closed`], non-owners and spectators receive only
/// `deck_validated` and `deck_card_count`, with `custom_deck_name` and `visible_decklist`
/// omitted from serialized JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatDecklistView {
    /// Seat index (`0..4`).
    pub seat: u8,
    /// Display name of the player or bot.
    pub player_name: String,
    /// Whether the server host validated this seat's deck against the active effective ruleset.
    pub deck_validated: bool,
    /// Total card count of this seat's active deck (commander + companion + mainboard).
    pub deck_card_count: usize,
    /// Optional custom deck name (omitted for non-owners when visibility is `closed`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_deck_name: Option<String>,
    /// `true` when this seat's decklist contents are redacted for the requesting viewer.
    pub decklist_redacted: bool,
    /// Validated decklist visible to the owner, or to all peers/spectators when `open`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_decklist: Option<DeckList>,
}

/// Public summary of a spectator observing a room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpectatorView {
    /// Server-assigned spectator identifier.
    pub spectator_id: String,
    /// Spectator display name.
    pub name: String,
    /// Whether the spectator connection is active.
    pub connected: bool,
}

/// Concise room row returned in lobby browser listings (`ListRooms`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomSummary {
    /// Room identifier.
    pub room_id: RoomId,
    /// Room title.
    pub name: String,
    /// Base format ruleset.
    pub format: FormatId,
    /// Maximum seats (`2..=4`).
    pub max_seats: u8,
    /// Current number of occupied seats (humans + bots).
    pub occupied_seats: usize,
    /// Current number of connected spectators.
    pub spectator_count: usize,
    /// Current seat holding Lobby Admin authority, if any.
    pub admin_seat: Option<u8>,
    /// Current match lifecycle state label (`lobby`, `in_progress`, `game_over`).
    pub status: RoomStatus,
    /// Whether joining requires a password.
    pub has_password: bool,
    /// Whether spectators are permitted.
    pub allow_spectators: bool,
    /// Per-seat chess clock duration in seconds (`0` = disabled).
    pub chess_clock_secs: u64,
    /// Human-readable active Rule-0 override summaries.
    pub rule0_summary: Vec<String>,
    /// Deterministic FNV-1a hash of the effective ruleset.
    pub effective_ruleset_hash: u64,
    /// Number of commands recorded so far in the room's `.efreplay` buffer.
    pub replay_recorded_commands: usize,
}

/// High-level room lifecycle indicator avoiding excessive boolean flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomStatus {
    /// Pre-start lobby open for joins, swaps, bots, and Rule-0 changes.
    Lobby,
    /// Match has started and is actively in progress.
    InProgress,
    /// Match concluded with a winner or draw.
    GameOver,
}

/// Full public lobby state broadcast to all room members and spectators.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomLobbySnapshot {
    /// Room identifier.
    pub room_id: RoomId,
    /// Room title.
    pub name: String,
    /// Base format identifier.
    pub format: FormatId,
    /// Maximum seats (`2..=4`).
    pub max_seats: u8,
    /// Current lifecycle status.
    pub status: RoomStatus,
    /// Seat index holding Lobby Admin authority, if any.
    pub admin_seat: Option<u8>,
    /// Whether joining requires a password.
    pub has_password: bool,
    /// Whether spectators may join.
    pub allow_spectators: bool,
    /// Configured per-seat chess clock duration in seconds (`0` = disabled).
    pub chess_clock_secs: u64,
    /// Active deterministic seed used for match setup.
    pub seed: u64,
    /// Effective ruleset hash reflecting base format + Rule-0 overrides.
    pub effective_ruleset_hash: u64,
    /// Ordered human-readable active Rule-0 deviations.
    pub rule0_diffs: Vec<Rule0DiffEntry>,
    /// Full effective ruleset configuration propagated to every room client.
    pub effective_ruleset: EffectiveRuleset,
    /// Ordered occupied seats.
    pub seats: Vec<RoomSeatView>,
    /// Connected spectators.
    pub spectators: Vec<SpectatorView>,
}

/// Public card view visible to spectators (only used for public zones).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpectatorCardView {
    /// Backing public [`CardView`] fields.
    #[serde(flatten)]
    pub card: CardView,
}

impl From<CardView> for SpectatorCardView {
    fn from(card: CardView) -> Self {
        Self { card }
    }
}

/// Strictly redacted per-seat state visible to spectators.
///
/// Never contains hand card identities or library contents/order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpectatorSeatView {
    /// Seat identifier.
    pub player: PlayerId,
    /// Display name.
    pub display_name: String,
    /// Human or AI role.
    pub role: SeatRole,
    /// Selected deck identifier.
    pub deck_id: DeckId,
    /// Current life total.
    pub life: i32,
    /// Current poison counters.
    pub poison_counters: u32,
    /// Active or eliminated status.
    pub status: PlayerStatus,
    /// Count of hidden cards in hand (identities strictly withheld).
    pub hand_count: usize,
    /// Count of hidden cards in library (contents/order strictly withheld).
    pub library_count: usize,
    /// Count of cards in graveyard.
    pub graveyard_count: usize,
    /// Public graveyard card views.
    pub graveyard: Vec<SpectatorCardView>,
    /// Public battlefield permanents controlled by this seat.
    pub battlefield: Vec<SpectatorCardView>,
    /// Public commanders in the command zone owned by this seat.
    pub command_zone: Vec<SpectatorCardView>,
    /// Commander tax per commander object ID string.
    pub commander_tax: BTreeMap<String, u32>,
    /// Current unspent mana pool.
    pub mana_pool: ManaPool,
    /// Land drops used this turn.
    pub land_drops_used: u32,
    /// Maximum land drops allowed this turn.
    pub max_land_drops: u32,
    /// Total mulligans taken.
    pub mulligans_taken: usize,
    /// Whether this seat has kept its opening hand.
    pub has_kept_hand: bool,
    /// Remaining chess-clock time in milliseconds.
    pub remaining_clock_ms: u64,
    /// Active auto-yield mode for this seat.
    pub auto_yield: AutoYieldMode,
    /// Arena-style smart auto-pass when this seat has zero meaningful non-pass legal moves.
    #[serde(default = "default_true")]
    pub auto_pass_no_moves: bool,
}

/// Strictly redacted table snapshot delivered to spectators.
///
/// Structurally omits `viewer_hand`, `legal_actions`, and all hidden library/hand data
/// so hidden-information leaks are impossible by construction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpectatorTableSnapshot {
    /// Overall session lifecycle state.
    pub session_phase: SessionPhase,
    /// Current 1-based turn number.
    pub turn_number: u32,
    /// Current CR 500-514 phase/step.
    pub phase: Phase,
    /// Current active player.
    pub active_player: PlayerId,
    /// Current priority holder, if any.
    pub priority_player: Option<PlayerId>,
    /// Winning player when the game ends.
    pub winner: Option<PlayerId>,
    /// Public per-seat views (counts only for hands/libraries).
    pub seats: Vec<SpectatorSeatView>,
    /// LIFO stack ordered top-to-bottom.
    pub stack_top_to_bottom: Vec<StackItemView>,
    /// Public exile zone cards.
    pub exile_zone: Vec<SpectatorCardView>,
    /// Public combat declarations.
    pub combat: CombatView,
    /// Commander combat damage matrix keyed by `"<defender_id>:<commander_object_id>"`.
    pub commander_damage_matrix: BTreeMap<String, u32>,
    /// Structured commander combat damage ledger.
    pub commander_damage_entries: Vec<CommanderDamageEntry>,
    /// Public action log entries.
    pub recent_log: Vec<SessionLogEntry>,
    /// Public chat emote entries.
    pub recent_emotes: Vec<EmoteLogEntry>,
    /// Deterministic replay digest of the authoritative game state.
    pub replay_digest: u64,
    /// Effective ruleset hash for the room.
    pub effective_ruleset_hash: u64,
    /// Set of public object IDs present in this snapshot (useful for invariant checks).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub public_object_ids: BTreeSet<u64>,
}

/// Inbound client-to-server messages over `EFNT` framing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DedicatedClientMsg {
    /// Request the current lobby browser room list.
    ListRooms,
    /// Create a new isolated room; creator becomes seat 0 / Lobby Admin.
    CreateRoom(CreateRoomRequest),
    /// Join an existing room as a seated player.
    JoinRoom {
        /// Target room identifier.
        room_id: RoomId,
        /// Display name requested by the player.
        player_name: String,
        /// Optional password if the room is password-protected.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<String>,
        /// Starter deck blueprint chosen for live play.
        deck_id: DeckId,
        /// Optional custom decklist checked against Rule-0 overrides.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        submitted_deck: Option<DeckList>,
    },
    /// Join an existing room as a spectator (receives strictly redacted public snapshots).
    SpectateRoom {
        /// Target room identifier.
        room_id: RoomId,
        /// Display name for the spectator.
        spectator_name: String,
    },
    /// Reclaim a previously joined seated player slot mid-game using its reconnect token.
    ReconnectRoom {
        /// Target room identifier.
        room_id: RoomId,
        /// Previously assigned seat index.
        seat: u8,
        /// Secret reconnect token issued on create/join.
        token: String,
    },
    /// Leave the currently occupied room (seat or spectator slot).
    LeaveRoom,
    /// Toggle lobby ready state for the caller's seat.
    SetReady {
        /// Desired readiness flag.
        ready: bool,
    },
    /// Change the caller's selected deck (validated against active Rule-0 overrides).
    SelectDeck {
        /// Starter deck blueprint identifier.
        deck_id: DeckId,
        /// Optional custom decklist validated against active Rule-0 overrides.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        submitted_deck: Option<DeckList>,
    },
    /// Lobby Admin only: remove a seated player before the match starts.
    KickSeat {
        /// Seat index to kick.
        seat: u8,
    },
    /// Lobby Admin only: swap two seats before the match starts.
    SwapSeats {
        /// First seat index.
        seat_a: u8,
        /// Second seat index.
        seat_b: u8,
    },
    /// Lobby Admin only: add, configure, or clear an AI bot seat before match start.
    SetBotSeat {
        /// Target seat index (`0..max_seats`).
        seat: u8,
        /// `true` to assign a bot to `seat`, `false` to clear a bot seat.
        is_bot: bool,
        /// Optional bot display name.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        /// Optional deck blueprint override for the bot.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        deck_id: Option<DeckId>,
    },
    /// Lobby Admin only: update Rule-0 overrides, propagated to all room members.
    UpdateRule0Override {
        /// New Rule-0 override configuration.
        override_cfg: LobbyRulesetOverride,
    },
    /// Lobby Admin only: start the match for the current room.
    StartMatch,
    /// Submit an authoritative gameplay command for the caller's seat.
    SubmitCommand {
        /// Typed live-session command.
        command: ClientCommand,
    },
    /// Set server-side priority auto-yield behavior (`None`, F6, F2) for the caller's seat.
    SetAutoYield {
        /// Desired auto-yield mode.
        mode: AutoYieldMode,
    },
    /// Enable or disable Arena-style smart auto-pass when this seat has zero legal moves.
    SetAutoPassNoMoves {
        /// `true` (default) to automatically pass priority when no meaningful moves exist.
        enabled: bool,
    },
    /// Request the deterministic `.efreplay` JSONL recording for the current room.
    RequestReplay,
    /// Request per-viewer projected decklists for all occupied seats in the current room.
    RequestSeatDecklists,
    /// Opt in or opt out of unanimous ante wagering for the caller's seat.
    SetAnteConsent {
        /// Explicit opt-in consent flag (`true` to consent, `false` to withdraw).
        opted_in: bool,
    },
    /// Submit non-soulbound ante stake items and current starter-deck floor count.
    SubmitAnteStake {
        /// Proposed staked cards (soulbound starter cards are unconditionally rejected).
        cards: Vec<AnteStakeItem>,
        /// Caller's legal starter deck count (must be `>= 1`).
        legal_starter_deck_count: usize,
    },
    /// Keepalive ping carrying a caller nonce.
    Ping {
        /// Nonce echoed in `Pong`.
        nonce: u64,
    },
}

impl DedicatedClientMsg {
    /// Returns the `EFNT` logical channel for this message.
    #[must_use]
    pub const fn channel_id(&self) -> u8 {
        match self {
            Self::SubmitCommand { .. }
            | Self::SetAutoYield { .. }
            | Self::SetAutoPassNoMoves { .. } => CHANNEL_SYNC,
            Self::ListRooms
            | Self::CreateRoom(_)
            | Self::JoinRoom { .. }
            | Self::SpectateRoom { .. }
            | Self::ReconnectRoom { .. }
            | Self::LeaveRoom
            | Self::SetReady { .. }
            | Self::SelectDeck { .. }
            | Self::KickSeat { .. }
            | Self::SwapSeats { .. }
            | Self::SetBotSeat { .. }
            | Self::UpdateRule0Override { .. }
            | Self::StartMatch
            | Self::RequestReplay
            | Self::RequestSeatDecklists
            | Self::SetAnteConsent { .. }
            | Self::SubmitAnteStake { .. }
            | Self::Ping { .. } => CHANNEL_CONTROL,
        }
    }
}

/// Outbound server-to-client messages over `EFNT` framing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DedicatedServerMsg {
    /// Response to `ListRooms`.
    RoomList {
        /// All currently active rooms on the server.
        rooms: Vec<RoomSummary>,
    },
    /// Confirmation that `CreateRoom` succeeded and seated creator at seat 0.
    RoomCreated {
        /// Newly assigned room ID.
        room_id: RoomId,
        /// Assigned seat index (always `0`).
        seat: u8,
        /// Secret reconnect token for this seat.
        reconnect_token: String,
        /// Initial lobby snapshot.
        lobby: RoomLobbySnapshot,
    },
    /// Confirmation that `JoinRoom` succeeded.
    JoinedRoom {
        /// Joined room ID.
        room_id: RoomId,
        /// Assigned seat index.
        seat: u8,
        /// Secret reconnect token for this seat.
        reconnect_token: String,
        /// Updated lobby snapshot.
        lobby: RoomLobbySnapshot,
    },
    /// Confirmation that `SpectateRoom` succeeded.
    SpectatingRoom {
        /// Spectated room ID.
        room_id: RoomId,
        /// Assigned spectator identifier.
        spectator_id: String,
        /// Current lobby snapshot.
        lobby: RoomLobbySnapshot,
        /// Whether the match has already started.
        match_started: bool,
        /// Strictly redacted public snapshot when match has started.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        snapshot: Option<SpectatorTableSnapshot>,
    },
    /// Confirmation that `ReconnectRoom` succeeded with full state catchup.
    ReconnectedRoom {
        /// Reclaimed room ID.
        room_id: RoomId,
        /// Reclaimed seat index.
        seat: u8,
        /// Active secret reconnect token.
        reconnect_token: String,
        /// Current lobby snapshot.
        lobby: RoomLobbySnapshot,
        /// Whether the match is active or concluded.
        match_started: bool,
        /// Full authoritative redacted snapshot for this seat.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        snapshot: Option<RedactedTableSnapshot>,
        /// Event log entries produced while this seat was disconnected.
        missed_log: Vec<SessionLogEntry>,
        /// Current monotonic room snapshot sequence.
        last_seq: u64,
    },
    /// Confirmation that `LeaveRoom` completed.
    LeftRoom {
        /// Room left by the client.
        room_id: RoomId,
    },
    /// Broadcast whenever lobby membership, seats, bots, readiness, or Rule-0 changes.
    LobbyUpdated {
        /// Updated lobby snapshot.
        lobby: RoomLobbySnapshot,
    },
    /// Explicit Rule-0 propagation event emitted to every room member and spectator.
    Rule0Updated {
        /// Room whose Rule-0 configuration changed.
        room_id: RoomId,
        /// Deterministic hash of the new effective ruleset.
        effective_ruleset_hash: u64,
        /// Human-readable active Rule-0 deviations.
        rule0_diffs: Vec<Rule0DiffEntry>,
        /// Full effective ruleset configuration.
        effective_ruleset: EffectiveRuleset,
    },
    /// Per-seat match start notification.
    MatchStarted {
        /// Room identifier.
        room_id: RoomId,
        /// Recipient seat index.
        seat: u8,
        /// Monotonic room sequence number.
        seq: u64,
        /// Strictly per-seat redacted initial snapshot.
        snapshot: RedactedTableSnapshot,
    },
    /// Spectator match start notification (zero hidden info).
    SpectatorMatchStarted {
        /// Room identifier.
        room_id: RoomId,
        /// Monotonic room sequence number.
        seq: u64,
        /// Strictly redacted public initial snapshot.
        snapshot: SpectatorTableSnapshot,
    },
    /// Updated authoritative snapshot for a seated player.
    PlayerSnapshot {
        /// Room identifier.
        room_id: RoomId,
        /// Monotonic room sequence number.
        seq: u64,
        /// Strictly per-seat redacted table snapshot.
        snapshot: RedactedTableSnapshot,
        /// Remaining chess-clock time `(seat, ms)` for every seat.
        clocks_ms: Vec<(u8, u64)>,
        /// Active auto-yield mode `(seat, mode)` for every seat.
        auto_yields: Vec<(u8, AutoYieldMode)>,
        /// Per-seat smart auto-pass-when-no-legal-moves setting `(seat, enabled)`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        auto_pass_no_moves: Vec<(u8, bool)>,
    },
    /// Updated public snapshot for a spectator (never contains hidden hand/library data).
    SpectatorSnapshot {
        /// Room identifier.
        room_id: RoomId,
        /// Monotonic room sequence number.
        seq: u64,
        /// Strictly redacted public snapshot.
        snapshot: SpectatorTableSnapshot,
        /// Remaining chess-clock time `(seat, ms)` for every seat.
        clocks_ms: Vec<(u8, u64)>,
        /// Active auto-yield mode `(seat, mode)` for every seat.
        auto_yields: Vec<(u8, AutoYieldMode)>,
        /// Per-seat smart auto-pass-when-no-legal-moves setting `(seat, enabled)`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        auto_pass_no_moves: Vec<(u8, bool)>,
    },
    /// Authoritative rejection of a gameplay command.
    CommandRejected {
        /// Human-readable explanation.
        reason: String,
    },
    /// Rejection of a privileged admin action (including non-admin attempts).
    AdminActionRejected {
        /// Human-readable explanation.
        reason: String,
    },
    /// Sent to a seated client when Lobby Admin swaps its seat index pre-start.
    SeatChanged {
        /// Room identifier.
        room_id: RoomId,
        /// Newly assigned seat index.
        seat: u8,
    },
    /// Sent to a player immediately after the Lobby Admin kicks them.
    Kicked {
        /// Room from which the player was removed.
        room_id: RoomId,
        /// Reason for removal.
        reason: String,
    },
    /// Broadcast when a seated player disconnects.
    PeerDisconnected {
        /// Room identifier.
        room_id: RoomId,
        /// Disconnected seat index.
        seat: u8,
    },
    /// Broadcast when a disconnected seated player reconnects.
    PeerReconnected {
        /// Room identifier.
        room_id: RoomId,
        /// Reconnected seat index.
        seat: u8,
    },
    /// Broadcast when a human seat's chess clock expires (triggers auto-concede).
    SeatClockExpired {
        /// Room identifier.
        room_id: RoomId,
        /// Timed-out seat index.
        seat: u8,
    },
    /// Notification emitted when the server automatically passes priority due to F6/F2 yield.
    AutoYieldApplied {
        /// Room identifier.
        room_id: RoomId,
        /// Yielding seat index.
        seat: u8,
        /// Auto-yield mode applied.
        mode: AutoYieldMode,
        /// Number of priority passes executed.
        passes: usize,
    },
    /// Notification emitted when the server smartly auto-passes a seat with zero legal moves.
    AutoPassNoMovesApplied {
        /// Room identifier.
        room_id: RoomId,
        /// Auto-passing seat index.
        seat: u8,
        /// Number of priority passes executed.
        passes: usize,
    },
    /// Exported `.efreplay` JSONL transcript for the room.
    ReplayExport {
        /// Room identifier.
        room_id: RoomId,
        /// Complete newline-delimited JSON transcript.
        jsonl: String,
        /// Total command records included between header and footer.
        record_count: usize,
        /// Final authoritative FNV-1a replay digest.
        final_digest: u64,
    },
    /// Per-viewer projected decklist response to `RequestSeatDecklists`.
    SeatDecklists {
        /// Active room decklist visibility policy.
        visibility: DecklistVisibility,
        /// Per-seat decklist views redacted for the requesting viewer.
        entries: Vec<SeatDecklistView>,
    },
    /// Broadcast whenever ante consent, stakes, escrow state, or settlement updates.
    AnteStatusUpdated {
        /// Room identifier.
        room_id: RoomId,
        /// Active room ante mode (`disabled` by default).
        ante_mode: AnteRulesetMode,
        /// Active forged variant legality policy (`tournament_normalized` by default).
        forged_variant_policy: ForgedVariantPolicy,
        /// Current escrow lifecycle state.
        escrow_state: AnteEscrowState,
        /// Per-seat consent and format-normalized stake summary (zero unplayed decklist leakage).
        seats: Vec<AnteSeatStatus>,
        /// Single-shot atomic settlement ledger, emitted once on match completion.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        settlement_ledger: Option<AnteSettlementLedger>,
    },
    /// Keepalive echo matching a client `Ping`.
    Pong {
        /// Echoed nonce.
        nonce: u64,
    },
    /// Fatal or request-level error notification.
    Error {
        /// Human-readable error detail.
        message: String,
    },
    /// Broadcast during graceful server shutdown.
    ServerShuttingDown,
}

impl DedicatedServerMsg {
    /// Returns the `EFNT` logical channel for this message.
    #[must_use]
    pub const fn channel_id(&self) -> u8 {
        match self {
            Self::MatchStarted { .. }
            | Self::SpectatorMatchStarted { .. }
            | Self::PlayerSnapshot { .. }
            | Self::SpectatorSnapshot { .. }
            | Self::AutoYieldApplied { .. }
            | Self::AutoPassNoMovesApplied { .. } => CHANNEL_SYNC,
            Self::RoomList { .. }
            | Self::RoomCreated { .. }
            | Self::JoinedRoom { .. }
            | Self::SpectatingRoom { .. }
            | Self::ReconnectedRoom { .. }
            | Self::LeftRoom { .. }
            | Self::LobbyUpdated { .. }
            | Self::Rule0Updated { .. }
            | Self::CommandRejected { .. }
            | Self::AdminActionRejected { .. }
            | Self::SeatChanged { .. }
            | Self::Kicked { .. }
            | Self::PeerDisconnected { .. }
            | Self::PeerReconnected { .. }
            | Self::SeatClockExpired { .. }
            | Self::ReplayExport { .. }
            | Self::SeatDecklists { .. }
            | Self::AnteStatusUpdated { .. }
            | Self::Pong { .. }
            | Self::Error { .. }
            | Self::ServerShuttingDown => CHANNEL_CONTROL,
        }
    }
}

/// Decoded `EFNT` frame carrying a typed dedicated-server payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedDedicatedFrame<T> {
    /// Validated 36-byte `EFNT` header.
    pub header: FrameHeader,
    /// Deserialized JSON message payload.
    pub message: T,
}

/// Encodes a [`DedicatedClientMsg`] inside a checksummed `EFNT` wire frame.
pub fn encode_client_frame(
    seat_id: u8,
    seq: u64,
    ack: u64,
    msg: &DedicatedClientMsg,
    max_payload_bytes: usize,
) -> Result<Vec<u8>, TcpNetError> {
    let payload = serde_json::to_vec(msg)?;
    encode_raw_frame(
        seat_id,
        msg.channel_id(),
        seq,
        ack,
        &payload,
        max_payload_bytes,
    )
}

/// Encodes a [`DedicatedServerMsg`] inside a checksummed `EFNT` wire frame.
pub fn encode_server_frame(
    seq: u64,
    ack: u64,
    msg: &DedicatedServerMsg,
    max_payload_bytes: usize,
) -> Result<Vec<u8>, TcpNetError> {
    let payload = serde_json::to_vec(msg)?;
    encode_raw_frame(
        SERVER_SEAT_ID,
        msg.channel_id(),
        seq,
        ack,
        &payload,
        max_payload_bytes,
    )
}

/// Decodes a complete [`DedicatedClientMsg`] `EFNT` frame from `bytes`.
pub fn decode_client_frame(
    bytes: &[u8],
    max_payload_bytes: usize,
) -> Result<DecodedDedicatedFrame<DedicatedClientMsg>, TcpNetError> {
    let mut buf = bytes.to_vec();
    try_pop_client_frame(&mut buf, max_payload_bytes)?.ok_or(TcpNetError::TruncatedPayload {
        expected: 0,
        actual: 0,
    })
}

/// Decodes a complete [`DedicatedServerMsg`] `EFNT` frame from `bytes`.
pub fn decode_server_frame(
    bytes: &[u8],
    max_payload_bytes: usize,
) -> Result<DecodedDedicatedFrame<DedicatedServerMsg>, TcpNetError> {
    let mut buf = bytes.to_vec();
    try_pop_server_frame(&mut buf, max_payload_bytes)?.ok_or(TcpNetError::TruncatedPayload {
        expected: 0,
        actual: 0,
    })
}

/// Attempts to pop and validate the next [`DedicatedClientMsg`] `EFNT` frame from `buf`.
pub fn try_pop_client_frame(
    buf: &mut Vec<u8>,
    max_payload_bytes: usize,
) -> Result<Option<DecodedDedicatedFrame<DedicatedClientMsg>>, TcpNetError> {
    let Some(frame) = try_pop_typed_frame::<DedicatedClientMsg>(buf, max_payload_bytes)? else {
        return Ok(None);
    };
    let expected = frame.message.channel_id();
    if frame.header.channel_id != expected {
        return Err(TcpNetError::ChannelMismatch {
            expected,
            got: frame.header.channel_id,
        });
    }
    Ok(Some(frame))
}

/// Attempts to pop and validate the next [`DedicatedServerMsg`] `EFNT` frame from `buf`.
pub fn try_pop_server_frame(
    buf: &mut Vec<u8>,
    max_payload_bytes: usize,
) -> Result<Option<DecodedDedicatedFrame<DedicatedServerMsg>>, TcpNetError> {
    let Some(frame) = try_pop_typed_frame::<DedicatedServerMsg>(buf, max_payload_bytes)? else {
        return Ok(None);
    };
    let expected = frame.message.channel_id();
    if frame.header.channel_id != expected {
        return Err(TcpNetError::ChannelMismatch {
            expected,
            got: frame.header.channel_id,
        });
    }
    Ok(Some(frame))
}

/// Reuses `ef-commander-tcp-net`'s exact `EFNT` header validation and FNV-1a checksum logic.
fn try_pop_typed_frame<T: DeserializeOwned>(
    buf: &mut Vec<u8>,
    max_payload_bytes: usize,
) -> Result<Option<DecodedDedicatedFrame<T>>, TcpNetError> {
    if buf.len() >= 4 {
        let mut magic = [0u8; 4];
        magic.copy_from_slice(&buf[0..4]);
        if magic != FRAME_MAGIC {
            return Err(TcpNetError::BadMagic { got: magic });
        }
    }
    if buf.len() >= 6 {
        let version = u16::from_le_bytes([buf[4], buf[5]]);
        if version != PROTOCOL_VERSION {
            return Err(TcpNetError::UnsupportedVersion {
                expected: PROTOCOL_VERSION,
                got: version,
            });
        }
    }
    if buf.len() >= 7 {
        validate_seat_id(buf[6])?;
    }
    if buf.len() >= 8 {
        validate_channel_id(buf[7])?;
    }
    if buf.len() >= HEADER_PREFIX_LEN {
        let declared_len = u32::from_le_bytes([buf[24], buf[25], buf[26], buf[27]]) as usize;
        if declared_len > max_payload_bytes {
            return Err(TcpNetError::PayloadTooLarge {
                actual: declared_len,
                max: max_payload_bytes,
            });
        }
    }
    if buf.len() < HEADER_LEN {
        return Ok(None);
    }

    let header = FrameHeader::from_bytes(&buf[..HEADER_LEN], max_payload_bytes)?;
    let total_len = HEADER_LEN.checked_add(header.payload_len as usize).ok_or(
        TcpNetError::PayloadTooLarge {
            actual: header.payload_len as usize,
            max: max_payload_bytes,
        },
    )?;
    if buf.len() < total_len {
        return Ok(None);
    }

    let payload = &buf[HEADER_LEN..total_len];
    let computed = compute_frame_checksum(&header, payload);
    if computed != header.checksum {
        return Err(TcpNetError::ChecksumMismatch {
            expected: header.checksum,
            actual: computed,
        });
    }
    validate_json_nesting_depth(payload, MAX_JSON_NESTING_DEPTH)?;
    let message: T = serde_json::from_slice(payload)?;
    buf.drain(..total_len);
    Ok(Some(DecodedDedicatedFrame { header, message }))
}
