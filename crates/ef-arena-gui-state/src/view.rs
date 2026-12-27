//! Typed serde-serializable view projection structs consumed by a Bevy GUI frontend.
//!
//! These structs decouple the pure-Rust ViewModel from networking and rules crates so a
//! live frontend can map redacted per-seat snapshots directly into [`GuiTableView`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Top-level screen displayed by the Arena-style Commander client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ArenaScreen {
    /// Entry screen offering solo play vs bots, hosting a pod, or joining a remote pod.
    #[default]
    MainMenu,
    /// Four-seat multiplayer waiting room with ready state, deck picker, and bot seats.
    MultiplayerLobby,
    /// Pre-game London Mulligan modal with free-first Commander mulligan indicator.
    MulliganModal,
    /// Active 4-player Commander tabletop view.
    LiveTabletop,
    /// Post-match standings and rematch / return-to-menu actions.
    MatchSummary,
    /// Full MTG Arena-style decklist builder accessible from Main Menu and Lobby.
    Deckbuilder,
}

/// Built-in Commander deck choice displayed in the menu, lobby, and join form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckChoice {
    /// Stable deck identifier passed in network intents.
    pub id: String,
    /// Player-facing deck title.
    pub name: String,
    /// Signature Commander name shown on the deck card.
    pub commander_name: String,
    /// Compact WUBRG color identity code.
    pub color_identity: String,
    /// Short strategic archetype blurb.
    pub archetype: String,
}

/// Returns the four canonical built-in Commander decks offered by the lobby picker.
#[must_use]
pub fn default_decks() -> Vec<DeckChoice> {
    vec![
        DeckChoice {
            id: "astral-express".to_string(),
            name: "Astral Express Voyagers".to_string(),
            commander_name: "Himeko, Starlight Navigator".to_string(),
            color_identity: "URW".to_string(),
            archetype: "Artifacts & Blink Tempo".to_string(),
        },
        DeckChoice {
            id: "belobog-bastion".to_string(),
            name: "Belobog Bastion".to_string(),
            commander_name: "Gepard, Eternal Wall".to_string(),
            color_identity: "WU".to_string(),
            archetype: "Shields, Control & Flyers".to_string(),
        },
        DeckChoice {
            id: "xianzhou-vanguard".to_string(),
            name: "Xianzhou Vanguard".to_string(),
            commander_name: "Jing Yuan, Lightning Lord".to_string(),
            color_identity: "WRG".to_string(),
            archetype: "Tokens & Go-Wide Combat".to_string(),
        },
        DeckChoice {
            id: "penacony-velvet".to_string(),
            name: "Penacony Velvet Court".to_string(),
            commander_name: "Black Swan, Memory Weaver".to_string(),
            color_identity: "UBR".to_string(),
            archetype: "Graveyard, Spells & Politics".to_string(),
        },
    ]
}

/// Occupancy classification for a lobby seat (`0..=3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SeatKind {
    /// Open seat available for a human or bot.
    #[default]
    Empty,
    /// Seat controlled by a human player.
    Human,
    /// Seat driven by a local/server AI bot.
    Bot,
}

/// Status flags for a single lobby seat packed as an enum to keep struct booleans minimal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum LobbySeatStatus {
    /// Seat is open and waiting for a participant.
    #[default]
    Open,
    /// Participant is seated but has not toggled ready yet.
    NotReady,
    /// Participant is seated and ready to start.
    Ready,
    /// Remote human participant is temporarily disconnected.
    Disconnected,
}

/// View projection of one seat in the 4-player multiplayer lobby.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbySeatView {
    /// Seat index (`0..=3`).
    pub seat: u8,
    /// Empty, human, or bot occupant.
    pub kind: SeatKind,
    /// Display name for the seat.
    pub player_name: String,
    /// Selected deck ID matching [`default_decks`].
    pub deck_id: String,
    /// Readiness / connection status.
    pub status: LobbySeatStatus,
    /// True if this seat owns host controls (`Start Match`, bot management).
    pub is_host: bool,
}

impl LobbySeatView {
    /// Constructs an empty open lobby seat.
    #[must_use]
    pub fn empty(seat: u8) -> Self {
        Self {
            seat,
            kind: SeatKind::Empty,
            player_name: format!("Open Seat {}", seat + 1),
            deck_id: String::new(),
            status: LobbySeatStatus::Open,
            is_host: false,
        }
    }

