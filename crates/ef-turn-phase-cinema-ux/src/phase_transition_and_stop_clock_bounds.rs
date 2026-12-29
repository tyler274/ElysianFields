//! Pure-integer 12-step MTG CR 500 turn FSM transitions, LIFO extra-turn stack cap
//! (CR 500.7), skip-phase flags, and reduced-motion zero-delay transition clock.
//!
//! Reuses [`PhaseRailStep`] from [`crate::phase_rail`] and [`crate::digest::fnv1a_64`].
//! Zero floats, zero unordered maps, zero-Bevy, `wasm32`-clean, and strictly deterministic.

use serde::{Deserialize, Serialize};

use crate::digest::fnv1a_64;
use crate::phase_rail::PhaseRailStep;

/// Exact number of steps in the MTG CR 500 turn structure (3 + 1 + 5 + 1 + 2).
pub const MTG_TURN_STEP_COUNT: usize = 12;

/// Maximum queued extra turns allowed in the LIFO extra-turn stack (CR 500.7).
pub const MAX_EXTRA_TURN_QUEUE: usize = 8;

/// Maximum transition animation duration under standard motion (milliseconds).
pub const MAX_STANDARD_TRANSITION_MS: u32 = 800;

/// Transition animation duration enforced when `reduced_motion == true`.
pub const REDUCED_MOTION_TRANSITION_MS: u32 = 0;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const TURN_PHASE_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Exact 12-step MTG Comprehensive Rules turn structure (CR 500.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MtgTurnStep12 {
    Untap,
    Upkeep,
    Draw,
    Main1,
    BeginningOfCombat,
    DeclareAttackers,
    DeclareBlockers,
    CombatDamage,
    EndOfCombat,
    Main2,
    EndStep,
    Cleanup,
}

impl MtgTurnStep12 {
    /// Ordered slice of all 12 turn steps.
    pub const ALL: [Self; MTG_TURN_STEP_COUNT] = [
        Self::Untap,
        Self::Upkeep,
        Self::Draw,
        Self::Main1,
        Self::BeginningOfCombat,
        Self::DeclareAttackers,
        Self::DeclareBlockers,
        Self::CombatDamage,
        Self::EndOfCombat,
        Self::Main2,
        Self::EndStep,
        Self::Cleanup,
    ];

    /// Zero-based index (`0..12`).
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Untap => 0,
            Self::Upkeep => 1,
            Self::Draw => 2,
            Self::Main1 => 3,
            Self::BeginningOfCombat => 4,
            Self::DeclareAttackers => 5,
            Self::DeclareBlockers => 6,
            Self::CombatDamage => 7,
            Self::EndOfCombat => 8,
            Self::Main2 => 9,
            Self::EndStep => 10,
            Self::Cleanup => 11,
        }
    }

    /// Resolves a zero-based index (`0..12`) to a turn step.
    #[must_use]
    pub const fn from_index(idx: usize) -> Option<Self> {
        if idx < MTG_TURN_STEP_COUNT {
            Some(Self::ALL[idx])
        } else {
            None
        }
    }

    /// Bit flag corresponding to this step in [`SkipPhaseFlags`].
    #[must_use]
    pub const fn phase_bit(self) -> u16 {
        1u16 << self.index()
    }

    /// Returns the next step in the 12-step cycle.
    #[must_use]
    pub const fn next_step(self) -> Self {
        Self::ALL[(self.index() + 1) % MTG_TURN_STEP_COUNT]
    }

    /// Projects the 12-step CR FSM onto the existing 11-step UI [`PhaseRailStep`].
    #[must_use]
    pub const fn to_phase_rail_step(self) -> PhaseRailStep {
        match self {
            Self::Untap => PhaseRailStep::Untap,
            Self::Upkeep => PhaseRailStep::Upkeep,
            Self::Draw => PhaseRailStep::Draw,
            Self::Main1 => PhaseRailStep::Main1,
            Self::BeginningOfCombat => PhaseRailStep::BeginCombat,
            Self::DeclareAttackers => PhaseRailStep::DeclareAttackers,
            Self::DeclareBlockers => PhaseRailStep::DeclareBlockers,
            Self::CombatDamage | Self::EndOfCombat => PhaseRailStep::CombatDamage,
            Self::Main2 => PhaseRailStep::Main2,
            Self::EndStep => PhaseRailStep::EndStep,
            Self::Cleanup => PhaseRailStep::Cleanup,
        }
    }

    /// True if players normally receive priority during this step (CR 502.4 / 514.3).
    #[must_use]
    pub const fn gives_priority_by_default(self) -> bool {
        !matches!(self, Self::Untap | Self::Cleanup)
    }

    /// True for all five Combat phase steps (CR 506-511).
    #[must_use]
    pub const fn is_combat(self) -> bool {
        matches!(
            self,
            Self::BeginningOfCombat
                | Self::DeclareAttackers
                | Self::DeclareBlockers
                | Self::CombatDamage
                | Self::EndOfCombat
        )
    }
}

