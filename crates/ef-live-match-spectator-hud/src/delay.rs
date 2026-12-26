//! Anti-snipe delay ring buffer enforcing strict tick withholding for live spectators.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Default anti-snipe broadcast delay (180 seconds / ticks).
pub const DEFAULT_DELAY_TICKS: u64 = 180;

/// Maximum supported anti-snipe delay window (600 seconds / ticks).
pub const MAX_DELAY_TICKS: u64 = 600;

/// Viewer privilege tier governing delay bypass and hidden-information visibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BroadcastAccessMode {
    /// Public spectator watching the delayed stream: strictly blocked from ticks newer than
    /// `current_tick - delay_ticks`, with private hands redacted.
    PublicDelayed,
    /// Public spectator on a live feed: zero tick delay, but private hands & decklist hand
    /// identities remain strictly redacted.
    PublicLiveRedacted,
    /// Authorized caster booth toggle: bypasses delay and exposes full decklist sidebar/odds.
    CasterLive,
    /// Post-match replay theater: unrestricted access to all buffered frames.
    Replay,
}

impl BroadcastAccessMode {
    /// Returns `true` if this mode is allowed to view frames newer than `current_tick - delay_ticks`.
    #[must_use]
    pub const fn can_bypass_delay(self) -> bool {
        matches!(
            self,
            Self::PublicLiveRedacted | Self::CasterLive | Self::Replay
        )
    }

    /// Returns `true` if this mode is allowed to view private hand contents and unredacted odds.
    #[must_use]
    pub const fn can_view_private_hands(self) -> bool {
        matches!(self, Self::CasterLive | Self::Replay)
    }
}

/// Errors returned by [`AntiSnipeRingBuffer`] operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DelayBufferError {
    /// Requested delay window exceeds [`MAX_DELAY_TICKS`].
    #[error("delay_ticks {requested} exceeds maximum allowed {max_allowed}")]
    DelayOutOfRange {
        /// Invalid delay requested.
        requested: u64,
        /// Inclusive upper bound.
        max_allowed: u64,
    },
    /// Ring buffer capacity must be strictly positive.
    #[error("ring buffer capacity must be at least 1")]
    ZeroCapacity,
    /// Requested frame is newer than the anti-snipe cutoff tick.
    #[error(
        "frame at tick {requested_tick} withheld by anti-snipe delay {delay_ticks} (current tick {current_tick})"
    )]
    WithheldByDelay {
        /// Requested tick that has not yet cleared delay.
        requested_tick: u64,
        /// Highest tick currently visible to public delayed spectators.
        cutoff_tick: u64,
        /// Current authoritative tick.
        current_tick: u64,
        /// Configured delay window.
        delay_ticks: u64,
    },
    /// Requested tick is outside the retained ring buffer window.
    #[error("frame at tick {requested_tick} is not present in the ring buffer")]
    FrameNotFound {
        /// Missing tick.
        requested_tick: u64,
    },
}

/// Bounded ring buffer holding timestamped broadcast frames with strict anti-snipe enforcement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AntiSnipeRingBuffer<T> {
    delay_ticks: u64,
    capacity: usize,
    current_tick: Option<u64>,
    frames: VecDeque<(u64, T)>,
}

impl<T> AntiSnipeRingBuffer<T> {
    /// Constructs a new bounded anti-snipe ring buffer.
    ///
    /// # Errors
    /// Returns [`DelayBufferError::DelayOutOfRange`] if `delay_ticks > MAX_DELAY_TICKS`,
    /// or [`DelayBufferError::ZeroCapacity`] if `capacity == 0`.
    pub fn new(delay_ticks: u64, capacity: usize) -> Result<Self, DelayBufferError> {
        if delay_ticks > MAX_DELAY_TICKS {
            return Err(DelayBufferError::DelayOutOfRange {
                requested: delay_ticks,
                max_allowed: MAX_DELAY_TICKS,
            });
        }
        if capacity == 0 {
            return Err(DelayBufferError::ZeroCapacity);
        }
        Ok(Self {
            delay_ticks,
            capacity,
            current_tick: None,
            frames: VecDeque::with_capacity(capacity.min(1024)),
        })
    }

    /// Configured delay window in ticks/seconds.
    #[must_use]
    pub const fn delay_ticks(&self) -> u64 {
        self.delay_ticks
    }

    /// Updates the delay window, validating `0..=MAX_DELAY_TICKS`.
    ///
    /// # Errors
    /// Returns [`DelayBufferError::DelayOutOfRange`] if `delay_ticks > MAX_DELAY_TICKS`.
    pub fn set_delay_ticks(&mut self, delay_ticks: u64) -> Result<(), DelayBufferError> {
        if delay_ticks > MAX_DELAY_TICKS {
            return Err(DelayBufferError::DelayOutOfRange {
                requested: delay_ticks,
                max_allowed: MAX_DELAY_TICKS,
            });
        }
        self.delay_ticks = delay_ticks;
        Ok(())
    }

