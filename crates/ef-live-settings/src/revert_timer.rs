//! 15-second display confirmation and automatic revert state machine.

use serde::{Deserialize, Serialize};

use crate::settings::GameSettingsV1;

/// Default confirmation timeout before reverting unconfirmed display changes (seconds).
pub const DEFAULT_REVERT_TIMEOUT_S: f32 = 15.0;

/// Current state of the [`DisplayRevertGuard`] failsafe state machine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RevertState {
    /// No unconfirmed display change is active.
    Idle,
    /// A candidate display change is awaiting user confirmation.
    PendingConfirmation {
        /// Original confirmed settings restored if timeout expires or cancelled.
        previous: GameSettingsV1,
        /// Newly applied candidate settings awaiting confirmation.
        candidate: GameSettingsV1,
        /// Remaining countdown duration in seconds (`> 0.0`).
        remaining_s: f32,
    },
    /// User confirmed the candidate settings within the countdown window.
    Confirmed {
        /// Active confirmed settings.
        active: GameSettingsV1,
    },
    /// Countdown expired or user cancelled; `restored` equals the original `previous`.
    Reverted {
        /// Restored settings.
        restored: GameSettingsV1,
    },
}

/// Event emitted when ticking [`DisplayRevertGuard`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RevertEvent {
    /// Guard is not pending confirmation.
    None,
    /// Countdown advanced; still awaiting confirmation.
    Pending {
        /// Remaining seconds before auto-revert.
        remaining_s: f32,
    },
    /// User explicitly confirmed the change.
    Confirmed {
        /// Active confirmed settings.
        active: GameSettingsV1,
    },
    /// Guard automatically reverted to `restored`.
    Reverted {
        /// Restored previous settings.
        restored: GameSettingsV1,
    },
    /// Negative or non-finite `dt_s` was rejected without mutating state.
    InvalidDeltaTime,
}

/// Advances a countdown timer safely, returning `(new_remaining_s, should_revert)`.
///
/// Negative or non-finite `dt_s` values are ignored so callers never corrupt state.
#[must_use]
pub fn step_remaining_s(remaining_s: f32, dt_s: f32) -> (f32, bool) {
    if !dt_s.is_finite() || dt_s < 0.0 {
        return (remaining_s, false);
    }
    if !remaining_s.is_finite() || remaining_s <= 0.0 {
        return (0.0, true);
    }
    let next = remaining_s - dt_s;
    if !next.is_finite() || next <= 0.0 {
        (0.0, true)
    } else {
        (next, false)
    }
}

/// 15-second failsafe guard for risky live display changes (resolution, fullscreen, vsync).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayRevertGuard {
    timeout_s: f32,
    state: RevertState,
}

impl Default for DisplayRevertGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl DisplayRevertGuard {
    /// Creates an idle guard with the default 15.0-second timeout.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            timeout_s: DEFAULT_REVERT_TIMEOUT_S,
            state: RevertState::Idle,
        }
    }

    /// Creates an idle guard with a custom positive finite timeout (falls back to 15.0 s).
    #[must_use]
    pub fn with_timeout(timeout_s: f32) -> Self {
        let safe = if timeout_s.is_finite() && timeout_s > 0.0 {
            timeout_s
        } else {
            DEFAULT_REVERT_TIMEOUT_S
        };
        Self {
            timeout_s: safe,
            state: RevertState::Idle,
        }
    }

    /// Configured countdown timeout in seconds.
    #[must_use]
    pub const fn timeout_seconds(&self) -> f32 {
        self.timeout_s
    }

    /// Current state machine snapshot.
    #[must_use]
    pub const fn state(&self) -> &RevertState {
        &self.state
    }

    /// Returns `true` while awaiting confirmation.
    #[must_use]
    pub const fn is_pending(&self) -> bool {
        matches!(self.state, RevertState::PendingConfirmation { .. })
    }

    /// Remaining countdown seconds if currently pending confirmation.
    #[must_use]
    pub const fn remaining_seconds(&self) -> Option<f32> {
        match &self.state {
            RevertState::PendingConfirmation { remaining_s, .. } => Some(*remaining_s),
            _ => None,
        }
    }

    /// Starts (or updates) a pending display confirmation.
    ///
    /// If already pending confirmation, the original `previous` baseline is preserved
    /// so rapid chained edits never lose the last known good configuration.
    pub fn begin_change(&mut self, previous: GameSettingsV1, candidate: GameSettingsV1) {
        let kept_previous = match &self.state {
            RevertState::PendingConfirmation { previous: orig, .. } => orig.clone(),
            _ => previous,
        };
        self.state = RevertState::PendingConfirmation {
            previous: kept_previous,
            candidate,
            remaining_s: self.timeout_s,
        };
    }

    /// Advances the countdown by `dt_s` seconds.
    ///
    /// Negative or non-finite (`NaN`/`Inf`) `dt_s` values are rejected cleanly
    /// with [`RevertEvent::InvalidDeltaTime`] and leave state untouched.
    pub fn tick(&mut self, dt_s: f32) -> RevertEvent {
        if !dt_s.is_finite() || dt_s < 0.0 {
            return RevertEvent::InvalidDeltaTime;
        }
        let next_state = match &self.state {
            RevertState::PendingConfirmation {
                previous,
                candidate,
                remaining_s,
            } => {
                let (next_rem, should_revert) = step_remaining_s(*remaining_s, dt_s);
                if should_revert {
                    let restored = previous.clone();
                    self.state = RevertState::Reverted {
                        restored: restored.clone(),
                    };
                    return RevertEvent::Reverted { restored };
                }
                RevertState::PendingConfirmation {
                    previous: previous.clone(),
                    candidate: candidate.clone(),
                    remaining_s: next_rem,
                }
            }
            _ => return RevertEvent::None,
        };
        let remaining_s = match &next_state {
            RevertState::PendingConfirmation { remaining_s, .. } => *remaining_s,
            _ => 0.0,
        };
        self.state = next_state;
        RevertEvent::Pending { remaining_s }
    }

    /// Confirms the pending candidate settings and returns the newly active configuration.
    pub fn confirm(&mut self) -> Option<GameSettingsV1> {
        let active = match &self.state {
            RevertState::PendingConfirmation { candidate, .. } => candidate.clone(),
            _ => return None,
        };
        self.state = RevertState::Confirmed {
            active: active.clone(),
        };
        Some(active)
    }

    /// Cancels the pending display change and immediately restores `previous`.
    pub fn cancel(&mut self) -> Option<GameSettingsV1> {
        let restored = match &self.state {
            RevertState::PendingConfirmation { previous, .. } => previous.clone(),
            _ => return None,
        };
        self.state = RevertState::Reverted {
            restored: restored.clone(),
        };
        Some(restored)
    }

    /// Clears a terminal `Confirmed` or `Reverted` state back to `Idle`.
    pub fn acknowledge(&mut self) {
        if matches!(
            self.state,
            RevertState::Confirmed { .. } | RevertState::Reverted { .. }
        ) {
            self.state = RevertState::Idle;
        }
    }
}
