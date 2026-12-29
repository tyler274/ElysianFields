#![forbid(unsafe_code)]
//! Turn/phase state machine (CR 500-514), APNAP turn order, priority (CR 117),
//! and Arena-style Smart Auto-Pass policy.

use std::collections::BTreeSet;

use bevy::prelude::*;
use ef_mtg_rules::{
    BeginningStep, CombatStep, EndingStep, Phase, PlayerId, PriorityOutcome, TurnOrder,
};
use serde::{Deserialize, Serialize};

/// Coarse Bevy `States` enum representing the major MTG turn phase (CR 500).
#[derive(
    States,
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum TurnPhase {
    /// Beginning phase (CR 501): Untap, Upkeep, Draw.
    #[default]
    Beginning,
    /// Precombat main phase (CR 505).
    PrecombatMain,
    /// Combat phase (CR 506): Beginning of Combat through End of Combat.
    Combat,
    /// Postcombat main phase (CR 505).
    PostcombatMain,
    /// Ending phase (CR 512): End, Cleanup.
    Ending,
    /// Match concluded (one or zero active players remain).
    GameOver,
}

/// Fine-grained Bevy `States` enum covering all 12 CR 500-514 turn steps and phases.
#[derive(
    States,
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum TurnStep {
    /// Untap step (CR 502). No priority normally granted.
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
    /// Cleanup step (CR 514). No priority normally granted.
    Cleanup,
    /// Match concluded.
    GameOver,
}

impl TurnStep {
    /// Canonical sequence of the 12 normal turn steps in CR 500-514 order.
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

    /// Maps this fine-grained step to its parent [`TurnPhase`].
    #[must_use]
    pub const fn phase(self) -> TurnPhase {
        match self {
            Self::Untap | Self::Upkeep | Self::Draw => TurnPhase::Beginning,
            Self::PrecombatMain => TurnPhase::PrecombatMain,
            Self::BeginningOfCombat
            | Self::DeclareAttackers
            | Self::DeclareBlockers
            | Self::CombatDamage
            | Self::EndOfCombat => TurnPhase::Combat,
            Self::PostcombatMain => TurnPhase::PostcombatMain,
            Self::End | Self::Cleanup => TurnPhase::Ending,
            Self::GameOver => TurnPhase::GameOver,
        }
    }

    /// Converts from `ef_mtg_rules::Phase` for differential parity.
    #[must_use]
    pub const fn from_rules_phase(phase: Phase) -> Self {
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

    /// Converts to `ef_mtg_rules::Phase` (returns `None` for `GameOver`).
    #[must_use]
    pub const fn to_rules_phase(self) -> Option<Phase> {
        match self {
            Self::Untap => Some(Phase::Beginning(BeginningStep::Untap)),
            Self::Upkeep => Some(Phase::Beginning(BeginningStep::Upkeep)),
            Self::Draw => Some(Phase::Beginning(BeginningStep::Draw)),
            Self::PrecombatMain => Some(Phase::PrecombatMain),
            Self::BeginningOfCombat => Some(Phase::Combat(CombatStep::BeginningOfCombat)),
            Self::DeclareAttackers => Some(Phase::Combat(CombatStep::DeclareAttackers)),
            Self::DeclareBlockers => Some(Phase::Combat(CombatStep::DeclareBlockers)),
            Self::CombatDamage => Some(Phase::Combat(CombatStep::CombatDamage)),
            Self::EndOfCombat => Some(Phase::Combat(CombatStep::EndOfCombat)),
            Self::PostcombatMain => Some(Phase::PostcombatMain),
            Self::End => Some(Phase::Ending(EndingStep::End)),
            Self::Cleanup => Some(Phase::Ending(EndingStep::Cleanup)),
            Self::GameOver => None,
        }
    }

    /// Advances to the next step and reports whether a new turn starts.
    #[must_use]
    pub const fn next_step(self) -> (Self, bool) {
        match self {
            Self::Untap => (Self::Upkeep, false),
            Self::Upkeep => (Self::Draw, false),
            Self::Draw => (Self::PrecombatMain, false),
            Self::PrecombatMain => (Self::BeginningOfCombat, false),
            Self::BeginningOfCombat => (Self::DeclareAttackers, false),
            Self::DeclareAttackers => (Self::DeclareBlockers, false),
            Self::DeclareBlockers => (Self::CombatDamage, false),
            Self::CombatDamage => (Self::EndOfCombat, false),
            Self::EndOfCombat => (Self::PostcombatMain, false),
            Self::PostcombatMain => (Self::End, false),
            Self::End => (Self::Cleanup, false),
            Self::Cleanup => (Self::Untap, true),
            Self::GameOver => (Self::GameOver, false),
        }
    }

    /// Returns `true` if players normally receive priority in this step (CR 502.4, CR 514.3).
    #[must_use]
    pub const fn grants_normal_priority(self) -> bool {
        !matches!(self, Self::Untap | Self::Cleanup | Self::GameOver)
    }

    /// Returns `true` for main phases (`PrecombatMain` or `PostcombatMain`).
    #[must_use]
    pub const fn is_main_phase(self) -> bool {
        matches!(self, Self::PrecombatMain | Self::PostcombatMain)
    }
}

/// Bevy resource wrapping the authoritative APNAP turn order and active turn counter.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnOrderResource {
    /// Core rules-engine turn order.
    pub inner: TurnOrder,
    /// Current step mirror (kept synchronized with Bevy `State<TurnStep>`).
    pub current_step: TurnStep,
    /// Current phase mirror (kept synchronized with Bevy `State<TurnPhase>`).
    pub current_phase: TurnPhase,
    /// Winning player once the match reaches `TurnStep::GameOver`, if any.
    pub winner: Option<PlayerId>,
}

