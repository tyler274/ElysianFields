//! Core types for Best-of-3 sideboarding, match scoring, and deck snapshots.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// Player seat identifier in a Best-of-3 match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatId {
    /// First seat (Player A).
    SeatA,
    /// Second seat (Player B).
    SeatB,
}

impl SeatId {
    /// Returns the opposing seat.
    #[must_use]
    pub const fn opponent(self) -> Self {
        match self {
            Self::SeatA => Self::SeatB,
            Self::SeatB => Self::SeatA,
        }
    }

    /// Returns both seats in deterministic order.
    #[must_use]
    pub const fn all() -> [Self; 2] {
        [Self::SeatA, Self::SeatB]
    }
}

impl fmt::Display for SeatId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SeatA => f.write_str("SeatA"),
            Self::SeatB => f.write_str("SeatB"),
        }
    }
}

/// Core card supertype relevant to deck legality.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardSupertype {
    /// Basic supertype (exempt from the 4-copy limit on lands).
    Basic,
    /// Legendary supertype.
    Legendary,
    /// Snow supertype.
    Snow,
}

/// Core card type relevant to companion restrictions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardType {
    /// Artifact permanent.
    Artifact,
    /// Battle permanent.
    Battle,
    /// Creature permanent.
    Creature,
    /// Enchantment permanent.
    Enchantment,
    /// Instant spell.
    Instant,
    /// Land permanent.
    Land,
    /// Planeswalker permanent.
    Planeswalker,
    /// Sorcery spell.
    Sorcery,
    /// Kindred card type.
    Kindred,
}

impl CardType {
    /// Returns `true` if this card type represents a permanent card.
    #[must_use]
    pub const fn is_permanent(self) -> bool {
        matches!(
            self,
            Self::Artifact
                | Self::Battle
                | Self::Creature
                | Self::Enchantment
                | Self::Land
                | Self::Planeswalker
        )
    }
}

/// Minimal card metadata required for Bo3 deck legality and companion checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardMeta {
    /// Exact canonical card name.
    pub name: String,
    /// Printed mana cost string (e.g. `"{1}{R}{R}"`, `"{2}{B/G}"`, `""` for lands).
    pub mana_cost: String,
    /// Mana value (converted mana cost).
    pub mana_value: u32,
    /// Card supertypes (e.g. Basic, Legendary, Snow).
    pub supertypes: Vec<CardSupertype>,
    /// Card types (e.g. Creature, Land, Instant).
    pub card_types: Vec<CardType>,
    /// Creature subtypes (e.g. `"Cat"`, `"Elemental"`, `"Human"`).
    pub subtypes: Vec<String>,
    /// Whether the card explicitly allows any number of copies in a deck.
    pub allow_any_number: bool,
    /// Whether the card has an activated ability (including mana abilities) for Zirda checks.
    pub has_activated_ability: bool,
}

impl CardMeta {
    /// Builds metadata for a basic land with an activated mana ability.
    #[must_use]
    pub fn basic_land(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            mana_cost: String::new(),
            mana_value: 0,
            supertypes: vec![CardSupertype::Basic],
            card_types: vec![CardType::Land],
            subtypes: Vec::new(),
            allow_any_number: false,
            has_activated_ability: true,
        }
    }

    /// Builds metadata for a non-basic land.
    #[must_use]
    pub fn land(name: impl Into<String>, has_activated_ability: bool) -> Self {
        Self {
            name: name.into(),
            mana_cost: String::new(),
            mana_value: 0,
            supertypes: Vec::new(),
            card_types: vec![CardType::Land],
            subtypes: Vec::new(),
            allow_any_number: false,
            has_activated_ability,
        }
    }

    /// Builds metadata for a nonland spell or permanent.
    #[must_use]
    pub fn spell(
        name: impl Into<String>,
        mana_cost: impl Into<String>,
        mana_value: u32,
        card_types: Vec<CardType>,
        subtypes: Vec<&str>,
    ) -> Self {
        Self {
            name: name.into(),
            mana_cost: mana_cost.into(),
            mana_value,
            supertypes: Vec::new(),
            card_types,
            subtypes: subtypes.into_iter().map(str::to_owned).collect(),
            allow_any_number: false,
            has_activated_ability: false,
        }
    }

    /// Marks this card as having an activated ability (for Zirda validation).
    #[must_use]
    pub const fn with_activated_ability(mut self) -> Self {
        self.has_activated_ability = true;
        self
    }

    /// Marks this card as legendary.
    #[must_use]
    pub fn with_legendary(mut self) -> Self {
        if !self.supertypes.contains(&CardSupertype::Legendary) {
            self.supertypes.push(CardSupertype::Legendary);
        }
        self
    }

    /// Marks this card as exempt from the 4-copy limit.
    #[must_use]
    pub const fn with_allow_any_number(mut self) -> Self {
        self.allow_any_number = true;
        self
    }

    /// Returns `true` if this card is a basic land.
    #[must_use]
    pub fn is_basic_land(&self) -> bool {
        self.supertypes.contains(&CardSupertype::Basic) && self.card_types.contains(&CardType::Land)
    }

    /// Returns `true` if this card is exempt from the 4-copy deckbuilding limit.
    #[must_use]
    pub fn is_copy_limit_exempt(&self) -> bool {
        self.allow_any_number || self.is_basic_land()
    }

    /// Returns `true` if this card is a land card.
    #[must_use]
    pub fn is_land(&self) -> bool {
        self.card_types.contains(&CardType::Land)
    }

    /// Returns `true` if this card is a permanent card.
    #[must_use]
    pub fn is_permanent(&self) -> bool {
        self.card_types.iter().any(|t| t.is_permanent())
    }

    /// Returns `true` if this card is a creature card.
    #[must_use]
    pub fn is_creature(&self) -> bool {
        self.card_types.contains(&CardType::Creature)
    }
}

