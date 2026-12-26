//! Deterministic chess-clock and priority turn timer with pause, increment, and overtime elimination.

use std::collections::BTreeMap;

use ef_commander_lobby::{
    DEFAULT_CHESS_CLOCK_SECS, DEFAULT_EXTENSION_BONUS_SECS, DEFAULT_INITIAL_EXTENSIONS,
    DEFAULT_ROPE_WARNING_SECS, DEFAULT_TURN_ROPE_SECS,
};
use serde::{Deserialize, Serialize};

use crate::error::PodServerError;

/// Default per-seat chess clock reserve in milliseconds (30 minutes).
pub const DEFAULT_CHESS_RESERVE_MS: u64 = (DEFAULT_CHESS_CLOCK_SECS as u64) * 1_000;

/// Default per-priority turn timer window in milliseconds (30 seconds).
pub const DEFAULT_TURN_PRIORITY_MS: u64 = (DEFAULT_TURN_ROPE_SECS as u64) * 1_000;

/// Default remaining turn milliseconds at which the burning rope warning fires (15 seconds).
pub const DEFAULT_ROPE_WARN_MS: u64 = (DEFAULT_ROPE_WARNING_SECS as u64) * 1_000;

/// Default extension bonus granted when a stored timeout fires (30 seconds).
pub const DEFAULT_EXTENSION_BONUS_MS: u64 = (DEFAULT_EXTENSION_BONUS_SECS as u64) * 1_000;

/// Default Fischer-style chess clock increment awarded after completing an action (5 seconds).
pub const DEFAULT_OVERTIME_INCREMENT_MS: u64 = 5_000;

/// Default maximum overtime auto-pass strikes before a seat is eliminated.
pub const DEFAULT_MAX_TIMEOUT_STRIKES: u8 = 2;

/// Configuration governing [`PodClock`] reserves, increments, extensions, and overtime elimination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClockConfig {
    /// Total chess-clock reserve per seat in milliseconds.
    pub chess_reserve_ms: u64,
    /// Per-turn / per-priority timer window in milliseconds.
    pub turn_priority_ms: u64,
    /// Remaining turn milliseconds threshold where warning fires.
    pub warning_threshold_ms: u64,
    /// Fischer increment awarded to the acting seat's chess clock upon valid action completion.
    pub increment_ms: u64,
    /// Bonus milliseconds granted when an automatic rope extension is consumed.
    pub extension_bonus_ms: u64,
    /// Stored rope extensions granted to each seat at match start.
    pub initial_extensions: u32,
    /// Number of overtime auto-pass strikes that trigger elimination (0 disables strike elimination).
    pub max_timeout_strikes: u8,
}

impl Default for ClockConfig {
    fn default() -> Self {
        Self {
            chess_reserve_ms: DEFAULT_CHESS_RESERVE_MS,
            turn_priority_ms: DEFAULT_TURN_PRIORITY_MS,
            warning_threshold_ms: DEFAULT_ROPE_WARN_MS,
            increment_ms: DEFAULT_OVERTIME_INCREMENT_MS,
            extension_bonus_ms: DEFAULT_EXTENSION_BONUS_MS,
            initial_extensions: DEFAULT_INITIAL_EXTENSIONS,
            max_timeout_strikes: DEFAULT_MAX_TIMEOUT_STRIKES,
        }
    }
}

impl ClockConfig {
    /// Validates clock configuration invariants.
    pub fn validate(&self) -> Result<(), PodServerError> {
        if self.chess_reserve_ms == 0 {
            return Err(PodServerError::InvalidClockConfig(
                "chess_reserve_ms must be greater than zero",
            ));
        }
        if self.turn_priority_ms == 0 {
            return Err(PodServerError::InvalidClockConfig(
                "turn_priority_ms must be greater than zero",
            ));
        }
        if self.extension_bonus_ms == 0 {
            return Err(PodServerError::InvalidClockConfig(
                "extension_bonus_ms must be greater than zero",
            ));
        }
        if self.warning_threshold_ms > self.turn_priority_ms {
            return Err(PodServerError::InvalidClockConfig(
                "warning_threshold_ms must not exceed turn_priority_ms",
            ));
        }
        Ok(())
    }
}