impl TurnOrderResource {
    /// Creates a new turn order resource starting at Turn 1 `PrecombatMain` or `Untap`.
    #[must_use]
    pub fn new(inner: TurnOrder, start_step: TurnStep) -> Self {
        Self {
            inner,
            current_step: start_step,
            current_phase: start_step.phase(),
            winner: None,
        }
    }

    /// Active player ID.
    #[must_use]
    pub fn active_player(&self) -> PlayerId {
        self.inner.active_player()
    }

    /// Current 1-based turn number.
    #[must_use]
    pub const fn turn_number(&self) -> u32 {
        self.inner.turn_number()
    }

    /// Non-eliminated players in APNAP order starting with the active player.
    #[must_use]
    pub fn apnap_order(&self) -> Vec<PlayerId> {
        self.inner.apnap_order()
    }

    /// Returns `true` if `player` is eliminated.
    #[must_use]
    pub fn is_eliminated(&self, player: PlayerId) -> bool {
        self.inner.is_eliminated(player)
    }

    /// Marks `player` eliminated.
    pub fn mark_eliminated(&mut self, player: PlayerId) {
        self.inner.mark_eliminated(player);
    }

    /// Advances to the next turn and updates the active player.
    pub fn advance_turn(&mut self) -> Option<PlayerId> {
        self.inner.advance_turn()
    }
}

/// Bevy resource tracking priority holder and consecutive pass count (CR 117).
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriorityState {
    /// Player currently holding priority, if any.
    pub holder: Option<PlayerId>,
    /// Number of consecutive passes since the last action or priority grant.
    pub consecutive_passes: usize,
    /// Whether the active step/stack requires advancing/resolving before next input.
    pub pending_resolve_or_advance: bool,
    /// Number of automatic passes executed under [`SmartAutoPassPolicy`].
    pub auto_passes_executed: u64,
}

