//! Bevy `States` definitions for top-level tabletop screens and the 12 MTG turn steps.

use std::fmt;

use bevy::state::state::States;
use ef_commander_live_session::SessionPhase;
use ef_mtg_rules::{BeginningStep, CombatStep, EndingStep, Phase};
use serde::{Deserialize, Serialize};

/// Top-level screen state machine for the unified Elysian Fields Bevy client.
#[derive(
    States,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum TabletopScreenState {
    /// Entry landing screen and quick-play launcher.
    #[default]
    MainMenu,
    /// Deck construction, import, and legality inspection view.
    Deckbuilder,
    /// Pre-game Rule-0 pod lobby and ruleset negotiation screen.
    LobbyRule0,
    /// Opening hand London Mulligan decision screen.
    Mulligan,
    /// Active rules-enforced tabletop match view.
    InMatch,
    /// Guided mono-color and mechanics Color Challenge track.
    ColorChallenge,
    /// Post-match summary, standings, and replay launcher.
    MatchSummary,
}

impl TabletopScreenState {
    /// Canonical ordered list of all screen states.
    pub const ALL: [Self; 7] = [
        Self::MainMenu,
        Self::Deckbuilder,
        Self::LobbyRule0,
        Self::Mulligan,
        Self::InMatch,
        Self::ColorChallenge,
        Self::MatchSummary,
    ];

    /// Short human-readable label suitable for HUD headings and accessibility announcements.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::MainMenu => "Main Menu",
            Self::Deckbuilder => "Deckbuilder",
            Self::LobbyRule0 => "Rule 0 Lobby",
            Self::Mulligan => "Mulligan",
            Self::InMatch => "In Match",
            Self::ColorChallenge => "Color Challenge",
            Self::MatchSummary => "Match Summary",
        }
    }

    /// Returns `true` when gameplay turn steps and card interactions are active.
    #[must_use]
    pub const fn is_active_tabletop(self) -> bool {
        matches!(self, Self::Mulligan | Self::InMatch | Self::ColorChallenge)
    }
}

impl fmt::Display for TabletopScreenState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

impl From<SessionPhase> for TabletopScreenState {
    fn from(value: SessionPhase) -> Self {
        match value {
            SessionPhase::Mulligan => Self::Mulligan,
            SessionPhase::ActiveGame => Self::InMatch,
            SessionPhase::GameOver { .. } => Self::MatchSummary,
        }
    }
}

/// All 12 discrete steps and step-less phases of a normal MTG turn (CR 500–514) as a Bevy `State`.
#[derive(
    States,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum TurnStepState {
    /// Untap step (CR 502).
    #[default]
    Untap,
    /// Upkeep step (CR 503).
    Upkeep,
    /// Draw step (CR 504).
    Draw,
    /// Precombat main phase (CR 505).
    PrecombatMain,
    /// Beginning of combat step (CR 507).
    BeginningOfCombat,
    /// Declare attackers step (CR 508).
    DeclareAttackers,
    /// Declare blockers step (CR 509).
    DeclareBlockers,
    /// Combat damage step (CR 510).
    CombatDamage,
    /// End of combat step (CR 511).
    EndOfCombat,
    /// Postcombat main phase (CR 505).
    PostcombatMain,
    /// End step (CR 513).
    End,
    /// Cleanup step (CR 514).
    Cleanup,
}

impl TurnStepState {
    /// Canonical sequence of all 12 turn steps in CR 500–514 order.
    pub const ALL_IN_ORDER: [Self; 12] = [
        Self::Untap,
        Self::Upkeep,
        Self::Draw,
        Self::PrecombatMain,
        Self::BeginningOfCombat,
        Self::DeclareAttackers,
        Self::DeclareBlockers,
        Self::CombatDamage,
        Self::EndOfCombat,
        Self::PostcombatMain,
        Self::End,
        Self::Cleanup,
    ];

    /// Advances to the next step, returning `true` when wrapping from `Cleanup` to a new turn's `Untap`.
    #[must_use]
    pub const fn next_step(self) -> (Self, bool) {
        let phase: Phase = self.to_phase();
        let (next, wrapped) = phase.next_step();
        (Self::from_phase(next), wrapped)
    }

