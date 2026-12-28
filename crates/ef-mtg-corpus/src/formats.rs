//! Extended multiplayer Magic: The Gathering format harnesses (CR 800-810, 901, 903, 904, Oathbreaker).
//!
//! Provides typed configuration, seating/range-of-influence evaluation, team shared life,
//! Archenemy scheme decks, Planechase planar decks, Emperor teams, Oathbreaker decks,
//! and fail-closed invariant validation returning structured [`FormatViolation`] errors.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ef_mtg_cr::RuleNumber;
use ef_mtg_rules::{CardDefId, FormatRules, GameState, LossReason, PlayerId, PlayerStatus};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::CorpusError;

/// Default starting life for free-for-all Commander (CR 903.7).
pub const COMMANDER_STARTING_LIFE: i32 = 40;
/// Default starting life for Two-Headed Giant teams (CR 810.4).
pub const TWO_HEADED_GIANT_STARTING_LIFE: i32 = 30;
/// Lethal poison counter threshold in Two-Headed Giant (CR 810.9g).
pub const TWO_HEADED_GIANT_POISON_THRESHOLD: u32 = 15;
/// Standard lethal poison counter threshold (CR 704.5c).
pub const STANDARD_POISON_THRESHOLD: u32 = 10;
/// Starting life for the Archenemy player (CR 904.4).
pub const ARCHENEMY_STARTING_LIFE: i32 = 40;
/// Minimum Scheme deck size for Archenemy (CR 904.2).
pub const ARCHENEMY_MIN_SCHEME_DECK: usize = 20;
/// Minimum Planar deck size for Planechase (CR 901.3).
pub const PLANECHASE_MIN_PLANAR_DECK: usize = 10;
/// Total deck size for Oathbreaker (1 Oathbreaker + 1 signature spell + 58-card library).
pub const OATHBREAKER_DECK_SIZE: usize = 60;
/// Library size for Oathbreaker excluding the Oathbreaker and signature spell.
pub const OATHBREAKER_LIBRARY_SIZE: usize = 58;
/// Default starting life for Oathbreaker.
pub const OATHBREAKER_STARTING_LIFE: i32 = 20;
/// Standard deck size used as default for non-Commander constructed formats.
pub const STANDARD_DECK_SIZE: usize = 60;
/// Commander total deck size including commander(s) (CR 903.5a).
pub const COMMANDER_TOTAL_DECK_SIZE: usize = 100;

/// Supported multiplayer formats covered by the harness and simulated corpus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MultiplayerFormat {
    /// Four-player free-for-all Commander (CR 903).
    FreeForAllCommander,
    /// Two-team, two-players-per-team shared-life Two-Headed Giant (CR 810).
    TwoHeadedGiant,
    /// One-vs-three Archenemy with Scheme deck (CR 904).
    Archenemy,
    /// Multiplayer Planechase with shared Planar deck and planar die (CR 901).
    Planechase,
    /// Six-player Emperor teams with limited range of influence (CR 809 / CR 801).
    Emperor,
    /// Oathbreaker variant (planeswalker Oathbreaker, signature spell, 58-card library, 20 life).
    Oathbreaker,
}

impl MultiplayerFormat {
    /// All six supported multiplayer formats in canonical deterministic order.
    pub const ALL: [Self; 6] = [
        Self::FreeForAllCommander,
        Self::TwoHeadedGiant,
        Self::Archenemy,
        Self::Planechase,
        Self::Emperor,
        Self::Oathbreaker,
    ];

    /// Canonical snake_case identifier for reports and corpus maps.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FreeForAllCommander => "free_for_all_commander",
            Self::TwoHeadedGiant => "two_headed_giant",
            Self::Archenemy => "archenemy",
            Self::Planechase => "planechase",
            Self::Emperor => "emperor",
            Self::Oathbreaker => "oathbreaker",
        }
    }

    /// Primary Comprehensive Rules citation string for this format.
    #[must_use]
    pub const fn cr_citation(self) -> &'static str {
        match self {
            Self::FreeForAllCommander => "CR 800-808, CR 903",
            Self::TwoHeadedGiant => "CR 810",
            Self::Archenemy => "CR 904",
            Self::Planechase => "CR 901",
            Self::Emperor => "CR 801, CR 809",
            Self::Oathbreaker => "CR 903 (Oathbreaker variant: PW + signature spell + 58, 20 life)",
        }
    }

    /// Typed anchor [`RuleNumber`] in `ef-mtg-cr`.
    #[must_use]
    pub const fn cr_rule(self) -> RuleNumber {
        match self {
            Self::FreeForAllCommander | Self::Oathbreaker => RuleNumber::major(903),
            Self::TwoHeadedGiant => RuleNumber::major(810),
            Self::Archenemy => RuleNumber::major(904),
            Self::Planechase => RuleNumber::major(901),
            Self::Emperor => RuleNumber::major(809),
        }
    }

    /// Default seat count for this format.
    #[must_use]
    pub const fn default_seat_count(self) -> usize {
        match self {
            Self::Emperor => 6,
            Self::FreeForAllCommander
            | Self::TwoHeadedGiant
            | Self::Archenemy
            | Self::Planechase
            | Self::Oathbreaker => 4,
        }
    }

    /// Default starting life total for standard seats (Archenemy itself starts at 40).
    #[must_use]
    pub const fn default_starting_life(self) -> i32 {
        match self {
            Self::FreeForAllCommander => COMMANDER_STARTING_LIFE,
            Self::TwoHeadedGiant => TWO_HEADED_GIANT_STARTING_LIFE,
            Self::Archenemy | Self::Planechase | Self::Emperor => 20,
            Self::Oathbreaker => OATHBREAKER_STARTING_LIFE,
        }
    }

    /// Expected total deck size per player.
    #[must_use]
    pub const fn expected_deck_size(self) -> usize {
        match self {
            Self::FreeForAllCommander => COMMANDER_TOTAL_DECK_SIZE,
            Self::Oathbreaker => OATHBREAKER_DECK_SIZE,
            Self::TwoHeadedGiant | Self::Archenemy | Self::Planechase | Self::Emperor => {
                STANDARD_DECK_SIZE
            }
        }
    }

    /// Underlying `ef-mtg-rules` [`FormatRules`] variant backing state initialization.
    #[must_use]
    pub const fn base_format_rules(self) -> FormatRules {
        match self {
            Self::FreeForAllCommander | Self::Oathbreaker => FormatRules::Commander,
            Self::TwoHeadedGiant | Self::Archenemy | Self::Planechase | Self::Emperor => {
                FormatRules::Standard
            }
        }
    }

    /// Poison counter threshold causing loss in this format.
    #[must_use]
    pub const fn poison_threshold(self) -> u32 {
        match self {
            Self::TwoHeadedGiant => TWO_HEADED_GIANT_POISON_THRESHOLD,
            Self::FreeForAllCommander
            | Self::Archenemy
            | Self::Planechase
            | Self::Emperor
            | Self::Oathbreaker => STANDARD_POISON_THRESHOLD,
        }
    }
}

