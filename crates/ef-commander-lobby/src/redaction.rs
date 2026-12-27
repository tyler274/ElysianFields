//! Per-seat hidden-zone redaction and circular delayed spectator feed.

use std::collections::VecDeque;

use ef_mtg_rules::{PlayerId, ZoneKind};
use serde::{Deserialize, Serialize};

/// Default tick delay enforced before spectator frames become visible.
pub const DEFAULT_SPECTATOR_DELAY_TICKS: u32 = 30;

/// Hard upper bound on `SpectatorFeed` ring pre-allocation and retained frames.
pub const MAX_SPECTATOR_FEED_CAP: usize = 4_096;

#[inline]
fn bounded_feed_capacity(delay_ticks: u32) -> usize {
    (delay_ticks as usize)
        .saturating_add(2)
        .min(MAX_SPECTATOR_FEED_CAP)
}

/// Full authoritative zone snapshot for one seat (must NEVER be sent directly to opponents).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatZoneSnapshot {
    /// Owning seat identifier.
    pub player_id: PlayerId,
    /// Public battlefield permanent names.
    pub battlefield: Vec<String>,
    /// Public graveyard card names.
    pub graveyard: Vec<String>,
    /// Public face-up exiled card names.
    pub exile_face_up: Vec<String>,
    /// Public command-zone card names.
    pub command_zone: Vec<String>,
    /// Public stack entries owned by this seat.
    pub stack: Vec<String>,
    /// Private hand card names (visible strictly to `player_id`).
    pub hand: Vec<String>,
    /// Private library card names in top-to-bottom order (hidden from everyone, CR 401.2).
    pub library_order: Vec<String>,
    /// Private face-down exiled card names (hidden from opponents and spectators).
    pub exile_face_down: Vec<String>,
}

impl SeatZoneSnapshot {
    /// Returns the card count for a given rules [`ZoneKind`].
    #[must_use]
    pub fn zone_count(&self, kind: ZoneKind) -> usize {
        match kind {
            ZoneKind::Battlefield => self.battlefield.len(),
            ZoneKind::Graveyard => self.graveyard.len(),
            ZoneKind::Exile => self.exile_face_up.len() + self.exile_face_down.len(),
            ZoneKind::Command => self.command_zone.len(),
            ZoneKind::Stack => self.stack.len(),
            ZoneKind::Hand => self.hand.len(),
            ZoneKind::Library => self.library_order.len(),
        }
    }
}

/// Fog-of-war redacted zone projection safe to send to a specific viewer or spectator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedZoneView {
    /// Seat represented by this view.
    pub player_id: PlayerId,
    /// `true` strictly when the receiving viewer owns this seat.
    pub is_self: bool,
    /// Public battlefield permanent names.
    pub battlefield: Vec<String>,
    /// Public graveyard card names.
    pub graveyard: Vec<String>,
    /// Public face-up exiled card names.
    pub exile_face_up: Vec<String>,
    /// Public command-zone card names.
    pub command_zone: Vec<String>,
    /// Public stack entries owned by this seat.
    pub stack: Vec<String>,
    /// Exact number of cards in hand (always revealed).
    pub hand_count: usize,
    /// Exact number of cards remaining in library (always revealed).
    pub library_count: usize,
    /// Exact number of face-down exiled cards (always revealed).
    pub face_down_exile_count: usize,
    /// Viewer's own hand contents; strictly `None` for opponents and spectators.
    pub own_hand: Option<Vec<String>>,
}

impl RedactedZoneView {
    /// Returns `true` if `card_name` appears anywhere inside this redacted projection.
    #[must_use]
    pub fn exposes_card_name(&self, card_name: &str) -> bool {
        let in_public = self.battlefield.iter().any(|c| c == card_name)
            || self.graveyard.iter().any(|c| c == card_name)
            || self.exile_face_up.iter().any(|c| c == card_name)
            || self.command_zone.iter().any(|c| c == card_name)
            || self.stack.iter().any(|c| c == card_name);
        let in_own_hand = self
            .own_hand
            .as_ref()
            .is_some_and(|hand| hand.iter().any(|c| c == card_name));
        in_public || in_own_hand
    }
}