    /// Returns true if the seat is occupied by a human or bot.
    #[must_use]
    pub const fn is_occupied(&self) -> bool {
        !matches!(self.kind, SeatKind::Empty)
    }

    /// Returns true if the seat is ready (bots are considered ready automatically).
    #[must_use]
    pub const fn is_ready(&self) -> bool {
        matches!(self.status, LobbySeatStatus::Ready)
    }
}

/// View projection for the multiplayer waiting room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbyView {
    /// Host TCP/endpoint address displayed for sharing.
    pub room_address: String,
    /// Short room/pod code.
    pub pod_code: String,
    /// Local player's assigned seat index.
    pub local_seat: u8,
    /// Authoritative host seat index.
    pub host_seat: u8,
    /// Rule-0 bracket label (e.g. `"Exhibition"`, `"Core"`, `"Upgraded"`).
    pub rule_zero_bracket: String,
    /// Ordered seats `0..=3`.
    pub seats: Vec<LobbySeatView>,
}

impl Default for LobbyView {
    fn default() -> Self {
        let seats = (0_u8..4).map(LobbySeatView::empty).collect();
        Self {
            room_address: "127.0.0.1:47700".to_string(),
            pod_code: "POD-0000".to_string(),
            local_seat: 0,
            host_seat: 0,
            rule_zero_bracket: "Core".to_string(),
            seats,
        }
    }
}

impl LobbyView {
    /// Counts occupied seats (human + bot).
    #[must_use]
    pub fn occupied_count(&self) -> usize {
        self.seats.iter().filter(|s| s.is_occupied()).count()
    }

    /// Returns true if the local seat currently holds host privileges.
    #[must_use]
    pub fn local_is_host(&self) -> bool {
        self.local_seat == self.host_seat
    }

    /// Returns true if all occupied seats are ready and at least 2 players are seated.
    #[must_use]
    pub fn can_start_match(&self) -> bool {
        self.local_is_host()
            && self.occupied_count() >= 2
            && self
                .seats
                .iter()
                .filter(|s| s.is_occupied())
                .all(LobbySeatView::is_ready)
    }
}

/// Logical game zone a visible card belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CardZone {
    /// Hidden draw pile (only count exposed for opponents).
    Library,
    /// Player hand (identities exposed only to the owner).
    Hand,
    /// Public battlefield permanent.
    #[default]
    Battlefield,
    /// Public graveyard.
    Graveyard,
    /// Exile zone.
    Exile,
    /// Commander starting/return zone.
    CommandZone,
    /// Active LIFO spell/ability stack.
    Stack,
}

/// Highlight glow / legality state rendered on a card frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum LegalityStatus {
    /// No legal interaction available right now.
    #[default]
    NotPlayable,
    /// Card can be played directly (e.g. land drop or free spell).
    Playable,
    /// Card can be cast using available mana / auto-tapper.
    PlayableWithMana,
    /// Commander can be cast from the Command Zone including commander tax.
    CommanderCastable,
    /// Permanent or card is a legal target for the active targeting prompt.
    ValidTarget,
    /// Creature can legally be declared as an attacker.
    LegalAttacker,
    /// Creature can legally be declared as a blocker.
    LegalBlocker,
}

/// Visual icon badges shown on battlefield permanents and inspector headers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardBadgeKind {
    /// Card is a Commander.
    Commander,
    /// Card represents a stacked token cluster.
    TokenCluster,
    /// Card carries one or more counters.
    Counter,
    /// Creature has summoning sickness.
    SummoningSickness,
    /// Flying keyword badge.
    Flying,
    /// First strike keyword badge.
    FirstStrike,
    /// Deathtouch keyword badge.
    Deathtouch,
    /// Lifelink keyword badge.
    Lifelink,
    /// Vigilance keyword badge.
    Vigilance,
    /// Trample keyword badge.
    Trample,
    /// Haste keyword badge.
    Haste,
    /// Hexproof keyword badge.
    Hexproof,
    /// Indestructible keyword badge.
    Indestructible,
    /// Permanent is tapped.
    Tapped,
    /// Creature is currently declared attacking.
    Attacking,
    /// Creature is currently declared blocking.
    Blocking,
}

/// High-level card classification flags packed into a single enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CardKindFlag {
    /// Standard non-land, non-commander, non-token card.
    #[default]
    Standard,
    /// Land permanent (participates in auto-tapper previews).
    Land,
    /// Commander card (displays tax badge in Command Zone and battlefield).
    Commander,
    /// Token permanent (may belong to a collapsible stack cluster).
    Token,
}