/// Bitmask controlling which turn steps are skipped on the current turn.
///
/// Cleanup (CR 514) can never be skipped so every turn always terminates cleanly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SkipPhaseFlags {
    /// Raw step bitmask matching [`MtgTurnStep12::phase_bit`].
    pub mask: u16,
}

impl SkipPhaseFlags {
    /// Empty skip mask (normal 12-step turn).
    pub const NONE: Self = Self { mask: 0 };

    /// Bit flag skipping Untap step (e.g., Stasis effects).
    pub const SKIP_UNTAP: u16 = MtgTurnStep12::Untap.phase_bit();

    /// Bit flag skipping Upkeep step.
    pub const SKIP_UPKEEP: u16 = MtgTurnStep12::Upkeep.phase_bit();

    /// Bit flag skipping Draw step (e.g., Necropotence effects).
    pub const SKIP_DRAW: u16 = MtgTurnStep12::Draw.phase_bit();

    /// Combined mask skipping all five Combat phase steps (CR 506-511).
    pub const SKIP_COMBAT: u16 = MtgTurnStep12::BeginningOfCombat.phase_bit()
        | MtgTurnStep12::DeclareAttackers.phase_bit()
        | MtgTurnStep12::DeclareBlockers.phase_bit()
        | MtgTurnStep12::CombatDamage.phase_bit()
        | MtgTurnStep12::EndOfCombat.phase_bit();

    /// Bit flag skipping the End step.
    pub const SKIP_END_STEP: u16 = MtgTurnStep12::EndStep.phase_bit();

    /// Returns `true` when `step` is marked skipped (`Cleanup` is always `false`).
    #[must_use]
    pub const fn is_skipped(self, step: MtgTurnStep12) -> bool {
        if matches!(step, MtgTurnStep12::Cleanup) {
            return false;
        }
        (self.mask & step.phase_bit()) != 0
    }
}

/// Validation errors returned by checked 12-step turn FSM transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnTransitionClockError {
    /// Pod seat count must be in `1..=8`.
    InvalidSeatCount { seat_count: u8 },
    /// Seat index is outside `0..seat_count`.
    InvalidSeat { seat: u8, seat_count: u8 },
    /// Extra-turn LIFO queue reached [`MAX_EXTRA_TURN_QUEUE`].
    ExtraTurnQueueFull { cap: usize },
}

/// Pure-integer state for the 12-step MTG turn FSM with LIFO extra turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnFsmState {
    /// Current turn counter (starts at 1).
    pub turn_number: u32,
    /// Active player seat index (`0..seat_count`).
    pub active_seat: u8,
    /// Number of seats in the pod (`1..=8`).
    pub seat_count: u8,
    /// Current step in the 12-step CR 500 turn cycle.
    pub step: MtgTurnStep12,
    /// LIFO stack of queued extra-turn seat indices (CR 500.7).
    pub extra_turn_stack: [u8; MAX_EXTRA_TURN_QUEUE],
    /// Current depth of `extra_turn_stack` (`0..=8`).
    pub extra_turn_len: usize,
    /// Total transitions executed monotonically.
    pub transitions_executed: u64,
}

/// Metadata emitted for one deterministic FSM step transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnTransitionSpec {
    /// Previous step before advancing.
    pub from_step: MtgTurnStep12,
    /// Landed step after advancing (and skipping marked steps).
    pub to_step: MtgTurnStep12,
    /// True when advancing wrapped past Cleanup into a new turn.
    pub wrapped_to_new_turn: bool,
    /// True when the new turn popped a queued extra turn (CR 500.7).
    pub took_extra_turn: bool,
    /// Count of skipped steps bypassed during this transition.
    pub skipped_count: u8,
    /// Effective transition duration in milliseconds (`0` under `reduced_motion`).
    pub animation_duration_ms: u32,
}