/// A deterministic decklist snapshot using ordered maps for stable JSON and digests.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DeckPool {
    /// Mainboard card counts keyed by canonical card name.
    pub mainboard: BTreeMap<String, u32>,
    /// Sideboard card counts keyed by canonical card name.
    pub sideboard: BTreeMap<String, u32>,
    /// Optional declared Companion (must reside in `sideboard`).
    pub companion: Option<String>,
}

impl DeckPool {
    /// Creates a new `DeckPool` with zero-count entries stripped.
    #[must_use]
    pub fn new(
        mainboard: BTreeMap<String, u32>,
        sideboard: BTreeMap<String, u32>,
        companion: Option<String>,
    ) -> Self {
        let mainboard = mainboard
            .into_iter()
            .filter(|(_, count)| *count > 0)
            .collect();
        let sideboard = sideboard
            .into_iter()
            .filter(|(_, count)| *count > 0)
            .collect();
        Self {
            mainboard,
            sideboard,
            companion,
        }
    }

    /// Total number of cards in the mainboard.
    #[must_use]
    pub fn mainboard_count(&self) -> u32 {
        self.mainboard
            .values()
            .copied()
            .fold(0u32, u32::saturating_add)
    }

    /// Total number of cards in the sideboard.
    #[must_use]
    pub fn sideboard_count(&self) -> u32 {
        self.sideboard
            .values()
            .copied()
            .fold(0u32, u32::saturating_add)
    }

    /// Combined card multiset across mainboard and sideboard.
    #[must_use]
    pub fn combined_multiset(&self) -> BTreeMap<String, u32> {
        let mut combined = self.mainboard.clone();
        for (card, count) in &self.sideboard {
            let entry = combined.entry(card.clone()).or_insert(0);
            *entry = entry.saturating_add(*count);
        }
        combined
    }
}

/// Reversible sideboard transaction recorded in a seat's undo stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SideboardOp {
    /// Moved cards from sideboard into mainboard.
    SwapIn {
        /// Card moved in.
        card: String,
        /// Number of copies moved.
        count: u32,
    },
    /// Moved cards from mainboard into sideboard.
    SwapOut {
        /// Card moved out.
        card: String,
        /// Number of copies moved.
        count: u32,
    },
    /// Atomically swapped cards out of mainboard and into mainboard.
    SwapPair {
        /// Card moved from mainboard to sideboard.
        out_card: String,
        /// Card moved from sideboard to mainboard.
        in_card: String,
        /// Number of copies swapped each way.
        count: u32,
    },
    /// Changed declared companion from `previous` to `next`.
    SetCompanion {
        /// Previously declared companion.
        previous: Option<String>,
        /// Newly declared companion.
        next: Option<String>,
    },
    /// Snapshot saved prior to a bulk reset so undo restores the prior edits.
    RestoreSnapshot {
        /// Deck snapshot before reset.
        previous: DeckPool,
    },
}

/// Signed delta for a card relative to the registered Game-1 decklist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardDelta {
    /// Canonical card name.
    pub card: String,
    /// Quantity in registered Game-1 list.
    pub registered: u32,
    /// Quantity in current list.
    pub current: u32,
}

/// Result of comparing a player's current list to their registered Game-1 list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckDiffReport {
    /// Whether mainboard, sideboard, and companion exactly match Game 1 registration.
    pub is_exact_match: bool,
    /// Differences in the mainboard.
    pub mainboard_deltas: Vec<CardDelta>,
    /// Differences in the sideboard.
    pub sideboard_deltas: Vec<CardDelta>,
    /// Companion change if different from registration (`(registered, current)`).
    pub companion_change: Option<(Option<String>, Option<String>)>,
}

/// Choice made by the Play/Draw chooser before a game begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayDrawChoice {
    /// Chooser takes the first turn.
    Play,
    /// Chooser lets the opponent take the first turn.
    Draw,
}