/// Clean GUI-ready projection of a single visible card or permanent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuiCardView {
    /// Stable object ID from the authoritative match state.
    pub object_id: u64,
    /// Card face name.
    pub name: String,
    /// Mana cost string (e.g. `"{2}{W}{U}"`).
    pub mana_cost: String,
    /// Numeric mana value.
    pub mana_value: u8,
    /// Full type line.
    pub type_line: String,
    /// Rules / oracle text for the Card Inspector panel.
    pub oracle_text: String,
    /// Current power (after continuous effects), if creature/vehicle.
    pub power: Option<i32>,
    /// Current toughness (after continuous effects), if creature/vehicle.
    pub toughness: Option<i32>,
    /// Controlling seat index.
    pub controller_seat: u8,
    /// Owner seat index.
    pub owner_seat: u8,
    /// Current zone.
    pub zone: CardZone,
    /// Highlight/legality glow state.
    pub legality: LegalityStatus,
    /// True if tapped on the battlefield.
    pub tapped: bool,
    /// Land / Commander / Token classification.
    pub kind_flag: CardKindFlag,
    /// Stack multiplicity (`1` for ordinary cards, up to `1_024+` for token badges).
    pub token_count: u32,
    /// Current commander tax mana surcharge (`+2` per previous cast).
    pub commander_tax: u32,
    /// Counter buckets (`"+1/+1" => 2`, `"Shield" => 1`).
    pub counters: BTreeMap<String, i32>,
    /// Ordered icon badges on the card frame.
    pub badges: Vec<CardBadgeKind>,
    /// Relative asset lookup key for art frames.
    pub art_key: String,
    /// Color identity tint key (`"W"`, `"UBR"`, `"C"`, etc.).
    pub color_identity: String,
}

impl GuiCardView {
    /// Returns true if the card should display a playable glow outline in the hand fan or command zone.
    #[must_use]
    pub const fn is_glow_playable(&self) -> bool {
        matches!(
            self.legality,
            LegalityStatus::Playable
                | LegalityStatus::PlayableWithMana
                | LegalityStatus::CommanderCastable
        )
    }

    /// Returns true if this card is an untapped land available to the auto-tapper preview.
    #[must_use]
    pub const fn is_untapped_land(&self) -> bool {
        matches!(self.kind_flag, CardKindFlag::Land)
            && matches!(self.zone, CardZone::Battlefield)
            && !self.tapped
    }

    /// Formatted Command Zone cast badge label including current commander tax surcharge.
    #[must_use]
    pub fn commander_cast_badge_label(&self) -> String {
        if self.commander_tax == 0 {
            format!("Cast {} ({})", self.name, self.mana_cost)
        } else {
            format!(
                "Cast {} ({} +{} Tax)",
                self.name, self.mana_cost, self.commander_tax
            )
        }
    }
}

/// One entry in the floating LIFO Stack viewer (index `0` is top-of-stack).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackItemView {
    /// Unique stack entry ID.
    pub stack_id: u64,
    /// Source card/permanent object ID.
    pub source_object_id: u64,
    /// Short display title.
    pub label: String,
    /// Controlling seat index.
    pub controller_seat: u8,
    /// Human-readable kind (`"Spell"`, `"Triggered"`, `"Activated"`).
    pub kind_label: String,
    /// Display names of chosen targets.
    pub target_labels: Vec<String>,
    /// Mana cost string (empty for abilities).
    pub mana_cost: String,
    /// Short oracle preview text.
    pub oracle_preview: String,
    /// True for triggered/activated abilities rather than spells.
    pub is_ability: bool,
}

/// Clickable turn-phase stops displayed in the Arena phase stop bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PhaseStop {
    /// Upkeep step stop.
    Upkeep,
    /// Draw step stop.
    Draw,
    /// Precombat Main Phase stop.
    Main1,
    /// Beginning of Combat step stop.
    Combat,
    /// Declare Attackers step stop.
    Attackers,
    /// Declare Blockers step stop.
    Blockers,
    /// Combat Damage step stop.
    Damage,
    /// Postcombat Main Phase stop.
    Main2,
    /// End step stop.
    End,
}

impl PhaseStop {
    /// Complete ordered list of the 9 phase stops on the Arena stop bar.
    pub const ALL: [Self; 9] = [
        Self::Upkeep,
        Self::Draw,
        Self::Main1,
        Self::Combat,
        Self::Attackers,
        Self::Blockers,
        Self::Damage,
        Self::Main2,
        Self::End,
    ];