impl fmt::Display for MultiplayerFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Stable identifier for a multiplayer team (2HG, Archenemy allies, Emperor).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TeamId(pub u8);

impl fmt::Display for TeamId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "team#{}", self.0)
    }
}

/// Seat role in Emperor games (CR 809).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmperorRole {
    /// Protected central team leader (range of influence 2).
    Emperor,
    /// Flanking lieutenant protecting the Emperor (range of influence 1).
    General,
}

/// CR 801 range of influence limiting which seats a player can affect or target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RangeOfInfluence {
    /// Player can affect self and up to `distance` active seats to the left and right.
    Limited(usize),
    /// All active players are within range of influence.
    Unlimited,
}

impl RangeOfInfluence {
    /// Computes all active players within range of `source` along the circular `seat_order`.
    #[must_use]
    pub fn players_in_range(
        self,
        seat_order: &[PlayerId],
        source: PlayerId,
        eliminated: &BTreeSet<PlayerId>,
    ) -> Vec<PlayerId> {
        let active: Vec<PlayerId> = seat_order
            .iter()
            .copied()
            .filter(|player| !eliminated.contains(player))
            .collect();
        let Some(source_idx) = active.iter().position(|&player| player == source) else {
            return Vec::new();
        };

        match self {
            Self::Unlimited => active,
            Self::Limited(distance) => {
                let len = active.len();
                let mut reachable = BTreeSet::new();
                let _ = reachable.insert(source);
                for step in 1..=distance {
                    if step >= len {
                        break;
                    }
                    let right = active[source_idx.saturating_add(step) % len];
                    let left = active[source_idx.saturating_add(len - step) % len];
                    let _ = reachable.insert(right);
                    let _ = reachable.insert(left);
                }
                active
                    .into_iter()
                    .filter(|player| reachable.contains(player))
                    .collect()
            }
        }
    }

    /// Returns `true` if `target` is active and within `source`'s range of influence.
    #[must_use]
    pub fn can_target(
        self,
        seat_order: &[PlayerId],
        source: PlayerId,
        target: PlayerId,
        eliminated: &BTreeSet<PlayerId>,
    ) -> bool {
        self.players_in_range(seat_order, source, eliminated)
            .contains(&target)
    }
}

/// Metadata assigned to a single seated player in a multiplayer layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatEntry {
    /// Player occupying this seat.
    pub player: PlayerId,
    /// Optional team affiliation (2HG, Archenemy coalition, Emperor).
    pub team: Option<TeamId>,
    /// Optional Emperor role designation (CR 809).
    pub role: Option<EmperorRole>,
    /// `true` for the sole Archenemy seat (CR 904).
    pub is_archenemy: bool,
}

/// Circular seating arrangement with team affiliations and CR 801 range of influence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatLayout {
    /// Ordered circular seating around the table.
    pub seats: Vec<SeatEntry>,
    /// Default table-wide range of influence.
    pub range_of_influence: RangeOfInfluence,
}

impl SeatLayout {
    /// Constructs the canonical seat layout for `format` over `players`.
    ///
    /// For Emperor, canonical 6-seat order places Team 0 as `[General, Emperor, General]`
    /// at indices `[0, 1, 2]` and Team 1 as `[General, Emperor, General]` at `[3, 4, 5]`
    /// so Generals sit opposite enemy Generals and Emperors sit protected at range 2.
    #[must_use]
    pub fn for_format(format: MultiplayerFormat, players: &[PlayerId]) -> Self {
        let range_of_influence = match format {
            MultiplayerFormat::Emperor => RangeOfInfluence::Limited(1),
            MultiplayerFormat::FreeForAllCommander
            | MultiplayerFormat::TwoHeadedGiant
            | MultiplayerFormat::Archenemy
            | MultiplayerFormat::Planechase
            | MultiplayerFormat::Oathbreaker => RangeOfInfluence::Unlimited,
        };

        let seats = players
            .iter()
            .copied()
            .enumerate()
            .map(|(idx, player)| match format {
                MultiplayerFormat::TwoHeadedGiant => SeatEntry {
                    player,
                    team: Some(TeamId(if idx < 2 { 0 } else { 1 })),
                    role: None,
                    is_archenemy: false,
                },
                MultiplayerFormat::Archenemy => SeatEntry {
                    player,
                    team: Some(TeamId(if idx == 0 { 0 } else { 1 })),
                    role: None,
                    is_archenemy: idx == 0,
                },
                MultiplayerFormat::Emperor => {
                    let team_num = if idx < 3 { 0 } else { 1 };
                    let role = match idx % 3 {
                        1 => EmperorRole::Emperor,
                        _ => EmperorRole::General,
                    };
                    SeatEntry {
                        player,
                        team: Some(TeamId(team_num)),
                        role: Some(role),
                        is_archenemy: false,
                    }
                }
                MultiplayerFormat::FreeForAllCommander
                | MultiplayerFormat::Planechase
                | MultiplayerFormat::Oathbreaker => SeatEntry {
                    player,
                    team: None,
                    role: None,
                    is_archenemy: false,
                },
            })
            .collect();

        Self {
            seats,
            range_of_influence,
        }
    }