/// Outcome of a single completed game in a Bo3 match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GameOutcomeKind {
    /// One seat won the game.
    Win {
        /// Winning seat.
        winner: SeatId,
    },
    /// The game ended in a draw.
    Draw,
}

/// Recorded history entry for one game in a Bo3 match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameResult {
    /// Game number (1, 2, 3, or higher if drawn games occurred).
    pub game_number: u8,
    /// Game outcome (Win or Draw).
    pub outcome: GameOutcomeKind,
    /// Seat that started the game on the play.
    pub starting_player: SeatId,
    /// Number of turns completed.
    pub turns: u32,
    /// Short human-readable reason (e.g. `"Combat damage"`, `"Concession"`).
    pub reason: String,
}

/// Phase of the Best-of-3 match state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub enum Bo3Phase {
    /// Both seats may edit sideboards until submitting or until the 120s timer expires.
    Sideboarding {
        /// Upcoming game number being sideboarded for.
        upcoming_game: u8,
    },
    /// Waiting for the authorized seat to choose Play or Draw.
    PlayDrawChoice {
        /// Upcoming game number.
        upcoming_game: u8,
        /// Seat allowed to choose Play or Draw.
        chooser: SeatId,
    },
    /// Both sideboards are locked and Play/Draw is chosen; ready to launch the game.
    ReadyToPlayGame {
        /// Active game number.
        game_number: u8,
        /// Seat taking the first turn.
        starting_player: SeatId,
    },
    /// Match has concluded (first seat to 2 game wins).
    MatchComplete {
        /// Match winner.
        winner: SeatId,
    },
}

/// Compact snapshot of the Bo3 match scoreboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchScoreSnapshot {
    /// Wins by `SeatA`.
    pub wins_seat_a: u8,
    /// Wins by `SeatB`.
    pub wins_seat_b: u8,
    /// Number of drawn games.
    pub draws: u8,
    /// Current or next game number.
    pub current_game: u8,
    /// Current Bo3 phase.
    pub phase: Bo3Phase,
    /// Remaining sideboard countdown milliseconds (0 outside sideboarding or on expiry).
    pub timer_remaining_ms: u64,
    /// Recorded completed games.
    pub games: Vec<GameResult>,
}

/// Deterministic event emitted by controller transitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum SideboardEvent {
    /// A seat swapped cards between sideboard and mainboard.
    TransactionApplied {
        /// Seat performing the edit.
        seat: SeatId,
        /// Applied operation.
        op: SideboardOp,
    },
    /// A seat undid its most recent sideboard edit.
    TransactionUndone {
        /// Seat performing the undo.
        seat: SeatId,
        /// Reverted operation.
        reverted: SideboardOp,
    },
    /// A seat reset its deck back to the registered Game-1 list.
    ResetToRegistered {
        /// Seat reset.
        seat: SeatId,
    },
    /// A seat manually submitted a legal decklist.
    Submitted {
        /// Seat submitting.
        seat: SeatId,
        /// Game number locked in.
        game_number: u8,
    },
    /// A seat was automatically submitted when the 120s timer expired.
    AutoSubmitted {
        /// Seat auto-submitted.
        seat: SeatId,
        /// Game number locked in.
        game_number: u8,
        /// Whether the deck was reverted to the registered Game-1 list due to illegality.
        reverted_to_registered: bool,
        /// Short diagnostic reason.
        reason: String,
    },
    /// Phase transitioned to Play/Draw selection.
    PlayDrawRequested {
        /// Upcoming game number.
        upcoming_game: u8,
        /// Seat authorized to choose Play or Draw.
        chooser: SeatId,
    },
    /// Play/Draw choice was locked in.
    PlayDrawChosen {
        /// Upcoming game number.
        game_number: u8,
        /// Seat that made the choice.
        chooser: SeatId,
        /// Choice selected.
        choice: PlayDrawChoice,
        /// Seat taking the first turn.
        starting_player: SeatId,
    },
    /// A game result was recorded into the match score.
    GameRecorded {
        /// Recorded result.
        result: GameResult,
        /// Updated wins for SeatA.
        wins_seat_a: u8,
        /// Updated wins for SeatB.
        wins_seat_b: u8,
        /// Updated draw count.
        draws: u8,
    },
    /// Match finished with a first-to-2 winner.
    MatchCompleted {
        /// Match winner.
        winner: SeatId,
        /// Final wins for SeatA.
        wins_seat_a: u8,
        /// Final wins for SeatB.
        wins_seat_b: u8,
        /// Final draw count.
        draws: u8,
    },
    /// Sideboarding phase opened for the next game.
    SideboardingOpened {
        /// Upcoming game number.
        upcoming_game: u8,
        /// Fresh timer duration in milliseconds.
        timer_ms: u64,
    },
}