impl PriorityState {
    /// Creates an empty priority state.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            holder: None,
            consecutive_passes: 0,
            pending_resolve_or_advance: false,
            auto_passes_executed: 0,
        }
    }

    /// Grants priority to the active player and resets consecutive passes.
    pub fn grant_to_active(&mut self, active_player: PlayerId) {
        self.holder = Some(active_player);
        self.consecutive_passes = 0;
        self.pending_resolve_or_advance = false;
    }

    /// Records a game action resetting consecutive pass tracking (CR 117.3c).
    pub fn record_action(&mut self) {
        self.consecutive_passes = 0;
        self.pending_resolve_or_advance = false;
    }

    /// Advances priority along `apnap_order` when the current holder passes.
    pub fn pass_priority(&mut self, apnap_order: &[PlayerId]) -> PriorityOutcome {
        if apnap_order.is_empty() {
            self.holder = None;
            self.consecutive_passes = 0;
            self.pending_resolve_or_advance = true;
            return PriorityOutcome::ResolveTopOrAdvanceStep;
        }
        let current_idx = self
            .holder
            .and_then(|current| apnap_order.iter().position(|&p| p == current))
            .unwrap_or(0);
        self.consecutive_passes = self.consecutive_passes.saturating_add(1);
        if self.consecutive_passes >= apnap_order.len() {
            self.holder = None;
            self.consecutive_passes = 0;
            self.pending_resolve_or_advance = true;
            return PriorityOutcome::ResolveTopOrAdvanceStep;
        }
        let next = apnap_order[(current_idx + 1) % apnap_order.len()];
        self.holder = Some(next);
        PriorityOutcome::NextPlayer(next)
    }
}

/// Arena-semantics Smart Auto-Pass policy.
///
/// When `enabled`, any player who currently holds priority and has **zero** legal non-pass
/// actions automatically passes priority (unless their seat holds an explicit stop on the
/// current step or `full_control` is enabled). Players with at least one legal play always
/// retain priority.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartAutoPassPolicy {
    /// Master toggle for automatic passing.
    pub enabled: bool,
    /// Per-seat full-control overrides preventing auto-pass even with zero legal plays.
    pub full_control_seats: BTreeSet<PlayerId>,
    /// Steps where players explicitly hold priority even with zero legal plays.
    pub stop_steps: BTreeSet<TurnStep>,
    /// Whether holding mana in pool suppresses auto-pass.
    pub hold_with_floating_mana: bool,
    /// Maximum auto-passes per single schedule cycle to prevent infinite loops.
    pub max_auto_passes_per_cycle: usize,
}

impl Default for SmartAutoPassPolicy {
    fn default() -> Self {
        Self {
            enabled: true,
            full_control_seats: BTreeSet::new(),
            stop_steps: BTreeSet::new(),
            hold_with_floating_mana: true,
            max_auto_passes_per_cycle: 16,
        }
    }
}

impl SmartAutoPassPolicy {
    /// Disabled auto-pass configuration (strict manual passing).
    #[must_use]
    pub fn disabled() -> Self {
        Self {
            enabled: false,
            ..Default::default()
        }
    }

    /// Returns `true` if `player` should auto-pass at `step`.
    #[must_use]
    pub fn should_auto_pass(
        &self,
        player: PlayerId,
        step: TurnStep,
        legal_action_count: usize,
        has_floating_mana: bool,
    ) -> bool {
        if !self.enabled {
            return false;
        }
        if self.full_control_seats.contains(&player) {
            return false;
        }
        if self.stop_steps.contains(&step) {
            return false;
        }
        if self.hold_with_floating_mana && has_floating_mana {
            return false;
        }
        legal_action_count == 0
    }
}

/// Advances an ECS [`TurnOrderResource`] and [`PriorityState`] by `steps` CR 500-514 steps,
/// matching `ef_mtg_rules::Phase::next_step` and `TurnOrder::advance_turn` bit-for-bit.
///
/// Returns the number of new turns started during the walk.
pub fn advance_ecs_turn_steps(
    turn: &mut TurnOrderResource,
    prio: &mut PriorityState,
    steps: usize,
) -> u32 {
    let mut turns_started = 0u32;
    for _ in 0..steps {
        let (next_step, new_turn) = turn.current_step.next_step();
        turn.current_step = next_step;
        turn.current_phase = next_step.phase();
        if new_turn {
            let _ = turn.advance_turn();
            turns_started = turns_started.saturating_add(1);
        }
        if next_step != TurnStep::GameOver {
            prio.grant_to_active(turn.active_player());
        }
    }
    turns_started
}
