//! 10-emote HSR & Commander wheel with per-seat mute toggles and 3-per-10s anti-spam limiter.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::phase_rail::SeatId;

/// Maximum emotes a single seat may send within `EMOTE_RATE_LIMIT_WINDOW_MS`.
pub const EMOTE_RATE_LIMIT_MAX: usize = 3;

/// Sliding token-bucket window length in milliseconds (10 seconds).
pub const EMOTE_RATE_LIMIT_WINDOW_MS: u64 = 10_000;

/// Maximum retained emote history entries.
pub const MAX_EMOTE_HISTORY: usize = 64;

/// Default display lifetime of a dispatched emote bubble in milliseconds.
pub const DEFAULT_EMOTE_DISPLAY_MS: u64 = 3_000;

/// The 10 iconic Commander / HSR table-talk emotes on the wheel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EmoteKind {
    Hello,
    Nice,
    Thinking,
    YourGo,
    Oops,
    GoodGame,
    Truce,
    ThreatDetected,
    WatchTheTrashPanda,
    RulesAreMadeToBeBroken,
}

impl EmoteKind {
    /// Complete ordered slice of all 10 wheel emotes.
    pub const ALL: [Self; 10] = [
        Self::Hello,
        Self::Nice,
        Self::Thinking,
        Self::YourGo,
        Self::Oops,
        Self::GoodGame,
        Self::Truce,
        Self::ThreatDetected,
        Self::WatchTheTrashPanda,
        Self::RulesAreMadeToBeBroken,
    ];

    /// Display text rendered on the wheel slice and chat bubble.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Hello => "Hello!",
            Self::Nice => "Nice!",
            Self::Thinking => "Thinking...",
            Self::YourGo => "Your Go",
            Self::Oops => "Oops",
            Self::GoodGame => "Good Game",
            Self::Truce => "Truce?",
            Self::ThreatDetected => "Threat Detected!",
            Self::WatchTheTrashPanda => "Watch the Trash Panda!",
            Self::RulesAreMadeToBeBroken => "Rules Are Made to Be Broken!",
        }
    }

    /// Stable machine-readable emote code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Hello => "hello",
            Self::Nice => "nice",
            Self::Thinking => "thinking",
            Self::YourGo => "your_go",
            Self::Oops => "oops",
            Self::GoodGame => "good_game",
            Self::Truce => "truce",
            Self::ThreatDetected => "threat_detected",
            Self::WatchTheTrashPanda => "watch_the_trash_panda",
            Self::RulesAreMadeToBeBroken => "rules_are_made_to_be_broken",
        }
    }
}

/// A live or historical emote bubble emitted by a seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmoteEvent {
    pub id: u64,
    pub seat: SeatId,
    pub kind: EmoteKind,
    pub text: String,
    pub timestamp_ms: u64,
    pub display_until_ms: u64,
}

/// Result of attempting to dispatch an emote through `EmoteWheelController`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum EmoteDispatchOutcome {
    Displayed(EmoteEvent),
    RateLimited { retry_after_ms: u64 },
    MutedByViewer,
}

/// Pure-integer token bucket allowing at most `3` emotes per `10_000 ms` per seat.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenBucket {
    pub accepted_timestamps_ms: VecDeque<u64>,
}

impl TokenBucket {
    /// Evicts expired timestamps outside the trailing 10-second window.
    pub fn refill(&mut self, now_ms: u64) {
        while let Some(&oldest) = self.accepted_timestamps_ms.front() {
            if now_ms.saturating_sub(oldest) >= EMOTE_RATE_LIMIT_WINDOW_MS {
                let _ = self.accepted_timestamps_ms.pop_front();
            } else {
                break;
            }
        }
    }

    /// Attempts to consume one emote token at `now_ms`.
    ///
    /// Returns `Ok(())` when allowed, or `Err(retry_after_ms)` when throttled.
    pub fn try_consume(&mut self, now_ms: u64) -> Result<(), u64> {
        self.refill(now_ms);
        if self.accepted_timestamps_ms.len() >= EMOTE_RATE_LIMIT_MAX {
            let oldest = self
                .accepted_timestamps_ms
                .front()
                .copied()
                .unwrap_or(now_ms);
            let elapsed = now_ms.saturating_sub(oldest);
            let retry_after = EMOTE_RATE_LIMIT_WINDOW_MS.saturating_sub(elapsed);
            return Err(retry_after.max(1));
        }
        self.accepted_timestamps_ms.push_back(now_ms);
        Ok(())
    }

