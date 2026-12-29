//! View-scoped hidden-information redaction for spectators, seated players, and post-game judges.

use std::collections::BTreeSet;

use ef_spectator_broadcast_ui::{BroadcastFrame, ClipBookmark, SpectatorOverlayMode};
use ef_stage3d_theater_player::CameraShotKind;
use serde::{Deserialize, Serialize};

use crate::error::ReplayTheaterError;
use crate::format::{ReplaySeat, ReplayState};

/// Viewer authority scope controlling which private zones are exposed on a redacted replay frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplayViewScope {
    /// Public broadcast spectator: public zones and hidden-zone counts only. Zero private cards.
    BroadcastSpectator,
    /// Specific seated player: own hand and own face-down exile visible; all libraries and
    /// opponents' private zones remain hidden (counts only).
    Seat(u8),
    /// Post-game referee/judge audit: full zone visibility allowed ONLY once the match concludes.
    PostGameJudge,
}

impl ReplayViewScope {
    /// Human-readable view label for error diagnostics.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::BroadcastSpectator => "broadcast_spectator",
            Self::Seat(_) => "seat",
            Self::PostGameJudge => "post_game_judge",
        }
    }
}

/// View-scoped projection of a single player's zones inside a [`RedactedReplayFrame`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedSeatState {
    /// Zero-based seat identifier.
    pub seat_id: u8,
    /// Current life total (public).
    pub life: i32,
    /// Highest single-commander damage taken (public).
    pub commander_damage_taken: i32,
    /// Accumulated poison counters (public).
    pub poison: u32,
    /// Elimination flag (public).
    pub eliminated: bool,
    /// Public battlefield permanents.
    pub battlefield: Vec<String>,
    /// Public graveyard cards.
    pub graveyard: Vec<String>,
    /// Public face-up exile zone.
    pub exile_face_up: Vec<String>,
    /// Public command zone cards.
    pub command_zone: Vec<String>,
    /// Card count in hand (always public).
    pub hand_count: usize,
    /// Card count in library (always public).
    pub library_count: usize,
    /// Card count in face-down exile (always public).
    pub exile_face_down_count: usize,
    /// Hand contents when permitted by [`ReplayViewScope`].
    pub hand: Option<Vec<String>>,
    /// Library order when permitted by [`ReplayViewScope::PostGameJudge`] post-game.
    pub library: Option<Vec<String>>,
    /// Face-down exile contents when permitted by [`ReplayViewScope`].
    pub exile_face_down: Option<Vec<String>>,
}

/// Redacted single-tick replay snapshot safe to ship to the declared [`ReplayViewScope`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedReplayFrame {
    /// Viewer scope this snapshot was projected for.
    pub view: ReplayViewScope,
    /// Simulation tick.
    pub tick: u64,
    /// Frame sequence counter.
    pub seq: u64,
    /// Seat ID holding the active turn.
    pub active_seat: u8,
    /// 1-based game turn counter.
    pub turn_number: u32,
    /// Phase label.
    pub phase_label: String,
    /// Public stack entries.
    pub stack: Vec<String>,
    /// Redacted per-seat projections.
    pub seats: Vec<RedactedSeatState>,
    /// Deterministic win-probability basis points per seat.
    pub win_prob_bps: Vec<u16>,
    /// Optional Stage3D camera preset hint.
    pub camera_shot: Option<CameraShotKind>,
    /// Optional adaptive music hint.
    pub music_state_hint: Option<String>,
}

impl RedactedReplayFrame {
    /// Returns `true` if `card_name` appears in any revealed private zone (`hand`, `library`,
    /// or `exile_face_down`) of this frame.
    #[must_use]
    pub fn exposes_in_private_zone(&self, card_name: &str) -> bool {
        self.seats.iter().any(|seat| {
            seat.hand
                .as_ref()
                .is_some_and(|cards| cards.iter().any(|c| c == card_name))
                || seat
                    .library
                    .as_ref()
                    .is_some_and(|cards| cards.iter().any(|c| c == card_name))
                || seat
                    .exile_face_down
                    .as_ref()
                    .is_some_and(|cards| cards.iter().any(|c| c == card_name))
        })
    }

    /// Returns `true` if any seat exposes revealed hand contents.
    #[must_use]
    pub fn has_any_revealed_hand(&self) -> bool {
        self.seats.iter().any(|s| s.hand.is_some())
    }

