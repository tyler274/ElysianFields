//! Bounded priority pass ring rotation and per-seat turn clock invariants.
//!
//! All state transitions use checked pure-integer arithmetic with zero floats,
//! zero unordered maps, zero wall-clock calls, and zero randomness so match
//! priority and clock outcomes replay identically on native and `wasm32`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::replay::fnv1a_64;

/// Minimum supported seats in a priority pass ring.
pub const MIN_MATCH_SEATS: usize = 2;
/// Maximum supported seats in a priority pass ring (fits in an 8-bit bitmask).
pub const MAX_MATCH_SEATS: usize = 8;
/// Minimum allowed per-seat turn clock bank in seconds.
pub const MIN_TURN_CLOCK_SECS: u32 = 15;
/// Maximum allowed per-seat turn clock bank in seconds (60 minutes).
pub const MAX_TURN_CLOCK_SECS: u32 = 3_600;
/// Maximum single-grant clock extension in seconds.
pub const MAX_STEP_EXTENSION_SECS: u32 = 120;
/// Maximum bounded stack depth tracked by the priority ring.
pub const MAX_STACK_DEPTH_BOUND: u16 = 256;
/// Consecutive timeout strikes before a seat is forfeited and eliminated.
pub const MAX_TIMEOUT_STRIKES: u8 = 3;

/// Errors emitted by bounded priority pass and turn clock transitions.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PriorityClockError {
    /// Seat count is outside `MIN_MATCH_SEATS..=MAX_MATCH_SEATS`.
    #[error("invalid seat count {count}; expected {MIN_MATCH_SEATS}..={MAX_MATCH_SEATS}")]
    InvalidSeatCount {
        /// Requested seat count.
        count: usize,
    },
    /// Seat index is out of range for the match ring.
    #[error("seat index {seat} out of bounds for {seat_count} seats")]
    SeatOutOfBounds {
        /// Provided seat index.
        seat: usize,
        /// Ring size.
        seat_count: usize,
    },
    /// Action targeted an eliminated seat.
    #[error("seat {seat} is already eliminated")]
    SeatEliminated {
        /// Eliminated seat index.
        seat: usize,
    },
    /// Actor tried to pass priority while another seat held priority.
    #[error("expected priority holder {expected}, got actor {actual}")]
    NotPriorityHolder {
        /// Current priority holder.
        expected: usize,
        /// Acting seat.
        actual: usize,
    },
    /// Initial clock bank is outside the allowed range.
    #[error("invalid clock bank {secs}s; expected {MIN_TURN_CLOCK_SECS}..={MAX_TURN_CLOCK_SECS}")]
    InvalidClockBank {
        /// Requested clock bank seconds.
        secs: u32,
    },
    /// Clock extension exceeds `MAX_STEP_EXTENSION_SECS`.
    #[error("extension {secs}s exceeds maximum {max}s")]
    ExtensionTooLarge {
        /// Requested extension seconds.
        secs: u32,
        /// Configured ceiling.
        max: u32,
    },
    /// Seat clock is already exhausted or timed out.
    #[error("seat {seat} clock is already exhausted")]
    ClockExhausted {
        /// Exhausted seat index.
        seat: usize,
    },
    /// Pushing another object would exceed `MAX_STACK_DEPTH_BOUND`.
    #[error("stack depth {depth} exceeds bound {max}")]
    StackDepthOverflow {
        /// Attempted stack depth.
        depth: u16,
        /// Configured maximum depth.
        max: u16,
    },
    /// No surviving seats remain in the priority ring.
    #[error("no surviving seats remain in match ring")]
    NoAliveSeats,
    /// Clock arithmetic would overflow `u32`.
    #[error("clock counter overflow for seat {seat}")]
    ClockOverflow {
        /// Seat whose counter would overflow.
        seat: usize,
    },
}