    /// Returns the ordered seat list of player IDs.
    #[must_use]
    pub fn seat_order(&self) -> Vec<PlayerId> {
        self.seats.iter().map(|entry| entry.player).collect()
    }

    /// Returns the team affiliation of `player`, if assigned.
    #[must_use]
    pub fn team_of(&self, player: PlayerId) -> Option<TeamId> {
        self.seats
            .iter()
            .find(|entry| entry.player == player)
            .and_then(|entry| entry.team)
    }

    /// Returns all active/seated teammates of `player` (excluding `player`).
    #[must_use]
    pub fn teammates_of(&self, player: PlayerId) -> Vec<PlayerId> {
        let Some(team) = self.team_of(player) else {
            return Vec::new();
        };
        self.seats
            .iter()
            .filter(|entry| entry.team == Some(team) && entry.player != player)
            .map(|entry| entry.player)
            .collect()
    }

    /// Returns all opponents of `player` (either different team or all others in FFA).
    #[must_use]
    pub fn opponents_of(&self, player: PlayerId) -> Vec<PlayerId> {
        let my_team = self.team_of(player);
        self.seats
            .iter()
            .filter(|entry| {
                entry.player != player && my_team.is_none_or(|team| entry.team != Some(team))
            })
            .map(|entry| entry.player)
            .collect()
    }

    /// Returns `true` if `player` is designated as the Archenemy.
    #[must_use]
    pub fn is_archenemy(&self, player: PlayerId) -> bool {
        self.seats
            .iter()
            .any(|entry| entry.player == player && entry.is_archenemy)
    }

    /// Returns the Emperor role of `player`, if assigned.
    #[must_use]
    pub fn emperor_role(&self, player: PlayerId) -> Option<EmperorRole> {
        self.seats
            .iter()
            .find(|entry| entry.player == player)
            .and_then(|entry| entry.role)
    }

    /// Effective range of influence for `player` (Emperors have range 2, Generals range 1).
    #[must_use]
    pub fn effective_range_for(&self, player: PlayerId) -> RangeOfInfluence {
        match self.emperor_role(player) {
            Some(EmperorRole::Emperor) => RangeOfInfluence::Limited(2),
            Some(EmperorRole::General) => RangeOfInfluence::Limited(1),
            None => self.range_of_influence,
        }
    }

    /// Active players within `source`'s effective range of influence.
    #[must_use]
    pub fn players_in_range(
        &self,
        source: PlayerId,
        eliminated: &BTreeSet<PlayerId>,
    ) -> Vec<PlayerId> {
        let order = self.seat_order();
        self.effective_range_for(source)
            .players_in_range(&order, source, eliminated)
    }

    /// Checks whether `target` is active and within `source`'s effective range of influence.
    #[must_use]
    pub fn can_target(
        &self,
        source: PlayerId,
        target: PlayerId,
        eliminated: &BTreeSet<PlayerId>,
    ) -> bool {
        let order = self.seat_order();
        self.effective_range_for(source)
            .can_target(&order, source, target, eliminated)
    }
}

/// Shared life and poison counter pool for a Two-Headed Giant team (CR 810.4, CR 810.9g).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedTeamLife {
    /// Team identifier.
    pub team: TeamId,
    /// Members sharing this life and poison total.
    pub members: Vec<PlayerId>,
    /// Shared current life total.
    pub life: i32,
    /// Shared poison counter total.
    pub poison_counters: u32,
    /// Poison threshold at which the team loses (15 in 2HG per CR 810.9g).
    pub poison_threshold: u32,
}

impl SharedTeamLife {
    /// Constructs a new shared team life pool.
    #[must_use]
    pub fn new(
        team: TeamId,
        members: Vec<PlayerId>,
        starting_life: i32,
        poison_threshold: u32,
    ) -> Self {
        Self {
            team,
            members,
            life: starting_life,
            poison_counters: 0,
            poison_threshold,
        }
    }

    /// Returns `true` if `player` belongs to this team.
    #[must_use]
    pub fn contains(&self, player: PlayerId) -> bool {
        self.members.contains(&player)
    }

    /// Applies damage to the shared team life total and returns the updated life.
    pub fn apply_damage(&mut self, amount: u32) -> i32 {
        let delta = i32::try_from(amount).unwrap_or(i32::MAX);
        self.life = self.life.saturating_sub(delta);
        self.life
    }

    /// Applies life loss to the shared team life total and returns the updated life.
    pub fn apply_life_loss(&mut self, amount: u32) -> i32 {
        self.apply_damage(amount)
    }

    /// Adds life to the shared team life total and returns the updated life.
    pub fn gain_life(&mut self, amount: u32) -> i32 {
        let delta = i32::try_from(amount).unwrap_or(i32::MAX);
        self.life = self.life.saturating_add(delta);
        self.life
    }

    /// Adds poison counters to the shared team poison total and returns the updated count.
    pub fn add_poison(&mut self, amount: u32) -> u32 {
        self.poison_counters = self.poison_counters.saturating_add(amount);
        self.poison_counters
    }

