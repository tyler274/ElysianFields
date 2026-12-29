//! MTG Arena-style priority hold modes, always-yield ability registry, and pause decision engine.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::StackUxError;
use crate::types::{SeatId, StackItemKind, StackItemSummary};

/// Priority hold mode exposed in the bottom-right Arena priority control pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum PriorityHoldMode {
    /// Standard smart-pass: pauses for opponent actions, combat choices, and active main phases.
    #[default]
    Normal,
    /// Holds priority at every window until the current phase/step ends, then reverts to `Normal`.
    FullControlThisPhase,
    /// Holds priority at every window across phases and turns until manually released.
    HoldFullControl,
    /// Auto-passes priority through stack items and non-stopped steps until turn ends.
    PassTurn,
}

/// Turn phases and steps for manual priority stops and phase transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PhaseId {
    Untap,
    Upkeep,
    Draw,
    FirstMain,
    BeginCombat,
    DeclareAttackers,
    DeclareBlockers,
    CombatDamage,
    EndCombat,
    SecondMain,
    EndStep,
    Cleanup,
}

impl PhaseId {
    /// Returns `true` for precombat and postcombat main phases.
    #[must_use]
    pub const fn is_main_phase(self) -> bool {
        matches!(self, Self::FirstMain | Self::SecondMain)
    }
}

/// Whether the player currently has legal instant-speed or combat decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum LegalActionAvailability {
    /// No legal actions available right now (auto-pass in Normal mode).
    #[default]
    NoActions,
    /// At least one instant, flash spell, or activated ability is legal.
    HasInstantSpeedAction,
    /// Combat attacker/blocker/assignment choice is currently available.
    HasCombatChoice,
}

/// Priority window context passed to [`should_pause_for_player`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriorityContext {
    pub viewer_seat: SeatId,
    pub active_seat: SeatId,
    pub phase: PhaseId,
    pub stack_top: Option<StackItemSummary>,
    pub legal_actions: LegalActionAvailability,
    pub just_cast_own_item: bool,
    pub mandatory_decision: bool,
}

/// Explicit explanation returned with every priority pause/pass decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PriorityStopReason {
    MandatoryDecision,
    FullControlActive,
    PhaseStopSet,
    CombatDecisionRequired,
    OpponentStackAction,
    TriggerPausedUnderResolveAllExcept,
    InstantSpeedActionAvailable,
    MainPhasePriorityWindow,
    AllMatchingAbilitiesYielded,
    ResolvedUnderExceptTriggers,
    PassTurnActive,
    AutoPassOwnStackItem,
    NoInstantSpeedActions,
}

/// Result of evaluating whether priority should pause for the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PriorityDecision {
    pub should_pause: bool,
    pub reason: PriorityStopReason,
    pub effective_mode: PriorityHoldMode,
}

impl PriorityDecision {
    const fn pause(reason: PriorityStopReason, effective_mode: PriorityHoldMode) -> Self {
        Self {
            should_pause: true,
            reason,
            effective_mode,
        }
    }

    const fn pass(reason: PriorityStopReason, effective_mode: PriorityHoldMode) -> Self {
        Self {
            should_pause: false,
            reason,
            effective_mode,
        }
    }
}

const fn default_true() -> bool {
    true
}

/// Per-player priority hold mode, always-yield ability keys, and phase stop pins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriorityPreferences {
    mode: PriorityHoldMode,
    always_yield_abilities: BTreeSet<String>,
    resolve_all_except_triggers: bool,
    #[serde(default = "default_true")]
    auto_pass_when_no_legal_moves: bool,
    phase_stops: BTreeSet<(SeatId, PhaseId)>,
}

impl Default for PriorityPreferences {
    fn default() -> Self {
        Self {
            mode: PriorityHoldMode::default(),
            always_yield_abilities: BTreeSet::new(),
            resolve_all_except_triggers: false,
            auto_pass_when_no_legal_moves: true,
            phase_stops: BTreeSet::new(),
        }
    }
}

