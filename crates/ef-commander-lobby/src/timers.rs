//! Arena-style turn rope, timeout extensions, and per-seat chess clocks.

use std::collections::BTreeMap;

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

/// Default duration of the active turn rope in seconds.
pub const DEFAULT_TURN_ROPE_SECS: u32 = 30;

/// Default remaining rope seconds at which the warning fuse begins burning.
pub const DEFAULT_ROPE_WARNING_SECS: u32 = 15;

/// Default duration granted when a rope extension timeout is consumed.
pub const DEFAULT_EXTENSION_BONUS_SECS: u32 = 30;

/// Default chess clock reserve per seat (30 minutes).
pub const DEFAULT_CHESS_CLOCK_SECS: u32 = 1800;

/// Default number of rope extensions available per seat at match start.
pub const DEFAULT_INITIAL_EXTENSIONS: u32 = 1;

/// Event emitted by [`RopeTimerState::tick`] on a clock step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerEvent {
    /// No timer threshold was crossed during this tick.
    None,
    /// The turn rope dropped into the burning warning window for the first time.
    RopeWarning {
        /// Seat whose rope is burning.
        seat: PlayerId,
        /// Remaining turn-rope seconds after this tick.
        remaining_secs: u32,
    },
    /// A stored timeout extension fired automatically to prevent an auto-pass.
    ExtensionConsumed {
        /// Seat whose extension was consumed.
        seat: PlayerId,
        /// Number of remaining stored extensions after consumption.
        remaining_extensions: u32,
        /// Refilled turn-rope seconds now available.
        new_rope_secs: u32,
    },
    /// The turn rope hit zero with no remaining extensions; priority auto-passes.
    AutoPassTimeout {
        /// Seat that timed out on the turn rope.
        seat: PlayerId,
    },
    /// The seat's overall chess clock reached zero.
    ChessClockExpired {
        /// Seat whose chess clock expired.
        seat: PlayerId,
    },
}

/// Per-seat timer state tracked by [`RopeTimerState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatTimer {
    /// Remaining overall match clock in seconds.
    pub chess_clock_remaining_secs: u32,
    /// Remaining turn-rope seconds for the current priority window.
    pub turn_rope_remaining_secs: u32,
    /// Available rope extensions (timeouts) stored for this seat.
    pub timeouts: u32,
    /// Whether the visible burning fuse is currently active.
    pub burning: bool,
    /// Whether [`TimerEvent::RopeWarning`] has already fired for this window.
    warning_emitted: bool,
    /// Whether the seat's chess clock has already expired.
    expired: bool,
}

impl SeatTimer {
    /// Returns `true` if this seat's overall chess clock has reached zero.
    #[must_use]
    pub const fn is_expired(&self) -> bool {
        self.expired
    }
}

/// Deterministic per-seat turn-rope and chess-clock state machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RopeTimerState {
    /// Full turn-rope duration restored on [`Self::reset_turn_rope`].
    pub turn_rope_capacity_secs: u32,
    /// Seconds restored when a timeout extension is automatically consumed.
    pub extension_bonus_secs: u32,
    /// Remaining seconds threshold at which the rope begins burning.
    pub warning_threshold_secs: u32,
    /// Per-seat timer records keyed deterministically by [`PlayerId`].
    pub seats: BTreeMap<PlayerId, SeatTimer>,
}

impl RopeTimerState {
    /// Initializes timers for every seat in `seats`.
    #[must_use]
    pub fn new(
        seats: &[PlayerId],
        turn_rope_secs: u32,
        chess_clock_secs: u32,
        initial_extensions: u32,
    ) -> Self {
        let warning_threshold_secs = turn_rope_secs.min(DEFAULT_ROPE_WARNING_SECS);
        let extension_bonus_secs = turn_rope_secs.max(1);
        let seat_map = seats
            .iter()
            .copied()
            .map(|seat| {
                (
                    seat,
                    SeatTimer {
                        chess_clock_remaining_secs: chess_clock_secs,
                        turn_rope_remaining_secs: turn_rope_secs,
                        timeouts: initial_extensions,
                        burning: false,
                        warning_emitted: false,
                        expired: chess_clock_secs == 0,
                    },
                )
            })
            .collect();

        Self {
            turn_rope_capacity_secs: turn_rope_secs,
            extension_bonus_secs,
            warning_threshold_secs,
            seats: seat_map,
        }
    }

    /// Overrides the seconds granted when an automatic extension triggers.
    #[must_use]
    pub const fn with_extension_bonus(mut self, bonus_secs: u32) -> Self {
        self.extension_bonus_secs = bonus_secs;
        self
    }

    /// Overrides the warning threshold at which the rope begins burning.
    #[must_use]
    pub const fn with_warning_threshold(mut self, threshold_secs: u32) -> Self {
        self.warning_threshold_secs = threshold_secs;
        self
    }

    /// Looks up the timer snapshot for `seat`.
    #[must_use]
    pub fn seat_timer(&self, seat: PlayerId) -> Option<&SeatTimer> {
        self.seats.get(&seat)
    }

    /// Advances `active_seat`'s chess clock and turn rope by `dt_secs`.
    pub fn tick(&mut self, active_seat: PlayerId, dt_secs: u32) -> TimerEvent {
        let Some(timer) = self.seats.get_mut(&active_seat) else {
            return TimerEvent::None;
        };

        if timer.expired {
            return TimerEvent::ChessClockExpired { seat: active_seat };
        }

        timer.chess_clock_remaining_secs = timer.chess_clock_remaining_secs.saturating_sub(dt_secs);
        if timer.chess_clock_remaining_secs == 0 {
            timer.turn_rope_remaining_secs = 0;
            timer.burning = false;
            timer.expired = true;
            return TimerEvent::ChessClockExpired { seat: active_seat };
        }

        timer.turn_rope_remaining_secs = timer.turn_rope_remaining_secs.saturating_sub(dt_secs);
        if timer.turn_rope_remaining_secs == 0 {
            if timer.timeouts > 0 {
                timer.timeouts -= 1;
                timer.turn_rope_remaining_secs = self.extension_bonus_secs;
                timer.burning = true;
                timer.warning_emitted = true;
                return TimerEvent::ExtensionConsumed {
                    seat: active_seat,
                    remaining_extensions: timer.timeouts,
                    new_rope_secs: timer.turn_rope_remaining_secs,
                };
            }
            timer.burning = false;
            return TimerEvent::AutoPassTimeout { seat: active_seat };
        }

        if timer.turn_rope_remaining_secs <= self.warning_threshold_secs {
            timer.burning = true;
            if !timer.warning_emitted {
                timer.warning_emitted = true;
                return TimerEvent::RopeWarning {
                    seat: active_seat,
                    remaining_secs: timer.turn_rope_remaining_secs,
                };
            }
        }

        TimerEvent::None
    }

    /// Grants one additional rope extension timeout to `seat`.
    pub fn grant_extension(&mut self, seat: PlayerId) -> bool {
        let Some(timer) = self.seats.get_mut(&seat) else {
            return false;
        };
        timer.timeouts = timer.timeouts.saturating_add(1);
        true
    }

    /// Resets `seat`'s turn rope to full capacity and extinguishes any active fuse.
    pub fn reset_turn_rope(&mut self, seat: PlayerId) -> bool {
        let Some(timer) = self.seats.get_mut(&seat) else {
            return false;
        };
        if timer.expired {
            return false;
        }
        timer.turn_rope_remaining_secs = self.turn_rope_capacity_secs;
        timer.burning = false;
        timer.warning_emitted = false;
        true
    }
}