    /// Returns `true` when the team has lost via life <= 0 or lethal poison (CR 810.9).
    #[must_use]
    pub const fn has_lost(&self) -> bool {
        self.life <= 0 || self.poison_counters >= self.poison_threshold
    }
}

/// Archenemy Scheme deck state (CR 904).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemeDeck {
    /// Face-down remaining scheme cards (top at index `0`).
    pub library: Vec<CardDefId>,
    /// Ongoing schemes currently active in the command zone.
    pub ongoing: Vec<CardDefId>,
    /// Non-ongoing or abandoned schemes moved to the bottom/discard.
    pub abandoned: Vec<CardDefId>,
}

impl SchemeDeck {
    /// Creates a new Scheme deck from ordered cards.
    #[must_use]
    pub fn new(library: Vec<CardDefId>) -> Self {
        Self {
            library,
            ongoing: Vec::new(),
            abandoned: Vec::new(),
        }
    }

    /// Generates a deterministic placeholder scheme deck of `count` schemes for simulation.
    #[must_use]
    pub fn deterministic(count: usize) -> Self {
        let cards = (0..count)
            .map(|idx| CardDefId::new(format!("scheme-{idx:02}")))
            .collect();
        Self::new(cards)
    }

    /// Sets the top scheme in motion, recycling abandoned schemes if the library is empty.
    pub fn set_in_motion(&mut self, ongoing: bool) -> Option<CardDefId> {
        if self.library.is_empty() && !self.abandoned.is_empty() {
            self.library.append(&mut self.abandoned);
        }
        if self.library.is_empty() {
            return None;
        }
        let card = self.library.remove(0);
        if ongoing {
            self.ongoing.push(card.clone());
        } else {
            self.abandoned.push(card.clone());
        }
        Some(card)
    }

    /// Abandons an active ongoing scheme back to the abandoned pile (CR 904.11).
    pub fn abandon(&mut self, scheme: &CardDefId) -> bool {
        if let Some(pos) = self.ongoing.iter().position(|card| card == scheme) {
            let card = self.ongoing.remove(pos);
            self.abandoned.push(card);
            true
        } else {
            false
        }
    }

    /// Total conserved scheme cards across all zones.
    #[must_use]
    pub fn total_cards(&self) -> usize {
        self.library
            .len()
            .saturating_add(self.ongoing.len())
            .saturating_add(self.abandoned.len())
    }

    /// Returns `true` when the deck satisfies CR 904.2 (at least 20 scheme cards).
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.total_cards() >= ARCHENEMY_MIN_SCHEME_DECK
    }
}

/// Result of rolling the Planechase planar die (CR 901.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanarDieFace {
    /// Four of six faces have no effect.
    Blank,
    /// Chaos symbol triggers the current plane's chaos ability.
    Chaos,
    /// Planeswalker symbol forces a planeswalk to the next plane card.
    Planeswalk,
}

/// Planechase shared Planar deck state (CR 901).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanarDeck {
    /// Face-down remaining plane and phenomenon cards (top at index `0`).
    pub library: Vec<CardDefId>,
    /// Currently active face-up plane in the command zone.
    pub current_plane: Option<CardDefId>,
    /// Previously visited plane cards placed on the bottom/discard.
    pub discard: Vec<CardDefId>,
}

impl PlanarDeck {
    /// Creates a new Planar deck from ordered cards.
    #[must_use]
    pub fn new(library: Vec<CardDefId>) -> Self {
        Self {
            library,
            current_plane: None,
            discard: Vec::new(),
        }
    }

    /// Generates a deterministic placeholder planar deck of `count` planes for simulation.
    #[must_use]
    pub fn deterministic(count: usize) -> Self {
        let cards = (0..count)
            .map(|idx| CardDefId::new(format!("plane-{idx:02}")))
            .collect();
        Self::new(cards)
    }

    /// Maps a `u8` roll (`roll % 6`) to a CR 901.9 planar die face.
    #[must_use]
    pub const fn roll_planar_die(roll_value: u8) -> PlanarDieFace {
        match roll_value % 6 {
            0 => PlanarDieFace::Chaos,
            5 => PlanarDieFace::Planeswalk,
            _ => PlanarDieFace::Blank,
        }
    }

    /// Moves the active plane to discard and reveals the next plane from the deck (CR 901.8).
    pub fn planeswalk(&mut self) -> Option<CardDefId> {
        if let Some(prev) = self.current_plane.take() {
            self.discard.push(prev);
        }
        if self.library.is_empty() && !self.discard.is_empty() {
            self.library.append(&mut self.discard);
        }
        if self.library.is_empty() {
            return None;
        }
        let next = self.library.remove(0);
        self.current_plane = Some(next.clone());
        Some(next)
    }

    /// Total conserved plane cards across library, active plane, and discard.
    #[must_use]
    pub fn total_cards(&self) -> usize {
        self.library
            .len()
            .saturating_add(usize::from(self.current_plane.is_some()))
            .saturating_add(self.discard.len())
    }

    /// Returns `true` when the deck satisfies CR 901.3 (at least 10 planar cards).
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.total_cards() >= PLANECHASE_MIN_PLANAR_DECK
    }
}

/// Three-player Emperor team structure (CR 809).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmperorTeam {
    /// Team identifier.
    pub team: TeamId,
    /// Protected central Emperor (range 2).
    pub emperor: PlayerId,
    /// Flanking Generals protecting the Emperor (range 1 each).
    pub generals: [PlayerId; 2],
}

impl EmperorTeam {
    /// Constructs a new Emperor team of one Emperor and two Generals.
    #[must_use]
    pub const fn new(
        team: TeamId,
        emperor: PlayerId,
        general_left: PlayerId,
        general_right: PlayerId,
    ) -> Self {
        Self {
            team,
            emperor,
            generals: [general_left, general_right],
        }
    }