    /// Returns `true` if any seat exposes library contents.
    #[must_use]
    pub fn has_any_revealed_library(&self) -> bool {
        self.seats.iter().any(|s| s.library.is_some())
    }

    /// Projects this redacted frame into an [`ef_spectator_broadcast_ui::BroadcastFrame`] overlay.
    ///
    /// Hand contents are forwarded ONLY when `mode == SpectatorOverlayMode::CasterHandRevealDelayed`
    /// and the frame's view already permits revealing hands; library and face-down exile zones are
    /// never forwarded into broadcast overlays.
    pub fn to_broadcast_frame(
        &self,
        seat_meta: &[ReplaySeat],
        delay_ticks: u32,
        mode: SpectatorOverlayMode,
        pinned_moment: Option<&ClipBookmark>,
    ) -> Result<BroadcastFrame, ReplayTheaterError> {
        let seats_json: Vec<serde_json::Value> = self
            .seats
            .iter()
            .enumerate()
            .map(|(idx, seat)| {
                let display_name = seat_meta
                    .iter()
                    .find(|m| m.seat_id == seat.seat_id)
                    .map_or_else(
                        || format!("Seat {}", seat.seat_id),
                        |m| m.display_name.clone(),
                    );
                let revealed_hand = match mode {
                    SpectatorOverlayMode::DelayRedacted => None,
                    SpectatorOverlayMode::CasterHandRevealDelayed => seat.hand.clone(),
                };
                let win_prob_bps = self.win_prob_bps.get(idx).copied().unwrap_or(0);
                serde_json::json!({
                    "player_id": u32::from(seat.seat_id).saturating_add(1),
                    "display_name": display_name,
                    "life": seat.life,
                    "commander_damage_taken": seat.commander_damage_taken,
                    "hand_count": seat.hand_count,
                    "revealed_hand": revealed_hand,
                    "win_prob_bps": win_prob_bps,
                })
            })
            .collect();

        let stack_highlight = self.stack.last().cloned();
        let value = serde_json::json!({
            "tick": self.tick,
            "delay_ticks": delay_ticks,
            "mode": mode,
            "seats": seats_json,
            "active_turn": u32::from(self.active_seat).saturating_add(1),
            "stack_highlight": stack_highlight,
            "pinned_moment": pinned_moment,
        });
        serde_json::from_value(value)
            .map_err(|err| ReplayTheaterError::Serialization(err.to_string()))
    }
}

/// Projects an authoritative [`ReplayState`] down to the exact visibility permitted by `view`.
///
/// Fails closed if `Seat(id)` does not exist or if [`ReplayViewScope::PostGameJudge`] is requested
/// while `game_concluded` is `false`.
pub fn redact_state(
    state: &ReplayState,
    seat_meta: &[ReplaySeat],
    view: ReplayViewScope,
    game_concluded: bool,
) -> Result<RedactedReplayFrame, ReplayTheaterError> {
    match view {
        ReplayViewScope::Seat(seat_id) => {
            if !seat_meta.iter().any(|s| s.seat_id == seat_id) {
                return Err(ReplayTheaterError::InvalidSeatId {
                    seat_id,
                    seat_count: seat_meta.len(),
                });
            }
        }
        ReplayViewScope::PostGameJudge if !game_concluded => {
            return Err(ReplayTheaterError::ForbiddenRedactionLeak {
                view: view.label().to_owned(),
                reason: "post-game judge view is blocked until the match concludes".to_owned(),
            });
        }
        ReplayViewScope::BroadcastSpectator | ReplayViewScope::PostGameJudge => {}
    }

    let seats = state
        .seats
        .iter()
        .map(|seat| {
            let (hand, library, exile_face_down) = match view {
                ReplayViewScope::BroadcastSpectator => (None, None, None),
                ReplayViewScope::Seat(viewer_seat) if viewer_seat == seat.seat_id => (
                    Some(seat.hand.clone()),
                    None,
                    Some(seat.exile_face_down.clone()),
                ),
                ReplayViewScope::Seat(_) => (None, None, None),
                ReplayViewScope::PostGameJudge => (
                    Some(seat.hand.clone()),
                    Some(seat.library.clone()),
                    Some(seat.exile_face_down.clone()),
                ),
            };
            RedactedSeatState {
                seat_id: seat.seat_id,
                life: seat.life,
                commander_damage_taken: seat.commander_damage_taken,
                poison: seat.poison,
                eliminated: seat.eliminated,
                battlefield: seat.battlefield.clone(),
                graveyard: seat.graveyard.clone(),
                exile_face_up: seat.exile_face_up.clone(),
                command_zone: seat.command_zone.clone(),
                hand_count: seat.hand.len(),
                library_count: seat.library.len(),
                exile_face_down_count: seat.exile_face_down.len(),
                hand,
                library,
                exile_face_down,
            }
        })
        .collect();

    Ok(RedactedReplayFrame {
        view,
        tick: state.tick,
        seq: state.seq,
        active_seat: state.active_seat,
        turn_number: state.turn_number,
        phase_label: state.phase_label.clone(),
        stack: state.stack.clone(),
        seats,
        win_prob_bps: state.win_prob_bps.clone(),
        camera_shot: state.camera_shot,
        music_state_hint: state.music_state_hint.clone(),
    })
}