/// Computes the effective transition duration in milliseconds.
///
/// Always returns `0` when `reduced_motion == true`; otherwise clamps to
/// [`MAX_STANDARD_TRANSITION_MS`] (`800 ms`).
#[must_use]
pub const fn effective_transition_duration_ms_pure(requested_ms: u32, reduced_motion: bool) -> u32 {
    if reduced_motion {
        REDUCED_MOTION_TRANSITION_MS
    } else if requested_ms > MAX_STANDARD_TRANSITION_MS {
        MAX_STANDARD_TRANSITION_MS
    } else {
        requested_ms
    }
}

/// Initializes a checked [`TurnFsmState`] starting at `Untap` of turn 1.
pub fn new_turn_fsm_state(
    seat_count: u8,
    starting_seat: u8,
) -> Result<TurnFsmState, TurnTransitionClockError> {
    if seat_count == 0 || seat_count > 8 {
        return Err(TurnTransitionClockError::InvalidSeatCount { seat_count });
    }
    if starting_seat >= seat_count {
        return Err(TurnTransitionClockError::InvalidSeat {
            seat: starting_seat,
            seat_count,
        });
    }
    Ok(TurnFsmState {
        turn_number: 1,
        active_seat: starting_seat,
        seat_count,
        step: MtgTurnStep12::Untap,
        extra_turn_stack: [0; MAX_EXTRA_TURN_QUEUE],
        extra_turn_len: 0,
        transitions_executed: 0,
    })
}

/// Pushes an extra turn onto the LIFO stack (CR 500.7: most recent resolves first).
pub const fn enqueue_extra_turn_pure(
    mut state: TurnFsmState,
    target_seat: u8,
) -> Result<TurnFsmState, TurnTransitionClockError> {
    if state.seat_count == 0 || target_seat >= state.seat_count {
        return Err(TurnTransitionClockError::InvalidSeat {
            seat: target_seat,
            seat_count: state.seat_count,
        });
    }
    if state.extra_turn_len >= MAX_EXTRA_TURN_QUEUE {
        return Err(TurnTransitionClockError::ExtraTurnQueueFull {
            cap: MAX_EXTRA_TURN_QUEUE,
        });
    }
    state.extra_turn_stack[state.extra_turn_len] = target_seat;
    state.extra_turn_len += 1;
    Ok(state)
}

/// Advances the 12-step MTG turn FSM by one logical transition, bypassing skipped steps
/// (never skipping `Cleanup`) and applying the reduced-motion transition clock.
#[must_use]
pub const fn advance_turn_step_pure(
    mut state: TurnFsmState,
    skip_flags: SkipPhaseFlags,
    base_duration_ms: u32,
    reduced_motion: bool,
) -> (TurnFsmState, TurnTransitionSpec) {
    let from_step = state.step;
    let mut wrapped_to_new_turn = false;
    let mut took_extra_turn = false;
    let mut skipped_count: u8 = 0;

    let mut candidate = from_step;
    let mut hops: usize = 0;
    while hops < MTG_TURN_STEP_COUNT {
        let next = candidate.next_step();
        if matches!(candidate, MtgTurnStep12::Cleanup) {
            wrapped_to_new_turn = true;
            state.turn_number = state.turn_number.saturating_add(1);
            if state.extra_turn_len > 0 {
                // Guard against tampered deserialized lengths exceeding stack capacity.
                if state.extra_turn_len > MAX_EXTRA_TURN_QUEUE {
                    state.extra_turn_len = MAX_EXTRA_TURN_QUEUE;
                }
                state.extra_turn_len -= 1;
                let seat = state.extra_turn_stack[state.extra_turn_len];
                state.active_seat = if state.seat_count > 0 && seat < state.seat_count {
                    seat
                } else {
                    0
                };
                took_extra_turn = true;
            } else if state.seat_count > 0 {
                // Widen to u16 to avoid u8::MAX + 1 overflow on tampered active_seat values.
                state.active_seat =
                    ((state.active_seat as u16 + 1) % state.seat_count as u16) as u8;
            }
        }
        candidate = next;
        hops += 1;
        if !skip_flags.is_skipped(candidate) {
            break;
        }
        skipped_count = skipped_count.saturating_add(1);
    }

    state.step = candidate;
    state.transitions_executed = state.transitions_executed.saturating_add(1);

    let spec = TurnTransitionSpec {
        from_step,
        to_step: candidate,
        wrapped_to_new_turn,
        took_extra_turn,
        skipped_count,
        animation_duration_ms: effective_transition_duration_ms_pure(
            base_duration_ms,
            reduced_motion,
        ),
    };
    (state, spec)
}