    /// Maximum number of frames retained inside the ring buffer.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Number of frames currently retained.
    #[must_use]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Returns `true` if no frames have been pushed yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Latest authoritative simulation tick ingested into the buffer.
    #[must_use]
    pub const fn current_tick(&self) -> Option<u64> {
        self.current_tick
    }

    /// Highest tick visible to [`BroadcastAccessMode::PublicDelayed`] spectators.
    ///
    /// Returns `None` while the buffer is empty or before `current_tick >= delay_ticks`.
    #[must_use]
    pub fn public_cutoff_tick(&self) -> Option<u64> {
        let current = self.current_tick?;
        if current < self.delay_ticks {
            None
        } else {
            Some(current - self.delay_ticks)
        }
    }

    /// Appends a frame at `tick`, evicting the oldest frame if the ring buffer is at capacity.
    pub fn push(&mut self, tick: u64, frame: T) {
        if self.frames.len() == self.capacity {
            let _ = self.frames.pop_front();
        }
        self.frames.push_back((tick, frame));
        self.current_tick = Some(match self.current_tick {
            Some(prev) => prev.max(tick),
            None => tick,
        });
    }

    /// Returns the newest frame visible under `mode`.
    ///
    /// In [`BroadcastAccessMode::PublicDelayed`], this NEVER returns a frame newer than
    /// `current_tick - delay_ticks`, and returns `None` until `current_tick >= delay_ticks`.
    #[must_use]
    pub fn latest_visible(&self, mode: BroadcastAccessMode) -> Option<(u64, &T)> {
        if mode.can_bypass_delay() {
            return self.frames.back().map(|(tick, frame)| (*tick, frame));
        }
        let cutoff = self.public_cutoff_tick()?;
        self.frames
            .iter()
            .rev()
            .find(|(tick, _)| *tick <= cutoff)
            .map(|(tick, frame)| (*tick, frame))
    }

    /// Returns all retained frames visible under `mode` in chronological order.
    #[must_use]
    pub fn visible_frames(&self, mode: BroadcastAccessMode) -> Vec<(u64, &T)> {
        if mode.can_bypass_delay() {
            return self.frames.iter().map(|(t, f)| (*t, f)).collect();
        }
        let Some(cutoff) = self.public_cutoff_tick() else {
            return Vec::new();
        };
        self.frames
            .iter()
            .filter(|(t, _)| *t <= cutoff)
            .map(|(t, f)| (*t, f))
            .collect()
    }

    /// Retrieves the frame at `requested_tick` if allowed by `mode`.
    ///
    /// # Errors
    /// Returns [`DelayBufferError::WithheldByDelay`] when a public delayed spectator requests a
    /// tick newer than `current_tick - delay_ticks`, or [`DelayBufferError::FrameNotFound`] when
    /// the tick is absent from the buffer.
    pub fn get_tick(
        &self,
        requested_tick: u64,
        mode: BroadcastAccessMode,
    ) -> Result<&T, DelayBufferError> {
        if !mode.can_bypass_delay() {
            let current = self.current_tick.unwrap_or(0);
            match self.public_cutoff_tick() {
                None => {
                    return Err(DelayBufferError::WithheldByDelay {
                        requested_tick,
                        cutoff_tick: 0,
                        current_tick: current,
                        delay_ticks: self.delay_ticks,
                    });
                }
                Some(cutoff) if requested_tick > cutoff => {
                    return Err(DelayBufferError::WithheldByDelay {
                        requested_tick,
                        cutoff_tick: cutoff,
                        current_tick: current,
                        delay_ticks: self.delay_ticks,
                    });
                }
                Some(_) => {}
            }
        }
        self.frames
            .iter()
            .find(|(t, _)| *t == requested_tick)
            .map(|(_, f)| f)
            .ok_or(DelayBufferError::FrameNotFound { requested_tick })
    }

    /// Retrieves the frame at ring index `index` if allowed by `mode`.
    ///
    /// # Errors
    /// Returns [`DelayBufferError::WithheldByDelay`] when delayed gating blocks that entry,
    /// or [`DelayBufferError::FrameNotFound`] if `index >= self.len()`.
    pub fn get_index(
        &self,
        index: usize,
        mode: BroadcastAccessMode,
    ) -> Result<(u64, &T), DelayBufferError> {
        let Some(&(tick, _)) = self.frames.get(index) else {
            return Err(DelayBufferError::FrameNotFound {
                requested_tick: index as u64,
            });
        };
        let frame = self.get_tick(tick, mode)?;
        Ok((tick, frame))
    }

    /// Returns the current buffer index corresponding to `target_tick`, if retained.
    #[must_use]
    pub fn index_of_tick(&self, target_tick: u64) -> Option<usize> {
        self.frames.iter().position(|(t, _)| *t == target_tick)
    }
}