    /// Compact abbreviation rendered inside the phase stop pill.
    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Upkeep => "UPK",
            Self::Draw => "DRW",
            Self::Main1 => "M1",
            Self::Combat => "CMB",
            Self::Attackers => "ATK",
            Self::Blockers => "BLK",
            Self::Damage => "DMG",
            Self::Main2 => "M2",
            Self::End => "END",
        }
    }

    /// Full readable phase name for tooltips and accessibility labels.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Upkeep => "Upkeep",
            Self::Draw => "Draw",
            Self::Main1 => "Main 1",
            Self::Combat => "Combat",
            Self::Attackers => "Declare Attackers",
            Self::Blockers => "Declare Blockers",
            Self::Damage => "Combat Damage",
            Self::Main2 => "Main 2",
            Self::End => "End Step",
        }
    }
}

/// Active combat assignment sub-mode during the Combat Phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CombatStepMode {
    /// Outside combat declaration steps.
    #[default]
    None,
    /// Local player is declaring attackers to defending opponent seats.
    DeclareAttackers,
    /// Local player is declaring blockers against incoming attackers.
    DeclareBlockers,
    /// Combat damage is resolving / previewing.
    CombatDamage,
}

/// Turn/elimination status for a player pod panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SeatTurnState {
    /// Waiting without priority.
    #[default]
    Idle,
    /// Seat is the active turn player.
    Active,
    /// Seat currently holds priority.
    HasPriority,
    /// Seat is both active turn player and holds priority.
    ActiveWithPriority,
    /// Seat has been eliminated or conceded.
    Eliminated,
}

impl SeatTurnState {
    /// Returns true if the seat is eliminated.
    #[must_use]
    pub const fn is_eliminated(self) -> bool {
        matches!(self, Self::Eliminated)
    }

    /// Returns true if the seat currently holds priority.
    #[must_use]
    pub const fn has_priority(self) -> bool {
        matches!(self, Self::HasPriority | Self::ActiveWithPriority)
    }

    /// Returns true if the seat is the active turn player.
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Active | Self::ActiveWithPriority)
    }
}

/// Redacted opponent panel displayed across the top/sides of the 4-player tabletop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpponentPanelView {
    /// Seat index (`0..=3`).
    pub seat: u8,
    /// Player display name.
    pub player_name: String,
    /// Selected deck display name.
    pub deck_name: String,
    /// Current life total.
    pub life: i32,
    /// Current poison counters.
    pub poison: u8,
    /// Current commander tax surcharge.
    pub commander_tax: u32,
    /// Commander damage taken indexed by attacking seat (`seat -> damage`).
    pub commander_damage_taken: BTreeMap<u8, u16>,
    /// Hidden hand count only (zero card identity leaks).
    pub hand_count: u32,
    /// Remaining library card count.
    pub library_count: u32,
    /// Public graveyard card count.
    pub graveyard_count: u32,
    /// Public exile card count.
    pub exile_count: u32,
    /// Public battlefield permanents.
    pub battlefield: Vec<GuiCardView>,
    /// Commander cards visible in the Command Zone.
    pub commanders: Vec<GuiCardView>,
    /// Active / priority / eliminated status.
    pub turn_state: SeatTurnState,
}

/// Local player view including private fanned hand and Command Zone badge metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalPlayerView {
    /// Local seat index (`0..=3`).
    pub seat: u8,
    /// Local player display name.
    pub player_name: String,
    /// Local deck display name.
    pub deck_name: String,
    /// Current life total.
    pub life: i32,
    /// Current poison counters.
    pub poison: u8,
    /// Current commander tax surcharge.
    pub commander_tax: u32,
    /// Commander damage taken indexed by attacking seat (`seat -> damage`).
    pub commander_damage_taken: BTreeMap<u8, u16>,
    /// Human-readable mana pool string (e.g. `"{W}{U}{2}"`).
    pub mana_pool_summary: String,
    /// Total floating + auto-tappable mana available.
    pub available_mana: u32,
    /// Remaining land drops this turn.
    pub land_drops_remaining: u8,
    /// Remaining library count.
    pub library_count: u32,
    /// Graveyard count.
    pub graveyard_count: u32,
    /// Exile count.
    pub exile_count: u32,
    /// Private fanned hand ordered left-to-right.
    pub hand: Vec<GuiCardView>,
    /// Local battlefield permanents including tapped/untapped lands.
    pub battlefield: Vec<GuiCardView>,
    /// Commander cards in the Command Zone.
    pub commanders: Vec<GuiCardView>,
    /// Public preview of graveyard cards.
    pub graveyard_preview: Vec<GuiCardView>,
    /// Public preview of exiled cards.
    pub exile_preview: Vec<GuiCardView>,
    /// Active / priority / eliminated status.
    pub turn_state: SeatTurnState,
}