/// Cause recorded when a seat is eliminated due to timer expiry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeoutEliminationReason {
    /// The seat's overall chess clock reserve reached zero.
    ChessClockExpired,
    /// The seat exceeded the configured overtime auto-pass strike limit.
    OvertimeStrikesExceeded,
}

/// Event emitted by [`PodClock::tick`] on a clock step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClockEvent {
    /// No threshold crossed during this tick (or clock is paused).
    None,
    /// Active seat's turn rope entered the warning zone for the first time.
    RopeWarning {
        /// Seat whose rope is burning.
        seat: usize,
        /// Remaining turn milliseconds after this tick.
        remaining_ms: u64,
    },
    /// A stored timeout extension fired automatically to prevent an auto-pass.
    ExtensionConsumed {
        /// Seat whose extension was consumed.
        seat: usize,
        /// Stored extensions still remaining.
        remaining_extensions: u32,
        /// Refilled turn window milliseconds.
        refilled_turn_ms: u64,
    },
    /// Active seat's turn timer reached zero with no extensions; priority auto-passes.
    AutoPassTimeout {
        /// Seat that timed out.
        seat: usize,
        /// Updated cumulative overtime strike count.
        timeout_strikes: u8,
        /// Configured elimination limit (`0` if disabled).
        max_strikes: u8,
    },
    /// Active seat was eliminated due to chess clock expiry or excessive overtime strikes.
    EliminatedOnTimeout {
        /// Eliminated seat index.
        seat: usize,
        /// Specific timeout elimination reason.
        reason: TimeoutEliminationReason,
    },
}

/// Per-seat timer snapshot maintained by [`PodClock`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatClockState {
    /// Zero-based seat index.
    pub seat_index: usize,
    /// Remaining overall chess clock reserve in milliseconds.
    pub chess_remaining_ms: u64,
    /// Remaining priority/turn window in milliseconds.
    pub turn_remaining_ms: u64,
    /// Available rope extensions remaining.
    pub extensions_remaining: u32,
    /// Cumulative overtime auto-pass strikes accrued.
    pub timeout_strikes: u8,
    /// Whether the burning rope indicator is active.
    pub burning: bool,
    /// Whether the seat has been eliminated on timeout.
    pub eliminated: bool,
    /// Total active milliseconds elapsed on this seat's clock.
    pub total_elapsed_ms: u64,
    /// Whether [`ClockEvent::RopeWarning`] has already fired for this window.
    warning_emitted: bool,
}

impl SeatClockState {
    /// Returns `true` if a warning has already been emitted for the current priority window.
    #[must_use]
    pub const fn warning_emitted(&self) -> bool {
        self.warning_emitted
    }
}

/// Deterministic multi-seat chess-clock and turn-rope state machine.
///
/// Purely integer millisecond math (`wasm32`-clean, zero system clock dependency).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodClock {
    /// Immutable clock policy.
    config: ClockConfig,
    /// Whether all clocks are currently paused (e.g., judge call or table break).
    paused: bool,
    /// Cumulative milliseconds elapsed while paused.
    paused_total_ms: u64,
    /// Per-seat timers keyed deterministically by seat index.
    seats: BTreeMap<usize, SeatClockState>,
}