impl PriorityPreferences {
    /// Creates default Arena-style preferences (`Normal`, auto-pass enabled, no yields, no pinned stops).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub const fn mode(&self) -> PriorityHoldMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: PriorityHoldMode) {
        self.mode = mode;
    }

    /// Resets `FullControlThisPhase` back to `Normal` when advancing phases.
    pub fn on_phase_advance(&mut self) {
        if self.mode == PriorityHoldMode::FullControlThisPhase {
            self.mode = PriorityHoldMode::Normal;
        }
    }

    /// Resets `PassTurn` and `FullControlThisPhase` back to `Normal` when a new turn begins.
    pub fn on_turn_advance(&mut self) {
        if matches!(
            self.mode,
            PriorityHoldMode::FullControlThisPhase | PriorityHoldMode::PassTurn
        ) {
            self.mode = PriorityHoldMode::Normal;
        }
    }

    #[must_use]
    pub fn always_yield_abilities(&self) -> &BTreeSet<String> {
        &self.always_yield_abilities
    }

    /// Adds an ability key to the always-yield set.
    pub fn yield_to_ability(
        &mut self,
        ability_key: impl Into<String>,
    ) -> Result<bool, StackUxError> {
        let key = ability_key.into();
        if key.trim().is_empty() {
            return Err(StackUxError::EmptyAbilityKey);
        }
        Ok(self.always_yield_abilities.insert(key))
    }

    /// Removes an ability key from the always-yield set.
    pub fn unyield_ability(&mut self, ability_key: &str) -> bool {
        self.always_yield_abilities.remove(ability_key)
    }

    /// Clears every entry in the always-yield set.
    pub fn clear_yields(&mut self) {
        self.always_yield_abilities.clear();
    }

    #[must_use]
    pub fn is_yielded(&self, ability_key: &str) -> bool {
        self.always_yield_abilities.contains(ability_key)
    }

    #[must_use]
    pub const fn resolve_all_except_triggers(&self) -> bool {
        self.resolve_all_except_triggers
    }

    pub fn set_resolve_all_except_triggers(&mut self, enabled: bool) {
        self.resolve_all_except_triggers = enabled;
    }

    /// Returns whether smart auto-pass skips priority when no meaningful legal moves exist.
    #[must_use]
    pub const fn auto_pass_when_no_legal_moves(&self) -> bool {
        self.auto_pass_when_no_legal_moves
    }

    /// Enables or disables smart auto-pass when no meaningful legal moves exist.
    pub fn set_auto_pass_when_no_legal_moves(&mut self, enabled: bool) {
        self.auto_pass_when_no_legal_moves = enabled;
    }

    /// Toggles smart auto-pass when no meaningful legal moves exist and returns the new value.
    pub fn toggle_auto_pass_when_no_legal_moves(&mut self) -> bool {
        self.auto_pass_when_no_legal_moves = !self.auto_pass_when_no_legal_moves;
        self.auto_pass_when_no_legal_moves
    }

    /// Toggles a manual phase stop on `(target_seat, phase)`. Returns `true` if now pinned.
    pub fn toggle_phase_stop(&mut self, target_seat: SeatId, phase: PhaseId) -> bool {
        let key = (target_seat, phase);
        if self.phase_stops.contains(&key) {
            self.phase_stops.remove(&key);
            false
        } else {
            self.phase_stops.insert(key);
            true
        }
    }

    #[must_use]
    pub fn has_phase_stop(&self, target_seat: SeatId, phase: PhaseId) -> bool {
        self.phase_stops.contains(&(target_seat, phase))
    }

    #[must_use]
    pub fn phase_stops(&self) -> &BTreeSet<(SeatId, PhaseId)> {
        &self.phase_stops
    }

    /// Evaluates the pure decision function using these preferences.
    #[must_use]
    pub fn should_pause(&self, ctx: &PriorityContext) -> PriorityDecision {
        should_pause_for_player(self, ctx)
    }
}

/// Pure, deterministic priority-pause decision function matching MTG Arena UX rules.
#[must_use]
pub fn should_pause_for_player(
    prefs: &PriorityPreferences,
    ctx: &PriorityContext,
) -> PriorityDecision {
    let mode = prefs.mode();

    // 1. Mandatory game decisions always pause (e.g., declare blockers, payment choice).
    if ctx.mandatory_decision {
        return PriorityDecision::pause(PriorityStopReason::MandatoryDecision, mode);
    }

    // 2. Full Control modes always hold priority at every legal window.
    if matches!(
        mode,
        PriorityHoldMode::FullControlThisPhase | PriorityHoldMode::HoldFullControl
    ) {
        return PriorityDecision::pause(PriorityStopReason::FullControlActive, mode);
    }

    // 3. Non-empty stack evaluation.
    if let Some(top) = &ctx.stack_top {
        // Explicit always-yield suppresses stops for matching abilities.
        if let Some(key) = &top.ability_key
            && prefs.is_yielded(key)
        {
            return PriorityDecision::pass(PriorityStopReason::AllMatchingAbilitiesYielded, mode);
        }

        // Resolve-all-except-triggers pauses on triggers (if player can respond), passes others.
        if prefs.resolve_all_except_triggers() {
            if top.kind == StackItemKind::TriggeredAbility {
                return match ctx.legal_actions {
                    LegalActionAvailability::NoActions => {
                        PriorityDecision::pass(PriorityStopReason::NoInstantSpeedActions, mode)
                    }
                    _ => PriorityDecision::pause(
                        PriorityStopReason::TriggerPausedUnderResolveAllExcept,
                        mode,
                    ),
                };
            }
            return PriorityDecision::pass(PriorityStopReason::ResolvedUnderExceptTriggers, mode);
        }

        // Pass Turn auto-passes stack items unless overridden above by Full Control.
        if mode == PriorityHoldMode::PassTurn {
            return PriorityDecision::pass(PriorityStopReason::PassTurnActive, mode);
        }

        // Normal mode: if no instant-speed action exists, never waste a stop.
        if ctx.legal_actions == LegalActionAvailability::NoActions {
            return PriorityDecision::pass(PriorityStopReason::NoInstantSpeedActions, mode);
        }

        // Auto-pass immediately after casting/activating your own item in Normal mode.
        if ctx.just_cast_own_item || top.controller_seat == ctx.viewer_seat {
            return PriorityDecision::pass(PriorityStopReason::AutoPassOwnStackItem, mode);
        }

        // Opponent spell or ability on stack while player can respond -> pause!
        return PriorityDecision::pause(PriorityStopReason::OpponentStackAction, mode);
    }

    // 4. Empty stack evaluation.
    if prefs.has_phase_stop(ctx.active_seat, ctx.phase) {
        return PriorityDecision::pause(PriorityStopReason::PhaseStopSet, mode);
    }

    if mode == PriorityHoldMode::PassTurn {
        return PriorityDecision::pass(PriorityStopReason::PassTurnActive, mode);
    }

    if ctx.legal_actions == LegalActionAvailability::HasCombatChoice {
        return PriorityDecision::pause(PriorityStopReason::CombatDecisionRequired, mode);
    }

    if ctx.legal_actions == LegalActionAvailability::NoActions {
        return PriorityDecision::pass(PriorityStopReason::NoInstantSpeedActions, mode);
    }

    if ctx.viewer_seat == ctx.active_seat && ctx.phase.is_main_phase() {
        return PriorityDecision::pause(PriorityStopReason::MainPhasePriorityWindow, mode);
    }

    PriorityDecision::pause(PriorityStopReason::InstantSpeedActionAvailable, mode)
}