    /// All three team members in `[general_left, emperor, general_right]` seat order.
    #[must_use]
    pub const fn members(&self) -> [PlayerId; 3] {
        [self.generals[0], self.emperor, self.generals[1]]
    }

    /// Returns `true` if `player` is this team's Emperor.
    #[must_use]
    pub fn is_emperor(&self, player: PlayerId) -> bool {
        self.emperor == player
    }

    /// Returns `true` if `player` is one of this team's Generals.
    #[must_use]
    pub fn is_general(&self, player: PlayerId) -> bool {
        self.generals.contains(&player)
    }

    /// Range of influence granted to `player` by their Emperor role (CR 809.4).
    #[must_use]
    pub fn range_for(&self, player: PlayerId) -> Option<RangeOfInfluence> {
        if self.is_emperor(player) {
            Some(RangeOfInfluence::Limited(2))
        } else if self.is_general(player) {
            Some(RangeOfInfluence::Limited(1))
        } else {
            None
        }
    }

    /// Returns `true` once this team's Emperor has lost the game (CR 809.5).
    #[must_use]
    pub fn team_has_lost(&self, state: &GameState) -> bool {
        state
            .players
            .get(&self.emperor)
            .is_some_and(|player| player.status != PlayerStatus::Active)
    }
}

/// Deck specification for the Oathbreaker format (1 Oathbreaker + 1 signature spell + 58-card library).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OathbreakerDeckSpec {
    /// Planeswalker Oathbreaker residing in the command zone.
    pub oathbreaker: CardDefId,
    /// Instant or sorcery signature spell residing in the command zone.
    pub signature_spell: CardDefId,
    /// Main deck library cards (must contain exactly 58 cards).
    pub library_cards: Vec<CardDefId>,
}

impl OathbreakerDeckSpec {
    /// Constructs a deterministic valid 60-card Oathbreaker deck spec for simulation/tests.
    #[must_use]
    pub fn deterministic(seed_label: &str) -> Self {
        let library_cards = (0..OATHBREAKER_LIBRARY_SIZE)
            .map(|idx| CardDefId::new(format!("{seed_label}-card-{idx:02}")))
            .collect();
        Self {
            oathbreaker: CardDefId::new(format!("{seed_label}-oathbreaker")),
            signature_spell: CardDefId::new(format!("{seed_label}-sig-spell")),
            library_cards,
        }
    }

    /// Total card count across Oathbreaker, signature spell, and library.
    #[must_use]
    pub fn total_cards(&self) -> usize {
        2usize.saturating_add(self.library_cards.len())
    }
}

/// Per-player deck metadata validated by [`FormatHarness::validate_setup`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatDeckInput {
    /// Seat owning the deck.
    pub player: PlayerId,
    /// Total submitted deck size (including command-zone cards).
    pub deck_size: usize,
    /// Optional Oathbreaker deck structure (required for [`MultiplayerFormat::Oathbreaker`]).
    pub oathbreaker: Option<OathbreakerDeckSpec>,
}

impl FormatDeckInput {
    /// Builds a valid default deck input matching `format`.
    #[must_use]
    pub fn valid_for(format: MultiplayerFormat, player: PlayerId) -> Self {
        let oathbreaker = (format == MultiplayerFormat::Oathbreaker)
            .then(|| OathbreakerDeckSpec::deterministic(&format!("p{}", player.0)));
        Self {
            player,
            deck_size: format.expected_deck_size(),
            oathbreaker,
        }
    }
}

/// Configuration for a single multiplayer format game harness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatConfig {
    /// Target multiplayer format.
    pub format: MultiplayerFormat,
    /// Standard starting life total (Archenemy itself starts at 40 regardless of ally life).
    pub starting_life: i32,
    /// Table range of influence rule (CR 801).
    pub range_of_influence: RangeOfInfluence,
    /// Seating arrangement and team/role assignments.
    pub seat_layout: SeatLayout,
    /// Expected total deck size per player.
    pub expected_deck_size: usize,
    /// Minimum Scheme deck size (Archenemy CR 904.2).
    pub scheme_deck_min: usize,
    /// Minimum Planar deck size (Planechase CR 901.3).
    pub planar_deck_min: usize,
    /// Lethal poison counter threshold for players/teams.
    pub poison_threshold: u32,
}

impl FormatConfig {
    /// Builds the canonical configuration for `format` over `players`.
    #[must_use]
    pub fn for_format(format: MultiplayerFormat, players: &[PlayerId]) -> Self {
        let seat_layout = SeatLayout::for_format(format, players);
        let range_of_influence = seat_layout.range_of_influence;
        Self {
            format,
            starting_life: format.default_starting_life(),
            range_of_influence,
            seat_layout,
            expected_deck_size: format.expected_deck_size(),
            scheme_deck_min: if format == MultiplayerFormat::Archenemy {
                ARCHENEMY_MIN_SCHEME_DECK
            } else {
                0
            },
            planar_deck_min: if format == MultiplayerFormat::Planechase {
                PLANECHASE_MIN_PLANAR_DECK
            } else {
                0
            },
            poison_threshold: format.poison_threshold(),
        }
    }
}

