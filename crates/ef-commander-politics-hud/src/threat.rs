//! Deterministic integer-basis-point Table Threat Radar and Archenemy ranking.

use serde::{Deserialize, Serialize};

use crate::commander_damage::CommanderDamageBoard;
use crate::deals::DealLedger;
use crate::trackers::SpecialTrackersState;

/// Per-seat board snapshot inputs consumed by the Threat Radar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatBoardInput {
    pub seat: u8,
    pub life: i32,
    pub total_power: u32,
    pub open_mana: u16,
    pub hand_count: u8,
}

impl SeatBoardInput {
    /// Standard starting Commander seat snapshot (40 life, empty board, 7 cards).
    #[must_use]
    pub fn starting_commander(seat: u8) -> Self {
        Self {
            seat,
            life: 40,
            total_power: 0,
            open_mana: 0,
            hand_count: 7,
        }
    }
}

/// Crown flags currently held by a seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SeatCrowns {
    pub monarch: bool,
    pub initiative: bool,
}

/// Component-by-component integer basis-point contribution to a seat's threat score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatThreatBreakdown {
    pub life_bps: u32,
    pub power_bps: u32,
    pub open_mana_bps: u32,
    pub hand_bps: u32,
    pub crown_bps: u32,
    pub commander_damage_bps: u32,
}

impl SeatThreatBreakdown {
    /// Sum of all threat components in integer basis points.
    #[must_use]
    pub fn total_bps(&self) -> u32 {
        self.life_bps
            .saturating_add(self.power_bps)
            .saturating_add(self.open_mana_bps)
            .saturating_add(self.hand_bps)
            .saturating_add(self.crown_bps)
            .saturating_add(self.commander_damage_bps)
    }
}

/// Ranked threat summary for a single seat in the pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatThreatSummary {
    pub seat: u8,
    pub score_bps: u32,
    pub rank: u8,
    pub is_archenemy: bool,
    pub oathbreaker_badge: bool,
    pub crowns: SeatCrowns,
    pub max_commander_damage_dealt: u16,
    pub breakdown: SeatThreatBreakdown,
}

/// Pod-wide Threat Radar ranking and current table Archenemy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableThreatRadar {
    pub archenemy_seat: Option<u8>,
    pub seats: Vec<SeatThreatSummary>,
}

/// Computes the deterministic Table Threat Radar from live pod state.
#[must_use]
pub fn compute_threat_radar(
    boards: &[SeatBoardInput],
    commander_damage: &CommanderDamageBoard,
    trackers: &SpecialTrackersState,
    deals: &DealLedger,
) -> TableThreatRadar {
    let mut seats: Vec<SeatThreatSummary> = boards
        .iter()
        .map(|board| {
            let crowns = SeatCrowns {
                monarch: trackers.monarch == Some(board.seat),
                initiative: trackers.initiative == Some(board.seat),
            };
            let max_commander_damage_dealt = commander_damage.max_damage_dealt_by(board.seat);
            let oathbreaker_badge = deals
                .reputation(board.seat)
                .is_some_and(|rep| rep.oathbreaker_badge);

            let life_clamped = board.life.max(0) as u32;
            let life_bps = life_clamped.saturating_mul(25).min(2_000);
            let power_bps = board.total_power.saturating_mul(150).min(4_500);
            let open_mana_bps = u32::from(board.open_mana).saturating_mul(200).min(2_000);
            let hand_bps = u32::from(board.hand_count).saturating_mul(125).min(1_500);
            let crown_bps =
                (if crowns.monarch { 600 } else { 0 }) + (if crowns.initiative { 500 } else { 0 });
            let commander_damage_bps = u32::from(max_commander_damage_dealt)
                .saturating_mul(80)
                .min(2_000);

            let breakdown = SeatThreatBreakdown {
                life_bps,
                power_bps,
                open_mana_bps,
                hand_bps,
                crown_bps,
                commander_damage_bps,
            };

            SeatThreatSummary {
                seat: board.seat,
                score_bps: breakdown.total_bps(),
                rank: 0,
                is_archenemy: false,
                oathbreaker_badge,
                crowns,
                max_commander_damage_dealt,
                breakdown,
            }
        })
        .collect();

    seats.sort_by(|a, b| b.score_bps.cmp(&a.score_bps).then(a.seat.cmp(&b.seat)));

    let archenemy_seat = seats.first().map(|s| s.seat);
    for (idx, summary) in seats.iter_mut().enumerate() {
        summary.rank = u8::try_from(idx.saturating_add(1)).unwrap_or(u8::MAX);
        summary.is_archenemy = idx == 0;
    }

    TableThreatRadar {
        archenemy_seat,
        seats,
    }
}