/// Canonical 12-step MTG turn cycle aligned with `parse_step_key`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TurnStepKind {
    /// Beginning phase: untap step (`ut`).
    Untap,
    /// Beginning phase: upkeep step (`up`).
    Upkeep,
    /// Beginning phase: draw step (`dr`).
    Draw,
    /// Precombat main phase (`m1`).
    PrecombatMain,
    /// Combat phase: beginning of combat (`bc`).
    BeginningOfCombat,
    /// Combat phase: declare attackers (`da`).
    DeclareAttackers,
    /// Combat phase: declare blockers (`db`).
    DeclareBlockers,
    /// Combat phase: combat damage (`cd`).
    CombatDamage,
    /// Combat phase: end of combat (`ec`).
    EndOfCombat,
    /// Postcombat main phase (`m2`).
    PostcombatMain,
    /// Ending phase: end step (`en`).
    End,
    /// Ending phase: cleanup step (`cl`).
    Cleanup,
}

impl TurnStepKind {
    /// Ordered 12-step turn cycle.
    pub const ALL: [Self; 12] = [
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

    /// Short canonical key matching `parse_step_key`.
    #[must_use]
    pub const fn step_key(self) -> &'static str {
        match self {
            Self::Untap => "ut",
            Self::Upkeep => "up",
            Self::Draw => "dr",
            Self::PrecombatMain => "m1",
            Self::BeginningOfCombat => "bc",
            Self::DeclareAttackers => "da",
            Self::DeclareBlockers => "db",
            Self::CombatDamage => "cd",
            Self::EndOfCombat => "ec",
            Self::PostcombatMain => "m2",
            Self::End => "en",
            Self::Cleanup => "cl",
        }
    }

    /// Zero-based index inside `ALL`.
    #[must_use]
    pub const fn index(self) -> u8 {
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

    /// Returns the next step in the cycle and whether the turn wrapped past cleanup.
    #[must_use]
    pub const fn next(self) -> (Self, bool) {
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
        }
    }
}

/// Outcome of passing priority in the match ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PriorityActionOutcome {
    /// Priority moved clockwise to the next surviving seat.
    PassedToSeat {
        /// New priority holder seat index.
        next_seat: usize,
        /// Consecutive passes recorded since the last reset.
        consecutive_passes: u8,
    },
    /// All surviving seats passed with a non-empty stack; top item resolved.
    ResolvedTopOfStack {
        /// Remaining stack depth after resolution.
        new_stack_depth: u16,
        /// Seat that receives priority after resolution.
        active_seat: usize,
    },
    /// All surviving seats passed with an empty stack; step (or turn) advanced.
    AdvancedStep {
        /// Newly entered step.
        new_step: TurnStepKind,
        /// Active player for the entered step.
        active_seat: usize,
        /// `true` when wrapping from cleanup into the next active seat's untap.
        new_turn: bool,
        /// Updated 1-based turn number.
        turn_number: u32,
    },
}

/// Per-seat integer turn clock state preserving exact bank conservation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatClockState {
    /// Remaining seconds available to this seat.
    pub remaining_secs: u32,
    /// Cumulative seconds consumed by this seat.
    pub elapsed_secs: u32,
    /// Initial validated clock bank in seconds.
    pub initial_bank_secs: u32,
    /// Total granted extension seconds.
    pub extension_granted_secs: u32,
    /// Number of timeout strikes accrued.
    pub timeout_strikes: u8,
    /// Whether the seat's clock is currently exhausted.
    pub timed_out: bool,
    /// Whether the seat has been eliminated from the ring.
    pub eliminated: bool,
}

impl SeatClockState {
    /// Creates a fresh clock state with exact conservation invariant.
    #[must_use]
    pub const fn new(initial_bank_secs: u32) -> Self {
        Self {
            remaining_secs: initial_bank_secs,
            elapsed_secs: 0,
            initial_bank_secs,
            extension_granted_secs: 0,
            timeout_strikes: 0,
            timed_out: false,
            eliminated: false,
        }
    }