/// Structured invariant violation produced by [`FormatHarness`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
#[serde(rename_all = "snake_case")]
pub enum FormatViolation {
    /// Seat count does not match the format requirement.
    #[error("{format} expected {expected} seats, got {actual}")]
    InvalidSeatCount {
        /// Format being validated.
        format: MultiplayerFormat,
        /// Expected seat count.
        expected: usize,
        /// Actual seat count supplied.
        actual: usize,
    },
    /// Duplicate player ID appeared in the seating layout.
    #[error("duplicate player {player} in seating layout")]
    DuplicatePlayer {
        /// Duplicate player ID.
        player: PlayerId,
    },
    /// Team count does not match format requirement.
    #[error("{format} expected {expected} teams, got {actual}")]
    InvalidTeamCount {
        /// Format being validated.
        format: MultiplayerFormat,
        /// Expected number of teams.
        expected: usize,
        /// Actual number of teams found.
        actual: usize,
    },
    /// Team member count does not match format requirement.
    #[error("{team} expected {expected} members, got {actual}")]
    InvalidTeamSize {
        /// Offending team identifier.
        team: TeamId,
        /// Expected number of members.
        expected: usize,
        /// Actual number of members found.
        actual: usize,
    },
    /// Starting life total violates the format rule.
    #[error("{format} expected starting life {expected}, got {actual}")]
    InvalidStartingLife {
        /// Format being validated.
        format: MultiplayerFormat,
        /// Expected starting life.
        expected: i32,
        /// Configured starting life.
        actual: i32,
    },
    /// Player deck size does not match format requirement.
    #[error("{format} deck for {player} expected {expected} cards, got {actual}")]
    InvalidDeckSize {
        /// Format being validated.
        format: MultiplayerFormat,
        /// Seat owning the deck.
        player: PlayerId,
        /// Expected deck size.
        expected: usize,
        /// Actual deck size.
        actual: usize,
    },
    /// Oathbreaker-specific deck constraint failed.
    #[error("invalid Oathbreaker deck for {player}: {reason}")]
    InvalidOathbreakerDeck {
        /// Seat owning the deck.
        player: PlayerId,
        /// Human-readable violation reason.
        reason: String,
    },
    /// Archenemy Scheme deck has fewer than required cards.
    #[error("Archenemy scheme deck requires at least {min_required} cards, got {actual}")]
    InvalidSchemeDeckSize {
        /// Minimum required scheme cards.
        min_required: usize,
        /// Actual scheme card count.
        actual: usize,
    },
    /// Planechase Planar deck has fewer than required cards.
    #[error("Planechase planar deck requires at least {min_required} cards, got {actual}")]
    InvalidPlanarDeckSize {
        /// Minimum required planar cards.
        min_required: usize,
        /// Actual planar card count.
        actual: usize,
    },
    /// Archenemy requires exactly one player designated as the Archenemy.
    #[error("Archenemy requires exactly one archenemy seat, found none")]
    MissingArchenemySeat,
    /// Archenemy forbids multiple archenemy seats.
    #[error("Archenemy requires exactly one archenemy seat, found {count}")]
    MultipleArchenemySeats {
        /// Number of seats marked as archenemy.
        count: usize,
    },
    /// Emperor team or role structure is invalid.
    #[error("invalid Emperor team layout: {reason}")]
    InvalidEmperorStructure {
        /// Specific structural defect.
        reason: String,
    },
    /// Target lies outside the source player's range of influence (CR 801).
    #[error("{source_player} cannot target {target}: outside range {range:?}")]
    OutOfRangeTarget {
        /// Player attempting to target.
        source_player: PlayerId,
        /// Desired target player.
        target: PlayerId,
        /// Source player's range of influence.
        range: RangeOfInfluence,
    },
    /// Two-Headed Giant shared team record was missing for the target player.
    #[error("no shared 2HG team found containing {player}")]
    MissingTeamForPlayer {
        /// Player missing from shared team pools.
        player: PlayerId,
    },
    /// Submitted deck references a player not present in the seating layout.
    #[error("deck submitted for unseated player {player}")]
    UnseatedPlayerDeck {
        /// Unseated player ID referenced by a deck input.
        player: PlayerId,
    },
}

/// Executable harness enforcing multiplayer format invariants across setup and simulation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatHarness {
    /// Active format configuration.
    pub config: FormatConfig,
    /// Optional Archenemy Scheme deck (CR 904).
    pub scheme_deck: Option<SchemeDeck>,
    /// Optional Planechase Planar deck (CR 901).
    pub planar_deck: Option<PlanarDeck>,
    /// Shared team life pools for Two-Headed Giant (CR 810).
    pub shared_teams: Vec<SharedTeamLife>,
    /// Emperor team structures for Emperor (CR 809).
    pub emperor_teams: Vec<EmperorTeam>,
}

