//! Delayed caster overlay, hand-reveal gating, and broadcast frame assembly.

use std::collections::BTreeMap;

use ef_arena_table_ux::StackOverlayLayout;
use ef_commander_lobby::{
    DEFAULT_SPECTATOR_DELAY_TICKS, SeatZoneSnapshot, SpectatorFeed, SpectatorFrame,
};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::moments::ClipBookmark;
use crate::win_prob::{WinProbInput, compute_win_probability_bps};

/// Display policy governing whether delayed hands are shown to the viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpectatorOverlayMode {
    /// Public spectator mode: all seats have `revealed_hand == None`.
    DelayRedacted,
    /// Caster booth mode: hands are revealed ONLY from frames that have cleared delay ticks.
    CasterHandRevealDelayed,
}

/// Errors emitted when querying or gating delayed caster overlay data.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BroadcastOverlayError {
    /// Attempted to access hand contents from a tick that has not cleared broadcast delay.
    #[error(
        "frame at tick {requested_tick} has not cleared spectator delay {delay_ticks} (current tick {current_tick})"
    )]
    FrameNotYetCleared {
        /// Tick whose private hand data was requested.
        requested_tick: u64,
        /// Current authoritative simulation tick.
        current_tick: u64,
        /// Configured broadcast delay in ticks.
        delay_ticks: u32,
    },
    /// Requested tick is no longer present in the bounded ring buffer.
    #[error("frame at tick {requested_tick} is unavailable in the delayed caster buffer")]
    FrameUnavailable {
        /// Missing tick.
        requested_tick: u64,
    },
    /// Requested player seat is missing from the cleared frame.
    #[error("player {player_id:?} not found in frame at tick {tick}")]
    SeatNotFound {
        /// Tick inspected.
        tick: u64,
        /// Missing player identifier.
        player_id: PlayerId,
    },
}

/// Public match telemetry supplied alongside authoritative zone snapshots for a seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatBroadcastTelemetry {
    /// Seat identifier.
    pub player_id: PlayerId,
    /// Display name shown on the overlay plate.
    pub display_name: String,
    /// Current life total.
    pub life: i32,
    /// Highest commander damage taken from any single opposing commander.
    pub commander_damage_taken: i32,
    /// Abstracted board threat score used by the win-probability estimator.
    pub board_threat: u32,
}

/// Single player's caster overlay panel rendered inside a [`BroadcastFrame`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CasterSeatPanel {
    /// Seat identifier.
    pub player_id: PlayerId,
    /// Display name rendered on the broadcast plate.
    pub display_name: String,
    /// Current life total.
    pub life: i32,
    /// Highest commander damage taken from any single opposing commander.
    pub commander_damage_taken: i32,
    /// Number of cards currently in hand (always visible).
    pub hand_count: usize,
    /// Hand contents; strictly `Some` only in [`SpectatorOverlayMode::CasterHandRevealDelayed`]
    /// for frames that have cleared [`SpectatorFeed`] delay ticks.
    pub revealed_hand: Option<Vec<String>>,
    /// Deterministic win-probability share in basis points (`0..=10_000`).
    pub win_prob_bps: u16,
}

/// Complete broadcast overlay frame emitted for spectators or casters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BroadcastFrame {
    /// Simulation tick of the delayed snapshot represented by this frame.
    pub tick: u64,
    /// Delay ticks enforced before this snapshot became eligible for broadcast.
    pub delay_ticks: u32,
    /// Overlay redaction mode active when this frame was built.
    pub mode: SpectatorOverlayMode,
    /// Sorted per-seat overlay panels.
    pub seats: Vec<CasterSeatPanel>,
    /// Active turn player at this snapshot tick.
    pub active_turn: PlayerId,
    /// Optional concise summary of the highlighted stack entry.
    pub stack_highlight: Option<String>,
    /// Optional pinned moment bookmark active during this snapshot tick.
    pub pinned_moment: Option<ClipBookmark>,
}

impl BroadcastFrame {
    /// Returns `true` if any seat panel exposes revealed hand contents.
    #[must_use]
    pub fn has_revealed_hands(&self) -> bool {
        self.seats.iter().any(|seat| seat.revealed_hand.is_some())
    }