    /// Returns `true` when `remaining + elapsed == initial_bank + extension_granted`.
    #[must_use]
    pub const fn is_time_conserved(self) -> bool {
        let lhs = (self.remaining_secs as u64) + (self.elapsed_secs as u64);
        let rhs = (self.initial_bank_secs as u64) + (self.extension_granted_secs as u64);
        lhs == rhs
    }
}

/// Outcome of decrementing a seat's turn clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClockTickOutcome {
    /// Seat still has remaining clock time.
    Ticked {
        /// Remaining seconds after decrement.
        remaining_secs: u32,
        /// Elapsed seconds after decrement.
        elapsed_secs: u32,
    },
    /// Seat hit zero seconds and triggered fail-closed timeout handling.
    TimedOutAutoPass {
        /// Timed-out seat index.
        seat: usize,
        /// Updated strike count.
        strikes: u8,
        /// `true` when reaching `MAX_TIMEOUT_STRIKES` forfeited the seat.
        forfeited: bool,
    },
}

/// Clamps any raw clock bank into `MIN_TURN_CLOCK_SECS..=MAX_TURN_CLOCK_SECS`.
#[must_use]
pub const fn clamp_turn_clock_secs(secs: u32) -> u32 {
    if secs < MIN_TURN_CLOCK_SECS {
        MIN_TURN_CLOCK_SECS
    } else if secs > MAX_TURN_CLOCK_SECS {
        MAX_TURN_CLOCK_SECS
    } else {
        secs
    }
}

/// Returns the next clockwise non-eliminated seat in a bounded ring.
///
/// Returns `None` when `seat_count` is outside `MIN_MATCH_SEATS..=MAX_MATCH_SEATS`
/// or when every seat in `0..seat_count` has its bit set in `eliminated_mask`.
#[must_use]
pub fn next_active_seat_in_ring(
    current: usize,
    seat_count: usize,
    eliminated_mask: u8,
) -> Option<usize> {
    if !(MIN_MATCH_SEATS..=MAX_MATCH_SEATS).contains(&seat_count) {
        return None;
    }
    let start = current % seat_count;
    for offset in 1..=seat_count {
        let candidate = (start + offset) % seat_count;
        if (eliminated_mask & (1u8 << candidate)) == 0 {
            return Some(candidate);
        }
    }
    None
}

/// Counts surviving seats in `0..seat_count` given `eliminated_mask`.
#[must_use]
pub fn count_alive_seats_pure(seat_count: usize, eliminated_mask: u8) -> usize {
    if seat_count > MAX_MATCH_SEATS {
        return 0;
    }
    let mut alive = 0usize;
    for seat in 0..seat_count {
        if (eliminated_mask & (1u8 << seat)) == 0 {
            alive += 1;
        }
    }
    alive
}

/// Pure pass-resolution transition helper.
///
/// Returns `(resolve_stack, advance_step, next_consecutive_passes)`:
/// - Never sets both `resolve_stack` and `advance_step` simultaneously.
/// - Resets `next_consecutive_passes` to `0` on stack resolution or step advance.
/// - Keeps `next_consecutive_passes < alive_count` whenever `alive_count > 0`.
#[must_use]
pub const fn priority_pass_advance_pure(
    alive_count: u8,
    consecutive_passes: u8,
    stack_depth: u16,
) -> (bool, bool, u8) {
    if alive_count == 0 {
        return (false, false, 0);
    }
    let next = consecutive_passes.saturating_add(1);
    if next >= alive_count {
        if stack_depth > 0 {
            (true, false, 0)
        } else {
            (false, true, 0)
        }
    } else {
        (false, false, next)
    }
}