impl FormatHarness {
    /// Validates `config` and constructs a ready-to-run [`FormatHarness`].
    pub fn new(config: FormatConfig) -> Result<Self, Vec<FormatViolation>> {
        let mut violations = Vec::new();
        let expected_seats = config.format.default_seat_count();
        let actual_seats = config.seat_layout.seats.len();
        if actual_seats != expected_seats {
            violations.push(FormatViolation::InvalidSeatCount {
                format: config.format,
                expected: expected_seats,
                actual: actual_seats,
            });
        }

        let mut seen_players = BTreeSet::new();
        for seat in &config.seat_layout.seats {
            if !seen_players.insert(seat.player) {
                violations.push(FormatViolation::DuplicatePlayer {
                    player: seat.player,
                });
            }
        }

        let expected_life = config.format.default_starting_life();
        if config.starting_life != expected_life {
            violations.push(FormatViolation::InvalidStartingLife {
                format: config.format,
                expected: expected_life,
                actual: config.starting_life,
            });
        }

        let mut shared_teams = Vec::new();
        let mut emperor_teams = Vec::new();

        match config.format {
            MultiplayerFormat::TwoHeadedGiant => {
                let by_team = group_seats_by_team(&config.seat_layout);
                if by_team.len() != 2 {
                    violations.push(FormatViolation::InvalidTeamCount {
                        format: config.format,
                        expected: 2,
                        actual: by_team.len(),
                    });
                }
                for (team, members) in by_team {
                    if members.len() != 2 {
                        violations.push(FormatViolation::InvalidTeamSize {
                            team,
                            expected: 2,
                            actual: members.len(),
                        });
                    }
                    shared_teams.push(SharedTeamLife::new(
                        team,
                        members,
                        config.starting_life,
                        config.poison_threshold,
                    ));
                }
            }
            MultiplayerFormat::Archenemy => {
                let archenemy_count = config
                    .seat_layout
                    .seats
                    .iter()
                    .filter(|seat| seat.is_archenemy)
                    .count();
                if archenemy_count == 0 {
                    violations.push(FormatViolation::MissingArchenemySeat);
                } else if archenemy_count > 1 {
                    violations.push(FormatViolation::MultipleArchenemySeats {
                        count: archenemy_count,
                    });
                }
            }
            MultiplayerFormat::Emperor => {
                let by_team = group_seats_by_team(&config.seat_layout);
                if by_team.len() != 2 {
                    violations.push(FormatViolation::InvalidTeamCount {
                        format: config.format,
                        expected: 2,
                        actual: by_team.len(),
                    });
                }
                for (team, _) in by_team {
                    let team_seats: Vec<&SeatEntry> = config
                        .seat_layout
                        .seats
                        .iter()
                        .filter(|seat| seat.team == Some(team))
                        .collect();
                    if team_seats.len() != 3 {
                        violations.push(FormatViolation::InvalidTeamSize {
                            team,
                            expected: 3,
                            actual: team_seats.len(),
                        });
                        continue;
                    }
                    let emperors: Vec<PlayerId> = team_seats
                        .iter()
                        .filter(|seat| seat.role == Some(EmperorRole::Emperor))
                        .map(|seat| seat.player)
                        .collect();
                    let generals: Vec<PlayerId> = team_seats
                        .iter()
                        .filter(|seat| seat.role == Some(EmperorRole::General))
                        .map(|seat| seat.player)
                        .collect();
                    if emperors.len() != 1 || generals.len() != 2 {
                        violations.push(FormatViolation::InvalidEmperorStructure {
                            reason: format!(
                                "{team} requires exactly 1 Emperor and 2 Generals (got {} Emperors, {} Generals)",
                                emperors.len(),
                                generals.len()
                            ),
                        });
                        continue;
                    }
                    emperor_teams.push(EmperorTeam::new(
                        team,
                        emperors[0],
                        generals[0],
                        generals[1],
                    ));
                }
            }
            MultiplayerFormat::FreeForAllCommander
            | MultiplayerFormat::Planechase
            | MultiplayerFormat::Oathbreaker => {}
        }

        if !violations.is_empty() {
            return Err(violations);
        }

        Ok(Self {
            config,
            scheme_deck: None,
            planar_deck: None,
            shared_teams,
            emperor_teams,
        })
    }

    /// Attaches and validates an Archenemy Scheme deck (CR 904.2).
    pub fn with_scheme_deck(mut self, deck: SchemeDeck) -> Result<Self, FormatViolation> {
        let min_required = if self.config.scheme_deck_min > 0 {
            self.config.scheme_deck_min
        } else {
            ARCHENEMY_MIN_SCHEME_DECK
        };
        if deck.total_cards() < min_required {
            return Err(FormatViolation::InvalidSchemeDeckSize {
                min_required,
                actual: deck.total_cards(),
            });
        }
        self.scheme_deck = Some(deck);
        Ok(self)
    }

    /// Attaches and validates a Planechase Planar deck (CR 901.3).
    pub fn with_planar_deck(mut self, deck: PlanarDeck) -> Result<Self, FormatViolation> {
        let min_required = if self.config.planar_deck_min > 0 {
            self.config.planar_deck_min
        } else {
            PLANECHASE_MIN_PLANAR_DECK
        };
        if deck.total_cards() < min_required {
            return Err(FormatViolation::InvalidPlanarDeckSize {
                min_required,
                actual: deck.total_cards(),
            });
        }
        self.planar_deck = Some(deck);
        Ok(self)
    }

    /// Validates per-player decks and required auxiliary decks for the configured format.
    pub fn validate_setup(&self, decks: &[FormatDeckInput]) -> Result<(), Vec<FormatViolation>> {
        let mut violations = Vec::new();
        let seated: BTreeSet<PlayerId> = self.config.seat_layout.seat_order().into_iter().collect();

        if decks.len() != seated.len() {
            violations.push(FormatViolation::InvalidSeatCount {
                format: self.config.format,
                expected: seated.len(),
                actual: decks.len(),
            });
        }

        let mut seen_deck_players = BTreeSet::new();
        for deck in decks {
            if !seated.contains(&deck.player) {
                violations.push(FormatViolation::UnseatedPlayerDeck {
                    player: deck.player,
                });
            }
            if !seen_deck_players.insert(deck.player) {
                violations.push(FormatViolation::DuplicatePlayer {
                    player: deck.player,
                });
            }
            if deck.deck_size != self.config.expected_deck_size {
                violations.push(FormatViolation::InvalidDeckSize {
                    format: self.config.format,
                    player: deck.player,
                    expected: self.config.expected_deck_size,
                    actual: deck.deck_size,
                });
            }

            if self.config.format == MultiplayerFormat::Oathbreaker {
                match &deck.oathbreaker {
                    None => violations.push(FormatViolation::InvalidOathbreakerDeck {
                        player: deck.player,
                        reason: "missing Oathbreaker + signature spell specification".to_owned(),
                    }),
                    Some(spec) => {
                        if spec.oathbreaker.as_str().trim().is_empty() {
                            violations.push(FormatViolation::InvalidOathbreakerDeck {
                                player: deck.player,
                                reason: "empty Oathbreaker card ID".to_owned(),
                            });
                        }
                        if spec.signature_spell.as_str().trim().is_empty() {
                            violations.push(FormatViolation::InvalidOathbreakerDeck {
                                player: deck.player,
                                reason: "empty signature spell card ID".to_owned(),
                            });
                        }
                        if spec.library_cards.len() != OATHBREAKER_LIBRARY_SIZE {
                            violations.push(FormatViolation::InvalidOathbreakerDeck {
                                player: deck.player,
                                reason: format!(
                                    "library must contain exactly {OATHBREAKER_LIBRARY_SIZE} cards, got {}",
                                    spec.library_cards.len()
                                ),
                            });
                        }
                    }
                }
            }
        }

        if self.config.format == MultiplayerFormat::Archenemy {
            match &self.scheme_deck {
                None => violations.push(FormatViolation::InvalidSchemeDeckSize {
                    min_required: ARCHENEMY_MIN_SCHEME_DECK,
                    actual: 0,
                }),
                Some(deck) if !deck.is_valid() => {
                    violations.push(FormatViolation::InvalidSchemeDeckSize {
                        min_required: ARCHENEMY_MIN_SCHEME_DECK,
                        actual: deck.total_cards(),
                    });
                }
                Some(_) => {}
            }
        }

        if self.config.format == MultiplayerFormat::Planechase {
            match &self.planar_deck {
                None => violations.push(FormatViolation::InvalidPlanarDeckSize {
                    min_required: PLANECHASE_MIN_PLANAR_DECK,
                    actual: 0,
                }),
                Some(deck) if !deck.is_valid() => {
                    violations.push(FormatViolation::InvalidPlanarDeckSize {
                        min_required: PLANECHASE_MIN_PLANAR_DECK,
                        actual: deck.total_cards(),
                    });
                }
                Some(_) => {}
            }
        }

        if violations.is_empty() {
            Ok(())
        } else {
            Err(violations)
        }
    }

