//! 11-step interactive MTG Arena phase rail with per-seat stop pins and F2/F6 auto-pass.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// Canonical seat identifier for players around the tabletop.
pub type SeatId = u8;

/// The 11 interactive steps rendered on the Arena-style phase rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PhaseRailStep {
    Untap,
    Upkeep,
    Draw,
    Main1,
    BeginCombat,
    DeclareAttackers,
    DeclareBlockers,
    CombatDamage,
    Main2,
    EndStep,
    Cleanup,
}

impl PhaseRailStep {
    /// Ordered slice of all 11 phase rail steps.
    pub const ALL: [Self; 11] = [
        Self::Untap,
        Self::Upkeep,
        Self::Draw,
        Self::Main1,
        Self::BeginCombat,
        Self::DeclareAttackers,
        Self::DeclareBlockers,
        Self::CombatDamage,
        Self::Main2,
        Self::EndStep,
        Self::Cleanup,
    ];

    /// Zero-based position (`0..=10`) on the rail.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Untap => 0,
            Self::Upkeep => 1,
            Self::Draw => 2,
            Self::Main1 => 3,
            Self::BeginCombat => 4,
            Self::DeclareAttackers => 5,
            Self::DeclareBlockers => 6,
            Self::CombatDamage => 7,
            Self::Main2 => 8,
            Self::EndStep => 9,
            Self::Cleanup => 10,
        }
    }

    /// Resolves a zero-based index (`0..=10`) to a phase rail step.
    #[must_use]
    pub const fn from_index(idx: usize) -> Option<Self> {
        if idx < Self::ALL.len() {
            Some(Self::ALL[idx])
        } else {
            None
        }
    }

    /// Full UI label for accessibility and tooltips.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Untap => "Untap",
            Self::Upkeep => "Upkeep",
            Self::Draw => "Draw",
            Self::Main1 => "First Main",
            Self::BeginCombat => "Begin Combat",
            Self::DeclareAttackers => "Declare Attackers",
            Self::DeclareBlockers => "Declare Blockers",
            Self::CombatDamage => "Combat Damage",
            Self::Main2 => "Second Main",
            Self::EndStep => "End Step",
            Self::Cleanup => "Cleanup",
        }
    }

    /// Compact glyph/label for narrow desktop or mobile/Wasm rails.
    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Untap => "UT",
            Self::Upkeep => "UP",
            Self::Draw => "DR",
            Self::Main1 => "M1",
            Self::BeginCombat => "BC",
            Self::DeclareAttackers => "DA",
            Self::DeclareBlockers => "DB",
            Self::CombatDamage => "CD",
            Self::Main2 => "M2",
            Self::EndStep => "ES",
            Self::Cleanup => "CL",
        }
    }

    /// Whether this step belongs to the Combat Phase.
    #[must_use]
    pub const fn is_combat(self) -> bool {
        matches!(
            self,
            Self::BeginCombat | Self::DeclareAttackers | Self::DeclareBlockers | Self::CombatDamage
        )
    }

    /// Whether this step is a Main Phase.
    #[must_use]
    pub const fn is_main(self) -> bool {
        matches!(self, Self::Main1 | Self::Main2)
    }

    /// Whether players normally receive priority during this step (CR 502.4 / CR 514.3).
    #[must_use]
    pub const fn supports_priority(self) -> bool {
        !matches!(self, Self::Untap | Self::Cleanup)
    }

    /// Next step within the same turn, or `None` after `Cleanup`.
    #[must_use]
    pub const fn next(self) -> Option<Self> {
        Self::from_index(self.index() + 1)
    }

    /// Previous step within the same turn, or `None` before `Untap`.
    #[must_use]
    pub const fn prev(self) -> Option<Self> {
        if self.index() == 0 {
            None
        } else {
            Self::from_index(self.index() - 1)
        }
    }
}

/// Which turn ownership a phase stop pin applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StopPinScope {
    OwnTurn,
    OpponentTurn,
    Both,
}