/// Pure saturating, time-conserving clock decrement helper.
///
/// Returns `(new_remaining, new_elapsed, expired)`.
/// Whenever `remaining + elapsed <= u32::MAX`, `new_remaining + new_elapsed == remaining + elapsed`.
#[must_use]
pub const fn tick_seat_clock_pure(
    remaining_secs: u32,
    elapsed_secs: u32,
    delta_secs: u32,
) -> (u32, u32, bool) {
    let consumed = if delta_secs < remaining_secs {
        delta_secs
    } else {
        remaining_secs
    };
    let new_remaining = remaining_secs - consumed;
    let new_elapsed = elapsed_secs.saturating_add(consumed);
    let expired = new_remaining == 0;
    (new_remaining, new_elapsed, expired)
}

/// Deterministic bounded priority pass ring with per-seat turn clocks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriorityClockRing {
    seat_count: usize,
    active_seat: usize,
    priority_holder: usize,
    turn_number: u32,
    step: TurnStepKind,
    stack_depth: u16,
    consecutive_passes: u8,
    clocks: Vec<SeatClockState>,
}

impl PriorityClockRing {
    /// Creates a new bounded ring starting at turn 1, seat 0, untap step.
    ///
    /// # Errors
    /// Returns [`PriorityClockError::InvalidSeatCount`] or [`PriorityClockError::InvalidClockBank`]
    /// if parameters fall outside safe bounds.
    pub fn new(seat_count: usize, initial_bank_secs: u32) -> Result<Self, PriorityClockError> {
        if !(MIN_MATCH_SEATS..=MAX_MATCH_SEATS).contains(&seat_count) {
            return Err(PriorityClockError::InvalidSeatCount { count: seat_count });
        }
        if !(MIN_TURN_CLOCK_SECS..=MAX_TURN_CLOCK_SECS).contains(&initial_bank_secs) {
            return Err(PriorityClockError::InvalidClockBank {
                secs: initial_bank_secs,
            });
        }
        Ok(Self {
            seat_count,
            active_seat: 0,
            priority_holder: 0,
            turn_number: 1,
            step: TurnStepKind::Untap,
            stack_depth: 0,
            consecutive_passes: 0,
            clocks: vec![SeatClockState::new(initial_bank_secs); seat_count],
        })
    }

    /// Number of seats configured in the ring.
    #[must_use]
    pub const fn seat_count(&self) -> usize {
        self.seat_count
    }

    /// Current active seat index.
    #[must_use]
    pub const fn active_seat(&self) -> usize {
        self.active_seat
    }

    /// Current priority holder seat index.
    #[must_use]
    pub const fn priority_holder(&self) -> usize {
        self.priority_holder
    }

    /// Current 1-based turn number.
    #[must_use]
    pub const fn turn_number(&self) -> u32 {
        self.turn_number
    }

    /// Current turn step.
    #[must_use]
    pub const fn step(&self) -> TurnStepKind {
        self.step
    }

    /// Current bounded stack depth.
    #[must_use]
    pub const fn stack_depth(&self) -> u16 {
        self.stack_depth
    }

    /// Current consecutive pass count.
    #[must_use]
    pub const fn consecutive_passes(&self) -> u8 {
        self.consecutive_passes
    }

    /// Bitmask of eliminated seats (`bit i == 1` means seat `i` is eliminated).
    #[must_use]
    pub fn eliminated_mask(&self) -> u8 {
        let mut mask = 0u8;
        for (idx, clock) in self.clocks.iter().enumerate() {
            if idx >= MAX_MATCH_SEATS {
                break;
            }
            if clock.eliminated {
                mask |= 1u8 << idx;
            }
        }
        mask
    }

    /// Count of surviving seats.
    #[must_use]
    pub fn alive_count(&self) -> usize {
        count_alive_seats_pure(self.seat_count, self.eliminated_mask())
    }

    /// Reads the clock snapshot for `seat`.
    ///
    /// # Errors
    /// Returns [`PriorityClockError::SeatOutOfBounds`] if `seat >= seat_count`.
    pub fn seat_clock(&self, seat: usize) -> Result<SeatClockState, PriorityClockError> {
        self.clocks
            .get(seat)
            .copied()
            .ok_or(PriorityClockError::SeatOutOfBounds {
                seat,
                seat_count: self.seat_count,
            })
    }