/// Projects authoritative seat snapshots into viewer-safe redacted views.
///
/// - `viewer == Some(seat)` reveals `own_hand` strictly for `seat`.
/// - `viewer == None` represents a spectator and redacts EVERY seat's hand.
/// - `library_order` and `exile_face_down` are NEVER exposed to any viewer.
#[must_use]
pub fn redact_for_viewer(
    full_seats: &[SeatZoneSnapshot],
    viewer: Option<PlayerId>,
) -> Vec<RedactedZoneView> {
    let mut views: Vec<RedactedZoneView> = full_seats
        .iter()
        .map(|seat| {
            let is_self = viewer == Some(seat.player_id);
            RedactedZoneView {
                player_id: seat.player_id,
                is_self,
                battlefield: seat.battlefield.clone(),
                graveyard: seat.graveyard.clone(),
                exile_face_up: seat.exile_face_up.clone(),
                command_zone: seat.command_zone.clone(),
                stack: seat.stack.clone(),
                hand_count: seat.hand.len(),
                library_count: seat.library_order.len(),
                face_down_exile_count: seat.exile_face_down.len(),
                own_hand: if is_self {
                    Some(seat.hand.clone())
                } else {
                    None
                },
            }
        })
        .collect();
    views.sort_by_key(|view| view.player_id);
    views
}

/// Fully redacted frame queued inside [`SpectatorFeed`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpectatorFrame {
    /// Monotonic simulation tick when this snapshot was captured.
    pub tick: u64,
    /// Spectator-redacted view of every seat (zero private card names).
    pub views: Vec<RedactedZoneView>,
}

/// Circular delay buffer guaranteeing spectators never view live windows early.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpectatorFeed {
    /// Minimum tick delay before a pushed frame becomes visible.
    delay_ticks: u32,
    /// Bounded circular buffer of pre-redacted spectator frames.
    buffer: VecDeque<SpectatorFrame>,
}

impl Default for SpectatorFeed {
    fn default() -> Self {
        Self::new(DEFAULT_SPECTATOR_DELAY_TICKS)
    }
}

impl SpectatorFeed {
    /// Creates a new spectator feed enforcing `delay_ticks` of broadcast delay.
    ///
    /// Pre-allocation is capped at [`MAX_SPECTATOR_FEED_CAP`] to prevent OOM on
    /// untrusted `delay_ticks` values or `usize` overflow on 32-bit targets.
    #[must_use]
    pub fn new(delay_ticks: u32) -> Self {
        Self {
            delay_ticks,
            buffer: VecDeque::with_capacity(bounded_feed_capacity(delay_ticks)),
        }
    }

    /// Configured delay in ticks before frames become visible.
    #[must_use]
    pub const fn delay_ticks(&self) -> u32 {
        self.delay_ticks
    }

    /// Number of frames currently retained in the circular buffer.
    #[must_use]
    pub fn buffered_len(&self) -> usize {
        self.buffer.len()
    }

    /// Redacts `full_seats` with `viewer = None` and appends the frame to the circular buffer.
    ///
    /// Old frames strictly older than the newest ready frame are evicted once the buffer
    /// exceeds its ring capacity so memory remains bounded.
    pub fn push_frame(&mut self, tick: u64, full_seats: &[SeatZoneSnapshot]) {
        let frame = SpectatorFrame {
            tick,
            views: redact_for_viewer(full_seats, None),
        };
        if let Some(back) = self.buffer.back_mut()
            && back.tick == tick
        {
            *back = frame;
            return;
        }
        self.buffer.push_back(frame);
        let max_len = bounded_feed_capacity(self.delay_ticks);
        while self.buffer.len() > max_len {
            let _ = self.buffer.pop_front();
        }
    }

    /// Returns the newest frame eligible for spectator display at `current_tick`.
    ///
    /// Returns `None` until at least one frame satisfies
    /// `current_tick >= frame.tick && current_tick - frame.tick >= u64::from(delay_ticks)`.
    #[must_use]
    pub fn latest_visible(&self, current_tick: u64) -> Option<&SpectatorFrame> {
        let delay = u64::from(self.delay_ticks);
        self.buffer
            .iter()
            .rev()
            .find(|frame| current_tick >= frame.tick && current_tick - frame.tick >= delay)
    }

    /// Drains all frames eligible for spectator display at `current_tick` in tick order.
    pub fn drain_ready(&mut self, current_tick: u64) -> Vec<SpectatorFrame> {
        let delay = u64::from(self.delay_ticks);
        let mut ready = Vec::new();
        while let Some(front) = self.buffer.front() {
            if current_tick >= front.tick && current_tick - front.tick >= delay {
                if let Some(frame) = self.buffer.pop_front() {
                    ready.push(frame);
                }
            } else {
                break;
            }
        }
        ready
    }
}