impl PodClock {
    /// Constructs a new [`PodClock`] covering `seat_indices` under `config`.
    pub fn new(seat_indices: &[usize], config: ClockConfig) -> Result<Self, PodServerError> {
        config.validate()?;
        if seat_indices.is_empty() {
            return Err(PodServerError::InvalidClockConfig(
                "pod clock requires at least one seat",
            ));
        }

        let mut seats = BTreeMap::new();
        for &seat in seat_indices {
            let _ = seats.insert(
                seat,
                SeatClockState {
                    seat_index: seat,
                    chess_remaining_ms: config.chess_reserve_ms,
                    turn_remaining_ms: config.turn_priority_ms,
                    extensions_remaining: config.initial_extensions,
                    timeout_strikes: 0,
                    burning: false,
                    eliminated: false,
                    total_elapsed_ms: 0,
                    warning_emitted: false,
                },
            );
        }

        Ok(Self {
            config,
            paused: false,
            paused_total_ms: 0,
            seats,
        })
    }

    /// Returns the clock policy.
    #[must_use]
    pub const fn config(&self) -> ClockConfig {
        self.config
    }

    /// Returns `true` when the clock is paused.
    #[must_use]
    pub const fn is_paused(&self) -> bool {
        self.paused
    }

    /// Returns total milliseconds accumulated while paused.
    #[must_use]
    pub const fn paused_total_ms(&self) -> u64 {
        self.paused_total_ms
    }

    /// Pauses all seat timers until [`Self::resume`] is called.
    pub fn pause(&mut self) {
        self.paused = true;
    }

    /// Resumes seat timers after a pause.
    pub fn resume(&mut self) {
        self.paused = false;
    }

    /// Looks up the timer snapshot for `seat`.
    #[must_use]
    pub fn seat_state(&self, seat: usize) -> Option<&SeatClockState> {
        self.seats.get(&seat)
    }

    /// Returns all seat indices that have not been eliminated on timeout.
    #[must_use]
    pub fn active_seats(&self) -> Vec<usize> {
        self.seats
            .iter()
            .filter_map(|(&seat, st)| (!st.eliminated).then_some(seat))
            .collect()
    }

    /// Grants one additional rope extension to a non-eliminated seat.
    pub fn grant_extension(&mut self, seat: usize) -> Result<(), PodServerError> {
        let Some(state) = self.seats.get_mut(&seat) else {
            return Err(PodServerError::SeatNotOccupied { seat });
        };
        if state.eliminated {
            return Err(PodServerError::SeatEliminated { seat });
        }
        state.extensions_remaining = state.extensions_remaining.saturating_add(1);
        Ok(())
    }

    /// Advances `active_seat`'s clock by `dt_ms` milliseconds.
    ///
    /// While paused, no seat clock is decremented and `paused_total_ms` is incremented instead.
    pub fn tick(&mut self, active_seat: usize, dt_ms: u64) -> Result<ClockEvent, PodServerError> {
        let Some(state) = self.seats.get_mut(&active_seat) else {
            return Err(PodServerError::SeatNotOccupied { seat: active_seat });
        };
        if self.paused {
            self.paused_total_ms = self.paused_total_ms.saturating_add(dt_ms);
            return Ok(ClockEvent::None);
        }
        if state.eliminated {
            return Ok(ClockEvent::EliminatedOnTimeout {
                seat: active_seat,
                reason: if state.chess_remaining_ms == 0 {
                    TimeoutEliminationReason::ChessClockExpired
                } else {
                    TimeoutEliminationReason::OvertimeStrikesExceeded
                },
            });
        }

        state.total_elapsed_ms = state.total_elapsed_ms.saturating_add(dt_ms);
        state.chess_remaining_ms = state.chess_remaining_ms.saturating_sub(dt_ms);

        if state.chess_remaining_ms == 0 {
            state.turn_remaining_ms = 0;
            state.burning = false;
            state.eliminated = true;
            return Ok(ClockEvent::EliminatedOnTimeout {
                seat: active_seat,
                reason: TimeoutEliminationReason::ChessClockExpired,
            });
        }

        state.turn_remaining_ms = state.turn_remaining_ms.saturating_sub(dt_ms);
        if state.turn_remaining_ms == 0 {
            if state.extensions_remaining > 0 {
                state.extensions_remaining -= 1;
                state.turn_remaining_ms =
                    self.config.extension_bonus_ms.min(state.chess_remaining_ms);
                state.burning = true;
                state.warning_emitted = true;
                return Ok(ClockEvent::ExtensionConsumed {
                    seat: active_seat,
                    remaining_extensions: state.extensions_remaining,
                    refilled_turn_ms: state.turn_remaining_ms,
                });
            }

            state.burning = false;
            state.warning_emitted = false;
            state.timeout_strikes = state.timeout_strikes.saturating_add(1);
            if self.config.max_timeout_strikes > 0
                && state.timeout_strikes >= self.config.max_timeout_strikes
            {
                state.eliminated = true;
                return Ok(ClockEvent::EliminatedOnTimeout {
                    seat: active_seat,
                    reason: TimeoutEliminationReason::OvertimeStrikesExceeded,
                });
            }

            // Refill the turn window for the seat's next priority opportunity.
            state.turn_remaining_ms = self.config.turn_priority_ms.min(state.chess_remaining_ms);
            return Ok(ClockEvent::AutoPassTimeout {
                seat: active_seat,
                timeout_strikes: state.timeout_strikes,
                max_strikes: self.config.max_timeout_strikes,
            });
        }

        if state.turn_remaining_ms <= self.config.warning_threshold_ms {
            state.burning = true;
            if !state.warning_emitted {
                state.warning_emitted = true;
                return Ok(ClockEvent::RopeWarning {
                    seat: active_seat,
                    remaining_ms: state.turn_remaining_ms,
                });
            }
        }

        Ok(ClockEvent::None)
    }