    /// Pushes one item onto the bounded stack and resets consecutive passes.
    ///
    /// # Errors
    /// Returns [`PriorityClockError::StackDepthOverflow`] when at `MAX_STACK_DEPTH_BOUND`.
    pub fn push_stack_item(&mut self) -> Result<u16, PriorityClockError> {
        let next = self
            .stack_depth
            .checked_add(1)
            .filter(|&d| d <= MAX_STACK_DEPTH_BOUND)
            .ok_or(PriorityClockError::StackDepthOverflow {
                depth: self.stack_depth.saturating_add(1),
                max: MAX_STACK_DEPTH_BOUND,
            })?;
        self.stack_depth = next;
        self.consecutive_passes = 0;
        Ok(next)
    }

    /// Resets priority to the active seat (or next surviving seat) and zeroes passes.
    ///
    /// # Errors
    /// Returns [`PriorityClockError::NoAliveSeats`] if all seats are eliminated.
    pub fn reset_priority_to_active(&mut self) -> Result<usize, PriorityClockError> {
        let mask = self.eliminated_mask();
        let target = if self.active_seat < self.seat_count
            && self.active_seat < MAX_MATCH_SEATS
            && (mask & (1u8 << self.active_seat)) == 0
        {
            self.active_seat
        } else {
            next_active_seat_in_ring(self.active_seat, self.seat_count, mask)
                .ok_or(PriorityClockError::NoAliveSeats)?
        };
        self.priority_holder = target;
        self.consecutive_passes = 0;
        Ok(target)
    }

    /// Records a priority pass by `actor` and advances ring, stack, or step.
    ///
    /// # Errors
    /// Rejects out-of-bounds seats, eliminated actors, non-holders, and empty rings.
    pub fn pass_priority(
        &mut self,
        actor: usize,
    ) -> Result<PriorityActionOutcome, PriorityClockError> {
        self.validate_actor_seat(actor)?;
        if actor != self.priority_holder {
            return Err(PriorityClockError::NotPriorityHolder {
                expected: self.priority_holder,
                actual: actor,
            });
        }
        let alive = u8::try_from(self.alive_count()).unwrap_or(0);
        if alive == 0 {
            return Err(PriorityClockError::NoAliveSeats);
        }
        let (resolve_stack, advance_step, next_passes) =
            priority_pass_advance_pure(alive, self.consecutive_passes, self.stack_depth);
        let mask = self.eliminated_mask();

        if resolve_stack {
            self.stack_depth = self.stack_depth.saturating_sub(1);
            let next_holder = self.reset_priority_to_active()?;
            Ok(PriorityActionOutcome::ResolvedTopOfStack {
                new_stack_depth: self.stack_depth,
                active_seat: next_holder,
            })
        } else if advance_step {
            let (next_step, wrapped) = self.step.next();
            self.step = next_step;
            if wrapped {
                let next_active = next_active_seat_in_ring(self.active_seat, self.seat_count, mask)
                    .ok_or(PriorityClockError::NoAliveSeats)?;
                self.active_seat = next_active;
                self.turn_number = self.turn_number.saturating_add(1);
            }
            let next_holder = self.reset_priority_to_active()?;
            Ok(PriorityActionOutcome::AdvancedStep {
                new_step: self.step,
                active_seat: next_holder,
                new_turn: wrapped,
                turn_number: self.turn_number,
            })
        } else {
            let next_seat = next_active_seat_in_ring(actor, self.seat_count, mask)
                .ok_or(PriorityClockError::NoAliveSeats)?;
            self.priority_holder = next_seat;
            self.consecutive_passes = next_passes;
            Ok(PriorityActionOutcome::PassedToSeat {
                next_seat,
                consecutive_passes: next_passes,
            })
        }
    }