/// Arena-style auto-pass mode bound to F2 / F6 / Ctrl hotkeys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
pub enum AutoPassMode {
    #[default]
    None,
    /// F2: pass until next pinned stop, meaningful response window, or stack trigger.
    PassUntilResponse,
    /// F6: pass priority for the remainder of the current turn.
    PassTurn,
    /// Hold full control at every priority-bearing step.
    FullControl,
}

/// Why `next_meaningful_stop()` resolved to a specific step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StopReason {
    PinnedStop,
    DefaultPhaseStop,
    FullControlStop,
    CleanupException,
    PendingStackOrTrigger,
}

/// Resolved target returned by `PhaseRailState::next_meaningful_stop`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextStop {
    pub step: PhaseRailStep,
    pub reason: StopReason,
    pub steps_ahead: u8,
}

/// Per-seat own-turn and opponent-turn stop pins.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatPhaseStops {
    pub own_stops: BTreeSet<PhaseRailStep>,
    pub opponent_stops: BTreeSet<PhaseRailStep>,
}

impl SeatPhaseStops {
    /// Sets or clears a stop pin for the given scope.
    pub fn set_pin(&mut self, step: PhaseRailStep, scope: StopPinScope, enabled: bool) {
        let apply = |set: &mut BTreeSet<PhaseRailStep>| {
            if enabled {
                let _ = set.insert(step);
            } else {
                let _ = set.remove(&step);
            }
        };
        match scope {
            StopPinScope::OwnTurn => apply(&mut self.own_stops),
            StopPinScope::OpponentTurn => apply(&mut self.opponent_stops),
            StopPinScope::Both => {
                apply(&mut self.own_stops);
                apply(&mut self.opponent_stops);
            }
        }
    }

    /// Checks whether a stop is pinned for the given turn relation.
    #[must_use]
    pub fn is_pinned(&self, step: PhaseRailStep, is_own_turn: bool) -> bool {
        if is_own_turn {
            self.own_stops.contains(&step)
        } else {
            self.opponent_stops.contains(&step)
        }
    }
}

/// Timeline progression state of a slot on the 11-step rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SlotTimeline {
    Passed,
    Active,
    Upcoming,
}

/// Which stop pins the viewer has attached to a phase rail slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SlotStopPin {
    None,
    Own,
    Opponent,
    Both,
}

/// Per-step visual state for rendering the 11-step phase rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseRailSlotView {
    pub step: PhaseRailStep,
    pub index: u8,
    pub timeline: SlotTimeline,
    pub stop_pin: SlotStopPin,
    pub auto_pass_highlight: AutoPassMode,
    pub is_next_stop: bool,
    pub has_priority_indicator: bool,
}

/// Authoritative state of the 11-step interactive phase rail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseRailState {
    pub turn_number: u32,
    pub active_seat: SeatId,
    pub priority_seat: SeatId,
    pub active_step: PhaseRailStep,
    pub stops: BTreeMap<SeatId, SeatPhaseStops>,
    pub auto_pass: BTreeMap<SeatId, AutoPassMode>,
    pub force_cleanup_stop: bool,
    pub has_pending_stack_or_trigger: bool,
}

impl PhaseRailState {
    /// Creates a new phase rail anchored to a turn, active player, priority holder, and step.
    #[must_use]
    pub fn new(
        turn_number: u32,
        active_seat: SeatId,
        priority_seat: SeatId,
        active_step: PhaseRailStep,
    ) -> Self {
        Self {
            turn_number,
            active_seat,
            priority_seat,
            active_step,
            stops: BTreeMap::new(),
            auto_pass: BTreeMap::new(),
            force_cleanup_stop: false,
            has_pending_stack_or_trigger: false,
        }
    }

    /// Sets or clears a stop pin for `seat` at `step`.
    pub fn set_stop_pin(
        &mut self,
        seat: SeatId,
        step: PhaseRailStep,
        scope: StopPinScope,
        enabled: bool,
    ) {
        self.stops
            .entry(seat)
            .or_default()
            .set_pin(step, scope, enabled);
    }