    /// Returns `true` if `card_name` appears in any revealed hand or `stack_highlight`.
    #[must_use]
    pub fn exposes_card_name(&self, card_name: &str) -> bool {
        if card_name.is_empty() {
            return false;
        }
        let in_hands = self.seats.iter().any(|seat| {
            seat.revealed_hand
                .as_ref()
                .is_some_and(|hand| hand.iter().any(|c| c == card_name))
        });
        let in_stack = self
            .stack_highlight
            .as_deref()
            .is_some_and(|highlight| highlight.contains(card_name));
        in_hands || in_stack
    }

    /// Sum of win-probability basis points across all seat panels.
    #[must_use]
    pub fn total_win_prob_bps(&self) -> u32 {
        self.seats
            .iter()
            .map(|seat| u32::from(seat.win_prob_bps))
            .sum()
    }
}

/// Builds a concise stack highlight headline from an [`ef_arena_table_ux::StackOverlayLayout`].
#[must_use]
pub fn summarize_stack_highlight(layout: &StackOverlayLayout) -> Option<String> {
    if let Some(banner) = layout.loop_banners.first() {
        return Some(format!(
            "{} (x{} loop: {})",
            banner.trigger_label, banner.repetition_count, banner.cumulative_summary
        ));
    }
    let top = layout.clusters.first()?;
    if top.count > 1 {
        Some(format!(
            "{} (x{}: {})",
            top.representative_entry.label, top.count, top.cumulative_summary
        ))
    } else {
        Some(top.representative_entry.label.clone())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct DelayedCasterMeta {
    active_turn: PlayerId,
    stack_highlight: Option<String>,
    pinned_moment: Option<ClipBookmark>,
    telemetry_by_seat: BTreeMap<PlayerId, SeatBroadcastTelemetry>,
    hands_by_seat: BTreeMap<PlayerId, Vec<String>>,
}

/// Delay-gated broadcast feed backed by [`ef_commander_lobby::SpectatorFeed`].
///
/// Hand contents stored for caster booths are strictly inaccessible until
/// `self.spectator_feed.latest_visible(current_tick)` clears the corresponding frame tick.
/// Library order and face-down exile contents are never stored or exposed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelayedCasterFeed {
    spectator_feed: SpectatorFeed,
    caster_meta: BTreeMap<u64, DelayedCasterMeta>,
}

impl Default for DelayedCasterFeed {
    fn default() -> Self {
        Self::new(DEFAULT_SPECTATOR_DELAY_TICKS)
    }
}

impl DelayedCasterFeed {
    /// Creates a new delayed caster feed enforcing `delay_ticks` before frames clear.
    #[must_use]
    pub fn new(delay_ticks: u32) -> Self {
        Self {
            spectator_feed: SpectatorFeed::new(delay_ticks),
            caster_meta: BTreeMap::new(),
        }
    }

    /// Configured delay in ticks enforced by the underlying [`SpectatorFeed`].
    #[must_use]
    pub const fn delay_ticks(&self) -> u32 {
        self.spectator_feed.delay_ticks()
    }

    /// Number of frames retained in the underlying [`SpectatorFeed`] ring buffer.
    #[must_use]
    pub fn buffered_len(&self) -> usize {
        self.spectator_feed.buffered_len()
    }

    /// Returns the newest redacted [`SpectatorFrame`] cleared at `current_tick`.
    #[must_use]
    pub fn latest_cleared_spectator_frame(&self, current_tick: u64) -> Option<&SpectatorFrame> {
        self.spectator_feed.latest_visible(current_tick)
    }

    /// Records a snapshot tick into both the authoritative [`SpectatorFeed`] and
    /// delay-gated caster metadata store.
    ///
    /// Library order and face-down exile contents are intentionally discarded on ingest.
    pub fn push_snapshot(
        &mut self,
        tick: u64,
        full_seats: &[SeatZoneSnapshot],
        telemetry: &[SeatBroadcastTelemetry],
        active_turn: PlayerId,
        stack_highlight: Option<String>,
        pinned_moment: Option<ClipBookmark>,
    ) {
        self.spectator_feed.push_frame(tick, full_seats);

        let mut telemetry_by_seat = BTreeMap::new();
        for item in telemetry {
            let _ = telemetry_by_seat.insert(item.player_id, item.clone());
        }

        let mut hands_by_seat = BTreeMap::new();
        for seat in full_seats {
            let _ = hands_by_seat.insert(seat.player_id, seat.hand.clone());
        }

        let _ = self.caster_meta.insert(
            tick,
            DelayedCasterMeta {
                active_turn,
                stack_highlight,
                pinned_moment,
                telemetry_by_seat,
                hands_by_seat,
            },
        );

        let max_len = (self.spectator_feed.delay_ticks() as usize).saturating_add(2);
        while self.caster_meta.len() > max_len {
            let _ = self.caster_meta.pop_first();
        }
    }

    /// Builds the newest broadcast frame eligible at `current_tick` under `mode`.
    ///
    /// Returns `None` until [`SpectatorFeed::latest_visible`] clears a frame.
    /// In [`SpectatorOverlayMode::DelayRedacted`], `revealed_hand` is always `None`.
    /// In [`SpectatorOverlayMode::CasterHandRevealDelayed`], hands are populated strictly
    /// from the cleared frame tick returned by [`SpectatorFeed`].
    #[must_use]
    pub fn build_frame(
        &self,
        current_tick: u64,
        mode: SpectatorOverlayMode,
    ) -> Option<BroadcastFrame> {
        let cleared = self.spectator_feed.latest_visible(current_tick)?;
        let meta = self.caster_meta.get(&cleared.tick)?;

        let mut win_inputs = Vec::with_capacity(cleared.views.len());
        for view in &cleared.views {
            let info = meta.telemetry_by_seat.get(&view.player_id);
            win_inputs.push(WinProbInput {
                player_id: view.player_id,
                life: info.map_or(40, |t| t.life),
                hand_count: view.hand_count,
                board_threat: info.map_or(0, |t| t.board_threat),
                commander_damage_taken: info.map_or(0, |t| t.commander_damage_taken),
            });
        }
        let probs: BTreeMap<PlayerId, u16> = compute_win_probability_bps(&win_inputs)
            .into_iter()
            .collect();

        let seats = cleared
            .views
            .iter()
            .map(|view| {
                let info = meta.telemetry_by_seat.get(&view.player_id);
                let display_name = info.map_or_else(
                    || format!("Seat {}", view.player_id.0),
                    |t| t.display_name.clone(),
                );
                let revealed_hand = match mode {
                    SpectatorOverlayMode::DelayRedacted => None,
                    SpectatorOverlayMode::CasterHandRevealDelayed => {
                        debug_assert!(view.own_hand.is_none());
                        meta.hands_by_seat.get(&view.player_id).cloned()
                    }
                };
                CasterSeatPanel {
                    player_id: view.player_id,
                    display_name,
                    life: info.map_or(40, |t| t.life),
                    commander_damage_taken: info.map_or(0, |t| t.commander_damage_taken),
                    hand_count: view.hand_count,
                    revealed_hand,
                    win_prob_bps: probs.get(&view.player_id).copied().unwrap_or(0),
                }
            })
            .collect();

        Some(BroadcastFrame {
            tick: cleared.tick,
            delay_ticks: self.spectator_feed.delay_ticks(),
            mode,
            seats,
            active_turn: meta.active_turn,
            stack_highlight: meta.stack_highlight.clone(),
            pinned_moment: meta.pinned_moment.clone(),
        })
    }

    /// Explicitly requests a single seat's delayed hand at `target_tick`, refusing any
    /// frame that has not cleared [`SpectatorFeed`] delay ticks by `current_tick`.
    pub fn try_reveal_hand_at(
        &self,
        current_tick: u64,
        target_tick: u64,
        player_id: PlayerId,
    ) -> Result<Vec<String>, BroadcastOverlayError> {
        let delay_ticks = self.spectator_feed.delay_ticks();
        let delay = u64::from(delay_ticks);
        if current_tick < target_tick || current_tick - target_tick < delay {
            return Err(BroadcastOverlayError::FrameNotYetCleared {
                requested_tick: target_tick,
                current_tick,
                delay_ticks,
            });
        }
        let cleared = self.spectator_feed.latest_visible(current_tick).ok_or(
            BroadcastOverlayError::FrameNotYetCleared {
                requested_tick: target_tick,
                current_tick,
                delay_ticks,
            },
        )?;
        if target_tick > cleared.tick {
            return Err(BroadcastOverlayError::FrameNotYetCleared {
                requested_tick: target_tick,
                current_tick,
                delay_ticks,
            });
        }
        let meta =
            self.caster_meta
                .get(&target_tick)
                .ok_or(BroadcastOverlayError::FrameUnavailable {
                    requested_tick: target_tick,
                })?;
        meta.hands_by_seat
            .get(&player_id)
            .cloned()
            .ok_or(BroadcastOverlayError::SeatNotFound {
                tick: target_tick,
                player_id,
            })
    }
}