    /// Decrements a seat's turn clock with fail-closed timeout handling.
    ///
    /// On reaching zero remaining seconds, increments `timeout_strikes` and marks
    /// `timed_out = true`. Once `timeout_strikes >= MAX_TIMEOUT_STRIKES`, the seat
    /// is eliminated and priority hands off if that seat held priority.
    ///
    /// # Errors
    /// Rejects out-of-bounds, eliminated, or already-timed-out seats fail-closed.
    pub fn tick_priority_clock(
        &mut self,
        seat: usize,
        delta_secs: u32,
    ) -> Result<ClockTickOutcome, PriorityClockError> {
        self.validate_actor_seat(seat)?;
        let current = self.clocks[seat];
        if current.timed_out {
            return Err(PriorityClockError::ClockExhausted { seat });
        }
        let (new_remaining, new_elapsed, expired) =
            tick_seat_clock_pure(current.remaining_secs, current.elapsed_secs, delta_secs);
        self.clocks[seat].remaining_secs = new_remaining;
        self.clocks[seat].elapsed_secs = new_elapsed;
        if !expired {
            return Ok(ClockTickOutcome::Ticked {
                remaining_secs: new_remaining,
                elapsed_secs: new_elapsed,
            });
        }
        let strikes = current.timeout_strikes.saturating_add(1);
        self.clocks[seat].timeout_strikes = strikes;
        self.clocks[seat].timed_out = true;
        let forfeited = strikes >= MAX_TIMEOUT_STRIKES;
        if forfeited {
            self.eliminate_seat(seat)?;
        } else if seat == self.priority_holder && self.alive_count() > 0 {
            let _ = self.pass_priority(seat);
        }
        Ok(ClockTickOutcome::TimedOutAutoPass {
            seat,
            strikes,
            forfeited,
        })
    }

    /// Grants a bounded per-step extension to a live, non-exhausted seat.
    ///
    /// # Errors
    /// Rejects out-of-bounds, eliminated, timed-out seats, extensions over
    /// `MAX_STEP_EXTENSION_SECS`, or `u32` counter overflow.
    pub fn grant_step_extension(
        &mut self,
        seat: usize,
        secs: u32,
    ) -> Result<u32, PriorityClockError> {
        self.validate_actor_seat(seat)?;
        if secs > MAX_STEP_EXTENSION_SECS {
            return Err(PriorityClockError::ExtensionTooLarge {
                secs,
                max: MAX_STEP_EXTENSION_SECS,
            });
        }
        if self.clocks[seat].timed_out {
            return Err(PriorityClockError::ClockExhausted { seat });
        }
        let new_remaining = self.clocks[seat]
            .remaining_secs
            .checked_add(secs)
            .ok_or(PriorityClockError::ClockOverflow { seat })?;
        let new_ext = self.clocks[seat]
            .extension_granted_secs
            .checked_add(secs)
            .ok_or(PriorityClockError::ClockOverflow { seat })?;
        self.clocks[seat].remaining_secs = new_remaining;
        self.clocks[seat].extension_granted_secs = new_ext;
        Ok(new_remaining)
    }

    /// Eliminates `seat` from the ring and safely transfers priority if needed.
    ///
    /// # Errors
    /// Returns [`PriorityClockError::SeatOutOfBounds`] or [`PriorityClockError::SeatEliminated`].
    pub fn eliminate_seat(&mut self, seat: usize) -> Result<(), PriorityClockError> {
        self.validate_actor_seat(seat)?;
        self.clocks[seat].eliminated = true;
        let alive = u8::try_from(self.alive_count()).unwrap_or(0);
        if alive == 0 {
            self.consecutive_passes = 0;
            return Ok(());
        }
        if self.consecutive_passes >= alive {
            self.consecutive_passes = alive.saturating_sub(1);
        }
        let mask = self.eliminated_mask();
        if self.active_seat == seat
            && let Some(next_active) = next_active_seat_in_ring(seat, self.seat_count, mask)
        {
            self.active_seat = next_active;
        }
        if self.priority_holder == seat
            && let Some(next_holder) = next_active_seat_in_ring(seat, self.seat_count, mask)
        {
            self.priority_holder = next_holder;
        }
        Ok(())
    }