/// Programmatically verifies that no card belonging exclusively to a forbidden hidden zone in
/// `source_state` leaked into any revealed private zone of `frame`.
pub fn verify_no_hidden_leak(
    frame: &RedactedReplayFrame,
    source_state: &ReplayState,
) -> Result<(), ReplayTheaterError> {
    let mut public_cards = BTreeSet::new();
    for card in &source_state.stack {
        public_cards.insert(card.as_str());
    }
    for seat in &source_state.seats {
        for card in seat
            .battlefield
            .iter()
            .chain(&seat.graveyard)
            .chain(&seat.exile_face_up)
            .chain(&seat.command_zone)
        {
            public_cards.insert(card.as_str());
        }
    }

    match frame.view {
        ReplayViewScope::BroadcastSpectator => {
            for seat in &frame.seats {
                if seat.hand.is_some() || seat.library.is_some() || seat.exile_face_down.is_some() {
                    return Err(ReplayTheaterError::ForbiddenRedactionLeak {
                        view: frame.view.label().to_owned(),
                        reason: format!("seat {} exposed private zone to spectator", seat.seat_id),
                    });
                }
            }
        }
        ReplayViewScope::Seat(viewer_seat) => {
            for seat in &frame.seats {
                if seat.library.is_some() {
                    return Err(ReplayTheaterError::ForbiddenRedactionLeak {
                        view: frame.view.label().to_owned(),
                        reason: format!(
                            "seat {} exposed library contents to seat {viewer_seat}",
                            seat.seat_id
                        ),
                    });
                }
                if seat.seat_id != viewer_seat
                    && (seat.hand.is_some() || seat.exile_face_down.is_some())
                {
                    return Err(ReplayTheaterError::ForbiddenRedactionLeak {
                        view: frame.view.label().to_owned(),
                        reason: format!(
                            "opponent seat {} exposed hidden zone to seat {viewer_seat}",
                            seat.seat_id
                        ),
                    });
                }
            }
            // Ensure no library-only or opponent-only card leaked into viewer's own JSON projection.
            let encoded = serde_json::to_string(frame)
                .map_err(|err| ReplayTheaterError::Serialization(err.to_string()))?;
            for src in &source_state.seats {
                for card in &src.library {
                    if !card.is_empty()
                        && !public_cards.contains(card.as_str())
                        && encoded.contains(card.as_str())
                    {
                        return Err(ReplayTheaterError::ForbiddenRedactionLeak {
                            view: frame.view.label().to_owned(),
                            reason: format!("library card '{card}' leaked in seat projection"),
                        });
                    }
                }
                if src.seat_id != viewer_seat {
                    for card in src.hand.iter().chain(&src.exile_face_down) {
                        if !card.is_empty()
                            && !public_cards.contains(card.as_str())
                            && encoded.contains(card.as_str())
                        {
                            return Err(ReplayTheaterError::ForbiddenRedactionLeak {
                                view: frame.view.label().to_owned(),
                                reason: format!(
                                    "opponent hidden card '{card}' leaked to seat {viewer_seat}"
                                ),
                            });
                        }
                    }
                }
            }
        }
        ReplayViewScope::PostGameJudge => {}
    }

    Ok(())
}