    /// Toggles a stop pin for `seat` at `step` and returns the new enabled state.
    pub fn toggle_stop_pin(
        &mut self,
        seat: SeatId,
        step: PhaseRailStep,
        scope: StopPinScope,
    ) -> bool {
        let entry = self.stops.entry(seat).or_default();
        let currently_on = match scope {
            StopPinScope::OwnTurn => entry.own_stops.contains(&step),
            StopPinScope::OpponentTurn => entry.opponent_stops.contains(&step),
            StopPinScope::Both => {
                entry.own_stops.contains(&step) && entry.opponent_stops.contains(&step)
            }
        };
        let next = !currently_on;
        entry.set_pin(step, scope, next);
        next
    }

    /// Returns whether `seat` has pinned a stop on `step` for the current turn owner.
    #[must_use]
    pub fn is_stop_pinned(&self, seat: SeatId, step: PhaseRailStep) -> bool {
        let is_own_turn = seat == self.active_seat;
        self.stops
            .get(&seat)
            .is_some_and(|s| s.is_pinned(step, is_own_turn))
    }

    /// Updates the auto-pass hotkey state for `seat`.
    pub fn set_auto_pass(&mut self, seat: SeatId, mode: AutoPassMode) {
        let _ = self.auto_pass.insert(seat, mode);
    }

    /// Queries the current auto-pass mode for `seat`.
    #[must_use]
    pub fn auto_pass_mode(&self, seat: SeatId) -> AutoPassMode {
        self.auto_pass.get(&seat).copied().unwrap_or_default()
    }

    /// Whether the F2 (Pass Until Response) highlight is active for `seat`.
    #[must_use]
    pub fn is_f2_highlighted(&self, seat: SeatId) -> bool {
        self.auto_pass_mode(seat) == AutoPassMode::PassUntilResponse
    }

    /// Whether the F6 (Pass Turn) highlight is active for `seat`.
    #[must_use]
    pub fn is_f6_highlighted(&self, seat: SeatId) -> bool {
        self.auto_pass_mode(seat) == AutoPassMode::PassTurn
    }

    /// Sets the CR 514.3a cleanup stop exception flag.
    pub fn set_force_cleanup_stop(&mut self, enabled: bool) {
        self.force_cleanup_stop = enabled;
    }

    /// Sets whether an unresolved stack object or trigger demands attention.
    pub fn set_pending_stack_or_trigger(&mut self, pending: bool) {
        self.has_pending_stack_or_trigger = pending;
    }

    /// Updates the current priority holder.
    pub fn set_priority_seat(&mut self, seat: SeatId) {
        self.priority_seat = seat;
    }

    /// Advances the rail by one step.
    ///
    /// Wrapping past `Cleanup` increments `turn_number`, switches `active_seat` and
    /// `priority_seat` to `next_active_seat`, clears per-turn `PassTurn` (F6) flags,
    /// and resets `force_cleanup_stop`.
    pub fn advance_step(&mut self, next_active_seat: SeatId) -> PhaseRailStep {
        if let Some(next) = self.active_step.next() {
            self.active_step = next;
            self.priority_seat = self.active_seat;
        } else {
            self.turn_number = self.turn_number.saturating_add(1);
            self.active_seat = next_active_seat;
            self.priority_seat = next_active_seat;
            self.active_step = PhaseRailStep::Untap;
            self.force_cleanup_stop = false;
            self.has_pending_stack_or_trigger = false;
            for mode in self.auto_pass.values_mut() {
                if *mode == AutoPassMode::PassTurn {
                    *mode = AutoPassMode::None;
                }
            }
        }
        self.active_step
    }