    /// Computes a deterministic 64-bit state digest reusing `crate::replay::fnv1a_64`.
    #[must_use]
    pub fn digest_u64(&self) -> u64 {
        let mut buf = Vec::with_capacity(16 + self.clocks.len() * 19);
        buf.extend_from_slice(&(self.seat_count as u32).to_le_bytes());
        buf.extend_from_slice(&(self.active_seat as u32).to_le_bytes());
        buf.extend_from_slice(&(self.priority_holder as u32).to_le_bytes());
        buf.extend_from_slice(&self.turn_number.to_le_bytes());
        buf.push(self.step.index());
        buf.extend_from_slice(&self.stack_depth.to_le_bytes());
        buf.push(self.consecutive_passes);
        for clock in &self.clocks {
            buf.extend_from_slice(&clock.remaining_secs.to_le_bytes());
            buf.extend_from_slice(&clock.elapsed_secs.to_le_bytes());
            buf.extend_from_slice(&clock.initial_bank_secs.to_le_bytes());
            buf.extend_from_slice(&clock.extension_granted_secs.to_le_bytes());
            buf.push(clock.timeout_strikes);
            buf.push(u8::from(clock.timed_out));
            buf.push(u8::from(clock.eliminated));
        }
        fnv1a_64(&buf)
    }

    fn validate_actor_seat(&self, seat: usize) -> Result<(), PriorityClockError> {
        let clock = self
            .clocks
            .get(seat)
            .ok_or(PriorityClockError::SeatOutOfBounds {
                seat,
                seat_count: self.seat_count,
            })?;
        if clock.eliminated {
            return Err(PriorityClockError::SeatEliminated { seat });
        }
        Ok(())
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_priority_ring_rotation_and_pass_advance_bounds() {
        let seat_count: usize = kani::any();
        let current: usize = kani::any();
        let eliminated_mask: u8 = kani::any();
        let next = next_active_seat_in_ring(current, seat_count, eliminated_mask);
        if !(MIN_MATCH_SEATS..=MAX_MATCH_SEATS).contains(&seat_count) {
            assert!(next.is_none());
        } else if let Some(target) = next {
            assert!(target < seat_count);
            assert!((eliminated_mask & (1u8 << target)) == 0);
        }

        let alive_count: u8 = kani::any();
        let consecutive_passes: u8 = kani::any();
        let stack_depth: u16 = kani::any();
        let (resolve_stack, advance_step, next_passes) =
            priority_pass_advance_pure(alive_count, consecutive_passes, stack_depth);
        assert!(!(resolve_stack && advance_step));
        if alive_count == 0 {
            assert!(!resolve_stack && !advance_step && next_passes == 0);
        } else {
            assert!(next_passes < alive_count);
            if resolve_stack {
                assert!(stack_depth > 0 && next_passes == 0);
            }
            if advance_step {
                assert!(stack_depth == 0 && next_passes == 0);
            }
        }
    }

    #[kani::proof]
    fn kani_turn_clock_conservation_and_monotonic_bounds() {
        let raw_bank: u32 = kani::any();
        let clamped = clamp_turn_clock_secs(raw_bank);
        assert!((MIN_TURN_CLOCK_SECS..=MAX_TURN_CLOCK_SECS).contains(&clamped));

        let remaining: u32 = kani::any();
        let elapsed: u32 = kani::any();
        let delta: u32 = kani::any();
        let (new_remaining, new_elapsed, expired) = tick_seat_clock_pure(remaining, elapsed, delta);
        assert!(new_remaining <= remaining);
        assert!(new_elapsed >= elapsed);
        assert!(expired == (new_remaining == 0));
        if let Some(total) = remaining.checked_add(elapsed) {
            assert!(new_remaining.checked_add(new_elapsed) == Some(total));
        }
    }
}