/// Summary of meaningful legal moves available to a single seat at a priority window.
///
/// Pure mana abilities are intentionally excluded so tapping lands or mana rocks
/// alone never holds priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct LegalMovesSummary {
    pub playable_lands: usize,
    /// Castable spells across hand, command zone, exile, and graveyard.
    pub castable_spells: usize,
    /// Non-mana activated abilities (pure mana taps do not hold priority).
    pub non_mana_abilities: usize,
    /// Legal attackers (only counted during `DeclareAttackers`).
    pub legal_attackers: usize,
    /// Legal blockers (only counted during `DeclareBlockers`).
    pub legal_blockers: usize,
    /// Pending mandatory/interactive choice (scry, modal, target, trigger order, discard).
    pub pending_choice: bool,
}

impl LegalMovesSummary {
    /// Returns the total count of non-mana meaningful moves across all categories.
    #[must_use]
    pub const fn total_meaningful_moves(&self) -> usize {
        self.playable_lands
            .saturating_add(self.castable_spells)
            .saturating_add(self.non_mana_abilities)
            .saturating_add(self.legal_attackers)
            .saturating_add(self.legal_blockers)
    }
}

/// Pure per-seat decision matching MTG Arena smart auto-pass semantics.
///
/// Returns `true` only when `auto_pass_when_no_legal_moves` is enabled, the seat
/// is not in Full Control, no manual stop is pinned on the current step, no choice
/// is pending, and zero meaningful non-mana moves are available.
#[must_use]
pub fn should_auto_pass_priority(
    _seat: SeatId,
    prefs: &PriorityPreferences,
    current_step_pinned: bool,
    moves: &LegalMovesSummary,
) -> bool {
    if !prefs.auto_pass_when_no_legal_moves() {
        return false;
    }
    if matches!(
        prefs.mode(),
        PriorityHoldMode::FullControlThisPhase | PriorityHoldMode::HoldFullControl
    ) {
        return false;
    }
    if current_step_pinned || moves.pending_choice {
        return false;
    }
    if moves.total_meaningful_moves() > 0 {
        return false;
    }
    true
}

/// Per-seat priority state evaluated by [`next_seat_needing_priority`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeatPriorityCheck<'a> {
    pub seat: SeatId,
    pub prefs: &'a PriorityPreferences,
    pub current_step_pinned: bool,
    pub moves: LegalMovesSummary,
}

/// Evaluates seats in cyclic order starting at `start_seat` and returns the first
/// seat that does not auto-pass under its own preferences and legal moves.
///
/// Returns `None` if `seats` is empty or every seat auto-passes.
#[must_use]
pub fn next_seat_needing_priority(
    seats: &[SeatPriorityCheck<'_>],
    start_seat: SeatId,
) -> Option<SeatId> {
    if seats.is_empty() {
        return None;
    }
    let start_idx = seats
        .iter()
        .position(|entry| entry.seat == start_seat)
        .unwrap_or(0);
    for offset in 0..seats.len() {
        let entry = &seats[(start_idx + offset) % seats.len()];
        if !should_auto_pass_priority(
            entry.seat,
            entry.prefs,
            entry.current_step_pinned,
            &entry.moves,
        ) {
            return Some(entry.seat);
        }
    }
    None
}