    /// Initializes a headless [`GameState`] honoring format-specific starting life totals.
    pub fn init_game_state(&self) -> Result<GameState, CorpusError> {
        let players = self.config.seat_layout.seat_order();
        let mut state = GameState::new_game(self.config.format.base_format_rules(), players)?;
        for (&player_id, player_state) in &mut state.players {
            player_state.life = match self.config.format {
                MultiplayerFormat::Archenemy if self.config.seat_layout.is_archenemy(player_id) => {
                    ARCHENEMY_STARTING_LIFE
                }
                _ => self.config.starting_life,
            };
        }
        Ok(state)
    }

    /// Applies Two-Headed Giant damage to the shared team containing `target_player`
    /// and synchronizes both teammates' `GameState` life totals (CR 810.9).
    pub fn apply_2hg_damage(
        &mut self,
        state: &mut GameState,
        target_player: PlayerId,
        amount: u32,
    ) -> Result<i32, FormatViolation> {
        let team = self
            .shared_teams
            .iter_mut()
            .find(|team| team.contains(target_player))
            .ok_or(FormatViolation::MissingTeamForPlayer {
                player: target_player,
            })?;
        let new_life = team.apply_damage(amount);
        let team_lost = team.has_lost();
        for &member in &team.members {
            if let Some(player_state) = state.players.get_mut(&member) {
                player_state.life = new_life;
                if team_lost && player_state.status == PlayerStatus::Active {
                    player_state.status = PlayerStatus::Lost(LossReason::ZeroOrLessLife);
                    state.turn_order.mark_eliminated(member);
                }
            }
        }
        Ok(new_life)
    }

    /// Applies Two-Headed Giant poison counters to the shared team containing `target_player`
    /// and enforces the CR 810.9g 15-poison loss threshold.
    pub fn apply_2hg_poison(
        &mut self,
        state: &mut GameState,
        target_player: PlayerId,
        amount: u32,
    ) -> Result<u32, FormatViolation> {
        let team = self
            .shared_teams
            .iter_mut()
            .find(|team| team.contains(target_player))
            .ok_or(FormatViolation::MissingTeamForPlayer {
                player: target_player,
            })?;
        let new_poison = team.add_poison(amount);
        let lethal = new_poison >= team.poison_threshold;
        for &member in &team.members {
            if let Some(player_state) = state.players.get_mut(&member) {
                player_state.poison_counters = new_poison;
                if lethal && player_state.status == PlayerStatus::Active {
                    player_state.status = PlayerStatus::Lost(LossReason::LethalPoison);
                    state.turn_order.mark_eliminated(member);
                }
            }
        }
        Ok(new_poison)
    }

    /// Returns the subset of `candidates` within `source`'s effective range of influence.
    #[must_use]
    pub fn filter_targets_in_range(
        &self,
        source: PlayerId,
        candidates: &[PlayerId],
        eliminated: &BTreeSet<PlayerId>,
    ) -> Vec<PlayerId> {
        let reachable = self.config.seat_layout.players_in_range(source, eliminated);
        candidates
            .iter()
            .copied()
            .filter(|candidate| reachable.contains(candidate))
            .collect()
    }

    /// Validates that `target` lies within `source`'s effective range of influence (CR 801).
    pub fn validate_target(
        &self,
        source: PlayerId,
        target: PlayerId,
        eliminated: &BTreeSet<PlayerId>,
    ) -> Result<(), FormatViolation> {
        if self
            .config
            .seat_layout
            .can_target(source, target, eliminated)
        {
            Ok(())
        } else {
            Err(FormatViolation::OutOfRangeTarget {
                source_player: source,
                target,
                range: self.config.seat_layout.effective_range_for(source),
            })
        }
    }
}

fn group_seats_by_team(layout: &SeatLayout) -> BTreeMap<TeamId, Vec<PlayerId>> {
    let mut map: BTreeMap<TeamId, Vec<PlayerId>> = BTreeMap::new();
    for seat in &layout.seats {
        if let Some(team) = seat.team {
            map.entry(team).or_default().push(seat.player);
        }
    }
    map
}