/// Computes a deterministic 64-bit digest of a state/transition pair reusing `ef_core::digest::fnv1a_64`.
#[must_use]
pub fn turn_transition_digest(state: &TurnFsmState, spec: &TurnTransitionSpec) -> u64 {
    let mut buf = [0u8; 20];
    buf[0..4].copy_from_slice(&state.turn_number.to_le_bytes());
    buf[4] = state.active_seat;
    buf[5] = state.step.index() as u8;
    buf[6] = state.extra_turn_len as u8;
    buf[7] = spec.from_step.index() as u8;
    buf[8] = spec.to_step.index() as u8;
    buf[9] = u8::from(spec.wrapped_to_new_turn);
    buf[10] = u8::from(spec.took_extra_turn);
    buf[11] = spec.skipped_count;
    buf[12..16].copy_from_slice(&spec.animation_duration_ms.to_le_bytes());
    buf[16..20].copy_from_slice(&(state.transitions_executed as u32).to_le_bytes());
    fnv1a_64(&buf)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_12_step_fsm_roundtrip_and_skip_terminates() {
        let raw_step: usize = kani::any();
        let skip_mask: u16 = kani::any();
        let raw_seat_count: u8 = kani::any();
        let raw_start_seat: u8 = kani::any();
        let reduced_motion: bool = kani::any();
        let base_ms: u32 = kani::any();

        let step = MtgTurnStep12::ALL[raw_step % MTG_TURN_STEP_COUNT];
        assert!(MtgTurnStep12::from_index(step.index()) == Some(step));

        let flags = SkipPhaseFlags { mask: skip_mask };
        assert!(!flags.is_skipped(MtgTurnStep12::Cleanup));

        let seat_count = (raw_seat_count % 8) + 1;
        let start_seat = raw_start_seat % seat_count;
        let init = TurnFsmState {
            turn_number: 1,
            active_seat: start_seat,
            seat_count,
            step,
            extra_turn_stack: [0; MAX_EXTRA_TURN_QUEUE],
            extra_turn_len: 0,
            transitions_executed: 0,
        };
        let (next, spec) = advance_turn_step_pure(init, flags, base_ms, reduced_motion);
        assert!(next.active_seat < next.seat_count);
        assert!(next.extra_turn_len <= MAX_EXTRA_TURN_QUEUE);
        assert!(!flags.is_skipped(next.step));
        assert!(spec.animation_duration_ms <= MAX_STANDARD_TRANSITION_MS);
        if reduced_motion {
            assert!(spec.animation_duration_ms == 0);
        }
    }

    #[kani::proof]
    fn kani_extra_turn_lifo_cap_and_reduced_motion_zero_delay() {
        let seat_a: u8 = kani::any();
        let seat_b: u8 = kani::any();
        let req_ms: u32 = kani::any();

        assert!(effective_transition_duration_ms_pure(req_ms, true) == 0);
        assert!(effective_transition_duration_ms_pure(req_ms, false) <= MAX_STANDARD_TRANSITION_MS);

        let a = seat_a % 4;
        let b = seat_b % 4;
        let s0 = TurnFsmState {
            turn_number: 1,
            active_seat: 0,
            seat_count: 4,
            step: MtgTurnStep12::Cleanup,
            extra_turn_stack: [0; MAX_EXTRA_TURN_QUEUE],
            extra_turn_len: 0,
            transitions_executed: 0,
        };
        let s1 = enqueue_extra_turn_pure(s0, a).unwrap();
        let s2 = enqueue_extra_turn_pure(s1, b).unwrap();
        assert!(s2.extra_turn_len == 2);

        let (popped, spec) = advance_turn_step_pure(s2, SkipPhaseFlags::NONE, req_ms, false);
        assert!(spec.wrapped_to_new_turn);
        assert!(spec.took_extra_turn);
        assert!(popped.active_seat == b);
        assert!(popped.extra_turn_len == 1);
        assert!(popped.extra_turn_stack[0] == a);

        let full = TurnFsmState {
            extra_turn_len: MAX_EXTRA_TURN_QUEUE,
            ..s0
        };
        assert!(enqueue_extra_turn_pure(full, 0).is_err());
    }
}