    /// Converts this Bevy state to the matching [`ef_mtg_rules::Phase`].
    #[must_use]
    pub const fn to_phase(self) -> Phase {
        match self {
            Self::Untap => Phase::Beginning(BeginningStep::Untap),
            Self::Upkeep => Phase::Beginning(BeginningStep::Upkeep),
            Self::Draw => Phase::Beginning(BeginningStep::Draw),
            Self::PrecombatMain => Phase::PrecombatMain,
            Self::BeginningOfCombat => Phase::Combat(CombatStep::BeginningOfCombat),
            Self::DeclareAttackers => Phase::Combat(CombatStep::DeclareAttackers),
            Self::DeclareBlockers => Phase::Combat(CombatStep::DeclareBlockers),
            Self::CombatDamage => Phase::Combat(CombatStep::CombatDamage),
            Self::EndOfCombat => Phase::Combat(CombatStep::EndOfCombat),
            Self::PostcombatMain => Phase::PostcombatMain,
            Self::End => Phase::Ending(EndingStep::End),
            Self::Cleanup => Phase::Ending(EndingStep::Cleanup),
        }
    }

    /// Converts an [`ef_mtg_rules::Phase`] into the matching Bevy state.
    #[must_use]
    pub const fn from_phase(phase: Phase) -> Self {
        match phase {
            Phase::Beginning(BeginningStep::Untap) => Self::Untap,
            Phase::Beginning(BeginningStep::Upkeep) => Self::Upkeep,
            Phase::Beginning(BeginningStep::Draw) => Self::Draw,
            Phase::PrecombatMain => Self::PrecombatMain,
            Phase::Combat(CombatStep::BeginningOfCombat) => Self::BeginningOfCombat,
            Phase::Combat(CombatStep::DeclareAttackers) => Self::DeclareAttackers,
            Phase::Combat(CombatStep::DeclareBlockers) => Self::DeclareBlockers,
            Phase::Combat(CombatStep::CombatDamage) => Self::CombatDamage,
            Phase::Combat(CombatStep::EndOfCombat) => Self::EndOfCombat,
            Phase::PostcombatMain => Self::PostcombatMain,
            Phase::Ending(EndingStep::End) => Self::End,
            Phase::Ending(EndingStep::Cleanup) => Self::Cleanup,
        }
    }

    /// Returns `true` if players normally receive priority in this step (CR 502.4, CR 514.3).
    #[must_use]
    pub const fn grants_normal_priority(self) -> bool {
        self.to_phase().grants_normal_priority()
    }

    /// Short human-readable step label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Untap => "Untap",
            Self::Upkeep => "Upkeep",
            Self::Draw => "Draw",
            Self::PrecombatMain => "Precombat Main",
            Self::BeginningOfCombat => "Beginning of Combat",
            Self::DeclareAttackers => "Declare Attackers",
            Self::DeclareBlockers => "Declare Blockers",
            Self::CombatDamage => "Combat Damage",
            Self::EndOfCombat => "End of Combat",
            Self::PostcombatMain => "Postcombat Main",
            Self::End => "End",
            Self::Cleanup => "Cleanup",
        }
    }

    /// Zero-based index inside [`Self::ALL_IN_ORDER`].
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Untap => 0,
            Self::Upkeep => 1,
            Self::Draw => 2,
            Self::PrecombatMain => 3,
            Self::BeginningOfCombat => 4,
            Self::DeclareAttackers => 5,
            Self::DeclareBlockers => 6,
            Self::CombatDamage => 7,
            Self::EndOfCombat => 8,
            Self::PostcombatMain => 9,
            Self::End => 10,
            Self::Cleanup => 11,
        }
    }
}

impl fmt::Display for TurnStepState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

impl From<Phase> for TurnStepState {
    fn from(value: Phase) -> Self {
        Self::from_phase(value)
    }
}

impl From<TurnStepState> for Phase {
    fn from(value: TurnStepState) -> Self {
        value.to_phase()
    }
}