/// Grouped token stack badge supporting clean collapse/expansion of 1,024+ tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenClusterView {
    /// Stable cluster identifier.
    pub cluster_id: String,
    /// Token display name (e.g. `"Soldier Token"`).
    pub name: String,
    /// Controlling seat index.
    pub controller_seat: u8,
    /// Total tokens represented by this badge (e.g. `1_024`).
    pub count: u32,
    /// Base power of each token in the stack.
    pub power: i32,
    /// Base toughness of each token in the stack.
    pub toughness: i32,
    /// Count of tapped tokens in this stack.
    pub tapped_count: u32,
    /// Representative object IDs from the authoritative state.
    pub sample_object_ids: Vec<u64>,
    /// Color identity hint for badge frame tinting.
    pub color_identity: String,
}

/// Complete redacted tabletop snapshot projected into the Arena GUI ViewModel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuiTableView {
    /// Current turn number (`1`-indexed).
    pub turn_number: u32,
    /// Seat whose turn it is.
    pub active_seat: u8,
    /// Seat currently holding priority.
    pub priority_seat: u8,
    /// Current phase displayed on the phase stop bar.
    pub current_phase: PhaseStop,
    /// Combat sub-step mode for primary action labeling.
    pub combat_mode: CombatStepMode,
    /// Local seat panel including private hand.
    pub local_player: LocalPlayerView,
    /// Up to 3 redacted opponent pod panels.
    pub opponents: Vec<OpponentPanelView>,
    /// Floating LIFO stack viewer entries (`index 0` is top of stack).
    pub stack: Vec<StackItemView>,
    /// Grouped token stack badges (supports `1_024+` token expansion).
    pub token_clusters: Vec<TokenClusterView>,
    /// Object IDs that may legally be declared as attackers right now.
    pub legal_attacker_ids: Vec<u64>,
    /// Object IDs that may legally be declared as blockers right now.
    pub legal_blocker_ids: Vec<u64>,
    /// Object IDs that may legally be selected as targets.
    pub legal_target_ids: Vec<u64>,
    /// Object IDs currently previewed by the server/engine auto-tapper.
    pub auto_tap_preview_ids: Vec<u64>,
    /// Recent rules action log entries emitted by the authoritative server.
    pub action_log_entries: Vec<String>,
    /// Winning seat index when the match concludes.
    pub winner_seat: Option<u8>,
}

impl GuiTableView {
    /// Returns the total token count represented across all grouped clusters.
    #[must_use]
    pub fn total_token_count(&self) -> u32 {
        self.token_clusters
            .iter()
            .fold(0_u32, |acc, c| acc.saturating_add(c.count))
    }

    /// Looks up any visible card by `object_id` across local hand, battlefield, command zone,
    /// graveyard/exile previews, and opponent public zones.
    #[must_use]
    pub fn find_card(&self, object_id: u64) -> Option<&GuiCardView> {
        self.local_player
            .hand
            .iter()
            .chain(&self.local_player.battlefield)
            .chain(&self.local_player.commanders)
            .chain(&self.local_player.graveyard_preview)
            .chain(&self.local_player.exile_preview)
            .chain(
                self.opponents
                    .iter()
                    .flat_map(|opp| opp.battlefield.iter().chain(&opp.commanders)),
            )
            .find(|card| card.object_id == object_id)
    }

    /// Builds Command Zone cast badge labels for the local player's commander(s).
    #[must_use]
    pub fn local_commander_badges(&self) -> Vec<String> {
        self.local_player
            .commanders
            .iter()
            .map(GuiCardView::commander_cast_badge_label)
            .collect()
    }
}

/// View projection for the pre-game London Mulligan modal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MulliganView {
    /// Current 7-card preview hand.
    pub hand: Vec<GuiCardView>,
    /// Number of mulligans taken so far.
    pub mulligan_count: u32,
    /// True if the free first Commander mulligan has not been consumed yet.
    pub free_first_mulligan_available: bool,
    /// Exact number of cards the player must place on the bottom before keeping.
    pub bottom_required: u32,
    /// Object IDs currently marked to be placed on the bottom of the library.
    pub selected_bottom_ids: Vec<u64>,
}