    /// Number of emotes currently available in the bucket at `now_ms`.
    #[must_use]
    pub fn remaining(&mut self, now_ms: u64) -> u32 {
        self.refill(now_ms);
        EMOTE_RATE_LIMIT_MAX.saturating_sub(self.accepted_timestamps_ms.len()) as u32
    }
}

/// Controller for the 10-emote HSR & Commander wheel, mute filters, and rate limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmoteWheelController {
    pub next_id: u64,
    pub display_duration_ms: u64,
    pub mute_all: bool,
    pub muted_seats: BTreeSet<SeatId>,
    pub buckets: BTreeMap<SeatId, TokenBucket>,
    pub active_emotes: Vec<EmoteEvent>,
    pub history: Vec<EmoteEvent>,
    pub suppressed_count: u64,
    pub rate_limited_count: u64,
}

impl Default for EmoteWheelController {
    fn default() -> Self {
        Self::new(DEFAULT_EMOTE_DISPLAY_MS)
    }
}

impl EmoteWheelController {
    /// Creates a new emote wheel controller with the specified bubble display duration.
    #[must_use]
    pub fn new(display_duration_ms: u64) -> Self {
        Self {
            next_id: 1,
            display_duration_ms,
            mute_all: false,
            muted_seats: BTreeSet::new(),
            buckets: BTreeMap::new(),
            active_emotes: Vec::new(),
            history: Vec::new(),
            suppressed_count: 0,
            rate_limited_count: 0,
        }
    }

    /// Toggles mute state for a single seat.
    pub fn mute_seat(&mut self, seat: SeatId, muted: bool) {
        if muted {
            let _ = self.muted_seats.insert(seat);
            self.active_emotes.retain(|e| e.seat != seat);
        } else {
            let _ = self.muted_seats.remove(&seat);
        }
    }

    /// Toggles global mute for all seats.
    pub fn mute_all(&mut self, muted: bool) {
        self.mute_all = muted;
        if muted {
            self.active_emotes.clear();
        }
    }

    /// Returns whether `seat` is muted by global or per-seat preference.
    #[must_use]
    pub fn is_seat_muted(&self, seat: SeatId) -> bool {
        self.mute_all || self.muted_seats.contains(&seat)
    }

    /// Dispatches an emote from `seat` at `now_ms`.
    ///
    /// Rate limiting is checked even before viewer-display so spammy peers cannot burn
    /// buckets differently if unmuted later; muted seats return `MutedByViewer`.
    pub fn send_emote(
        &mut self,
        seat: SeatId,
        kind: EmoteKind,
        now_ms: u64,
    ) -> EmoteDispatchOutcome {
        let bucket = self.buckets.entry(seat).or_default();
        if let Err(retry_after_ms) = bucket.try_consume(now_ms) {
            self.rate_limited_count = self.rate_limited_count.saturating_add(1);
            return EmoteDispatchOutcome::RateLimited { retry_after_ms };
        }

        if self.is_seat_muted(seat) {
            self.suppressed_count = self.suppressed_count.saturating_add(1);
            return EmoteDispatchOutcome::MutedByViewer;
        }

        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        let event = EmoteEvent {
            id,
            seat,
            kind,
            text: kind.label().to_owned(),
            timestamp_ms: now_ms,
            display_until_ms: now_ms.saturating_add(self.display_duration_ms),
        };
        self.active_emotes.push(event.clone());
        self.history.push(event.clone());
        if self.history.len() > MAX_EMOTE_HISTORY {
            let overflow = self.history.len() - MAX_EMOTE_HISTORY;
            let _ = self.history.drain(0..overflow);
        }
        EmoteDispatchOutcome::Displayed(event)
    }

    /// Removes expired emote bubbles as of `now_ms` and returns how many were pruned.
    pub fn prune_expired(&mut self, now_ms: u64) -> usize {
        let before = self.active_emotes.len();
        self.active_emotes
            .retain(|event| now_ms < event.display_until_ms);
        before.saturating_sub(self.active_emotes.len())
    }

    /// Returns currently visible, unmuted emotes at `now_ms`.
    #[must_use]
    pub fn visible_emotes(&self, now_ms: u64) -> Vec<&EmoteEvent> {
        self.active_emotes
            .iter()
            .filter(|event| {
                now_ms >= event.timestamp_ms
                    && now_ms < event.display_until_ms
                    && !self.is_seat_muted(event.seat)
            })
            .collect()
    }

    /// Queries the remaining anti-spam emote tokens for `seat` at `now_ms`.
    pub fn remaining_quota(&mut self, seat: SeatId, now_ms: u64) -> u32 {
        self.buckets.entry(seat).or_default().remaining(now_ms)
    }
}
