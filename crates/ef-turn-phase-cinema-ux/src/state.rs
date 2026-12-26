//! Unified `TurnPhaseCinemaState` coordinator and tick report.

use serde::{Deserialize, Serialize};

use crate::banner::{BannerKind, BannerQueue};
use crate::digest::json_digest;
use crate::emote::EmoteWheelController;
use crate::error::CinemaUxError;
use crate::flight::FlightAndPopoutTrack;
use crate::phase_rail::{PhaseRailState, PhaseRailStep, SeatId};

/// Summary returned by `TurnPhaseCinemaState::advance_clock_ms`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CinemaTickReport {
    pub clock_ms: u64,
    pub completed_banner_ids: Vec<u64>,
    pub completed_flight_ids: Vec<u64>,
    pub completed_popout_ids: Vec<u64>,
    pub pruned_emote_count: usize,
}

/// Unified MTG Arena-grade turn banner, 11-step phase rail, card-flight & emote state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnPhaseCinemaState {
    pub clock_ms: u64,
    pub reduced_motion: bool,
    pub phase_rail: PhaseRailState,
    pub banners: BannerQueue,
    pub motion: FlightAndPopoutTrack,
    pub emotes: EmoteWheelController,
}

impl TurnPhaseCinemaState {
    /// Creates a new cinema UX state anchored to the given starting turn and seats.
    #[must_use]
    pub fn new(
        turn_number: u32,
        active_seat: SeatId,
        priority_seat: SeatId,
        active_step: PhaseRailStep,
        reduced_motion: bool,
    ) -> Self {
        Self {
            clock_ms: 0,
            reduced_motion,
            phase_rail: PhaseRailState::new(turn_number, active_seat, priority_seat, active_step),
            banners: BannerQueue::new(reduced_motion),
            motion: FlightAndPopoutTrack::new(reduced_motion),
            emotes: EmoteWheelController::default(),
        }
    }

    /// Synchronizes `reduced_motion` across banner and flight/popout subsystems.
    pub fn set_reduced_motion(&mut self, enabled: bool) {
        self.reduced_motion = enabled;
        self.banners.set_reduced_motion(enabled);
        self.motion.set_reduced_motion(enabled);
    }

    /// Advances all timed subsystems by `delta_ms` using deterministic integer math.
    pub fn advance_clock_ms(&mut self, delta_ms: u64) -> CinemaTickReport {
        self.clock_ms = self.clock_ms.saturating_add(delta_ms);
        let completed_banner_ids = self.banners.tick(delta_ms);
        let (completed_flight_ids, completed_popout_ids) = self.motion.tick(delta_ms);
        let pruned_emote_count = self.emotes.prune_expired(self.clock_ms);
        CinemaTickReport {
            clock_ms: self.clock_ms,
            completed_banner_ids,
            completed_flight_ids,
            completed_popout_ids,
            pruned_emote_count,
        }
    }

    /// Enqueues a `YOUR TURN — TURN N` or `<Player>'s TURN` banner depending on `viewer_seat`.
    pub fn trigger_turn_banner(
        &mut self,
        viewer_seat: SeatId,
        active_seat: SeatId,
        active_player_name: impl Into<String>,
        turn_number: u32,
    ) -> u64 {
        let kind = if viewer_seat == active_seat {
            BannerKind::YourTurn { turn_number }
        } else {
            BannerKind::PlayerTurn {
                player_name: active_player_name.into(),
                turn_number,
            }
        };
        self.banners.enqueue(kind)
    }

    /// Enqueues the `COMBAT PHASE` transition banner.
    pub fn trigger_combat_banner(&mut self) -> u64 {
        self.banners.enqueue(BannerKind::CombatPhase)
    }

    /// Enqueues a `COMMANDER CAST!` banner.
    pub fn trigger_commander_cast(
        &mut self,
        commander_name: impl Into<String>,
        cast_count: u32,
    ) -> u64 {
        self.banners.enqueue(BannerKind::CommanderCast {
            commander_name: commander_name.into(),
            cast_count,
        })
    }

    /// Enqueues a `BOSS PHASE TRANSITION` banner.
    pub fn trigger_boss_phase(&mut self, phase_number: u8, boss_name: impl Into<String>) -> u64 {
        self.banners.enqueue(BannerKind::BossPhaseTransition {
            phase_number,
            boss_name: boss_name.into(),
        })
    }

    /// Enqueues a `RACCOON BETRAYAL!` banner.
    pub fn trigger_raccoon_betrayal(&mut self, traitor_name: impl Into<String>) -> u64 {
        self.banners.enqueue(BannerKind::RaccoonBetrayal {
            traitor_name: traitor_name.into(),
        })
    }

    /// Enqueues both a `TRIGGERED ABILITY` banner and a floating stack-side popout strip.
    pub fn trigger_ability_alert(
        &mut self,
        source_card_id: impl Into<String>,
        source_name: impl Into<String>,
        controller_seat: SeatId,
        summary_text: impl Into<String>,
        stack_slot: usize,
        popout_duration_ms: u64,
    ) -> Result<(u64, u64), CinemaUxError> {
        let name = source_name.into();
        let popout_id = self.motion.spawn_trigger_popout(
            source_card_id,
            name.clone(),
            controller_seat,
            summary_text,
            stack_slot,
            popout_duration_ms,
        )?;
        let banner_id = self
            .banners
            .enqueue(BannerKind::TriggeredAbility { source_name: name });
        Ok((banner_id, popout_id))
    }

    /// Computes a deterministic 16-hex-char FNV-1a digest of the full cinema state.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        json_digest(self)
    }
}