    /// Awards the configured Fischer increment and resets the turn rope after a completed action.
    pub fn on_action_completed(&mut self, seat: usize) -> Result<(), PodServerError> {
        let Some(state) = self.seats.get_mut(&seat) else {
            return Err(PodServerError::SeatNotOccupied { seat });
        };
        if state.eliminated {
            return Err(PodServerError::SeatEliminated { seat });
        }
        state.chess_remaining_ms = state
            .chess_remaining_ms
            .saturating_add(self.config.increment_ms);
        state.turn_remaining_ms = self.config.turn_priority_ms.min(state.chess_remaining_ms);
        state.burning = false;
        state.warning_emitted = false;
        Ok(())
    }

    /// Forces a seat to be marked eliminated (e.g., reconnect grace expiry).
    pub fn mark_eliminated(&mut self, seat: usize) -> Result<(), PodServerError> {
        let Some(state) = self.seats.get_mut(&seat) else {
            return Err(PodServerError::SeatNotOccupied { seat });
        };
        state.eliminated = true;
        state.burning = false;
        state.turn_remaining_ms = 0;
        Ok(())
    }

    /// Appends canonical little-endian bytes for deterministic FNV-1a audit digests.
    pub fn write_digest_bytes(&self, out: &mut Vec<u8>) {
        out.push(u8::from(self.paused));
        out.extend_from_slice(&self.paused_total_ms.to_le_bytes());
        out.extend_from_slice(&self.config.chess_reserve_ms.to_le_bytes());
        out.extend_from_slice(&self.config.turn_priority_ms.to_le_bytes());
        out.extend_from_slice(&self.config.increment_ms.to_le_bytes());
        out.push(self.config.max_timeout_strikes);
        for (&seat, st) in &self.seats {
            out.extend_from_slice(&(seat as u64).to_le_bytes());
            out.extend_from_slice(&st.chess_remaining_ms.to_le_bytes());
            out.extend_from_slice(&st.turn_remaining_ms.to_le_bytes());
            out.extend_from_slice(&st.extensions_remaining.to_le_bytes());
            out.push(st.timeout_strikes);
            out.push(u8::from(st.burning));
            out.push(u8::from(st.eliminated));
            out.extend_from_slice(&st.total_elapsed_ms.to_le_bytes());
        }
    }
}