    /// Computes the next meaningful stop for `seat` on the remainder of the current turn.
    ///
    /// Rules:
    /// - If `has_pending_stack_or_trigger` is set and the seat is not in `PassTurn` (F6),
    ///   stops on the current step with `PendingStackOrTrigger`.
    /// - `PassTurn` (F6) returns `None` so the client auto-passes the rest of the turn.
    /// - `FullControl` stops at every upcoming priority-bearing step (plus `Cleanup` when
    ///   `force_cleanup_stop` is set).
    /// - `PassUntilResponse` (F2) stops only at explicitly pinned stops (or cleanup exception).
    /// - `None` (default) stops at pinned stops, cleanup exception, or Arena default stops
    ///   (`Main1`, `DeclareAttackers`, `DeclareBlockers`, `Main2`, `EndStep` on own turn;
    ///   `DeclareBlockers`, `EndStep` on opponent turns).
    #[must_use]
    pub fn next_meaningful_stop(&self, seat: SeatId) -> Option<NextStop> {
        let mode = self.auto_pass_mode(seat);
        if mode == AutoPassMode::PassTurn {
            return None;
        }
        if self.has_pending_stack_or_trigger {
            return Some(NextStop {
                step: self.active_step,
                reason: StopReason::PendingStackOrTrigger,
                steps_ahead: 0,
            });
        }

        let is_own_turn = seat == self.active_seat;
        let current_idx = self.active_step.index();
        for (idx, step) in PhaseRailStep::ALL
            .iter()
            .copied()
            .enumerate()
            .skip(current_idx + 1)
        {
            let ahead = u8::try_from(idx.saturating_sub(current_idx)).unwrap_or(u8::MAX);
            if step == PhaseRailStep::Cleanup && self.force_cleanup_stop {
                return Some(NextStop {
                    step,
                    reason: StopReason::CleanupException,
                    steps_ahead: ahead,
                });
            }
            if mode == AutoPassMode::FullControl {
                if step.supports_priority() {
                    return Some(NextStop {
                        step,
                        reason: StopReason::FullControlStop,
                        steps_ahead: ahead,
                    });
                }
                continue;
            }
            if self.is_stop_pinned(seat, step) {
                return Some(NextStop {
                    step,
                    reason: StopReason::PinnedStop,
                    steps_ahead: ahead,
                });
            }
            if mode == AutoPassMode::None && is_default_stop(step, is_own_turn) {
                return Some(NextStop {
                    step,
                    reason: StopReason::DefaultPhaseStop,
                    steps_ahead: ahead,
                });
            }
        }
        None
    }

    /// Produces a full 11-slot render view tailored to `viewer_seat`.
    #[must_use]
    pub fn rail_snapshot(&self, viewer_seat: SeatId) -> Vec<PhaseRailSlotView> {
        let active_idx = self.active_step.index();
        let next_stop = self.next_meaningful_stop(viewer_seat).map(|n| n.step);
        let auto_pass_highlight = self.auto_pass_mode(viewer_seat);
        let seat_stops = self.stops.get(&viewer_seat);

        PhaseRailStep::ALL
            .iter()
            .copied()
            .enumerate()
            .map(|(idx, step)| {
                let timeline = if idx < active_idx {
                    SlotTimeline::Passed
                } else if idx == active_idx {
                    SlotTimeline::Active
                } else {
                    SlotTimeline::Upcoming
                };
                let own_pin = seat_stops.is_some_and(|s| s.own_stops.contains(&step));
                let opponent_pin = seat_stops.is_some_and(|s| s.opponent_stops.contains(&step));
                let stop_pin = match (own_pin, opponent_pin) {
                    (true, true) => SlotStopPin::Both,
                    (true, false) => SlotStopPin::Own,
                    (false, true) => SlotStopPin::Opponent,
                    (false, false) => SlotStopPin::None,
                };
                PhaseRailSlotView {
                    step,
                    index: u8::try_from(idx).unwrap_or(0),
                    timeline,
                    stop_pin,
                    auto_pass_highlight,
                    is_next_stop: next_stop == Some(step),
                    has_priority_indicator: idx == active_idx && self.priority_seat == viewer_seat,
                }
            })
            .collect()
    }
}

const fn is_default_stop(step: PhaseRailStep, is_own_turn: bool) -> bool {
    if is_own_turn {
        matches!(
            step,
            PhaseRailStep::Main1
                | PhaseRailStep::DeclareAttackers
                | PhaseRailStep::DeclareBlockers
                | PhaseRailStep::Main2
                | PhaseRailStep::EndStep
        )
    } else {
        matches!(
            step,
            PhaseRailStep::DeclareBlockers | PhaseRailStep::EndStep
        )
    }
}