impl Default for MulliganView {
    fn default() -> Self {
        Self {
            hand: Vec::new(),
            mulligan_count: 0,
            free_first_mulligan_available: true,
            bottom_required: 0,
            selected_bottom_ids: Vec::new(),
        }
    }
}

impl MulliganView {
    /// Returns true when the exact required distinct bottom-N selection is complete and valid.
    #[must_use]
    pub fn can_confirm_keep(&self) -> bool {
        if self.selected_bottom_ids.len() != self.bottom_required as usize {
            return false;
        }
        for (i, id) in self.selected_bottom_ids.iter().enumerate() {
            if !self.hand.iter().any(|card| card.object_id == *id) {
                return false;
            }
            if self.selected_bottom_ids[..i].contains(id) {
                return false;
            }
        }
        true
    }
}

/// One row of the post-match standings table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandingEntry {
    /// Final placement (`1` = winner).
    pub rank: u8,
    /// Seat index (`0..=3`).
    pub seat: u8,
    /// Display name.
    pub player_name: String,
    /// Deck display name.
    pub deck_name: String,
    /// Final life total.
    pub final_life: i32,
    /// Total commander damage dealt during the match.
    pub commander_damage_dealt: u16,
    /// Turn number eliminated, or `None` for the survivor.
    pub eliminated_on_turn: Option<u32>,
}

/// Post-match summary screen projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchSummaryView {
    /// Winning seat index.
    pub winner_seat: u8,
    /// Winning player display name.
    pub winner_name: String,
    /// Short victory reason (e.g. `"21 Commander Damage"`, `"Opponents Conceded"`).
    pub reason: String,
    /// Total turns elapsed.
    pub total_turns: u32,
    /// Ranked final standings (`1..=N`).
    pub standings: Vec<StandingEntry>,
}

/// Clean outbound intent emitted by [`crate::ArenaGuiState::apply`] for networking or local session dispatch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "intent", rename_all = "snake_case")]
pub enum GuiActionIntent {
    /// Launch a solo 1-human vs 3-bot Commander game.
    StartSoloMatch { deck_id: String },
    /// Bind a multiplayer pod host on the configured address.
    HostPod {
        player_name: String,
        deck_id: String,
        address: String,
    },
    /// Connect to a remote multiplayer pod.
    JoinPod {
        address: String,
        player_name: String,
        deck_id: String,
    },
    /// Toggle or explicitly set local lobby readiness.
    SetReady { ready: bool },
    /// Change the local seat's selected deck.
    SelectDeck { deck_id: String },
    /// Host adds a bot to the first open seat.
    AddBot,
    /// Host removes a bot from a seat.
    RemoveBot { seat: u8 },
    /// Host begins the match from the lobby.
    StartMatch,
    /// Keep the current mulligan hand, placing `bottom_ids` on the bottom of the library.
    KeepHand { bottom_ids: Vec<u64> },
    /// Request a new 7-card London Mulligan hand.
    RequestMulligan,
    /// Play a land card from hand.
    PlayLand { card_id: u64 },
    /// Cast a non-commander spell from hand with optional targets.
    CastSpell {
        card_id: u64,
        target_ids: Vec<u64>,
        auto_tap: bool,
    },
    /// Cast a commander from the Command Zone with optional targets.
    CastCommander {
        card_id: u64,
        target_ids: Vec<u64>,
        auto_tap: bool,
    },
    /// Activate an ability on a permanent with optional targets.
    ActivateAbility {
        source_object_id: u64,
        target_ids: Vec<u64>,
    },
    /// Pass priority or resolve the top stack entry.
    PassPriority,
    /// Confirm declared attacker-to-defending-seat assignments.
    ConfirmAttackers { assignments: BTreeMap<u64, u8> },
    /// Confirm declared blocker-to-attacker assignments.
    ConfirmBlockers { assignments: BTreeMap<u64, u64> },
    /// Legally concede the current match.
    Concede,
    /// Request a rematch from the Match Summary screen.
    RequestRematch,
    /// Return to the Main Menu screen.
    ReturnToMenu,
    /// Broadcast a lobby admin format and Rule-0 override JSON payload.
    ApplyLobbyRuleset { ruleset_json: String },
    /// Submit a custom decklist from the Deckbuilder for lobby validation.
    SubmitCustomDeck {
        deck_name: String,
        mtga_text: String,
    },
}
