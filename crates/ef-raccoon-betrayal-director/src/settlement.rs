//! Strictly conserved integer loot and bounty extraction settlement.

use std::collections::BTreeMap;

use ef_mtg_rules::PlayerId;
use ef_pvpve_betrayal_engine::{
    BADGE_ARCH_RACCOON, BADGE_BOUNTY_HUNTER, BADGE_LOYAL_TRAILBLAZER, BADGE_TRASH_CAN_SURVIVOR,
    PvPvERaidSession, RaidPhase, settle_raid,
};
use serde::{Deserialize, Serialize};

use crate::error::DirectorError;

/// Terminal outcome classification of a Trashy Raccoon 1v3 betrayal raid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectorOutcome {
    /// Loyalists defeated the raid boss (and survived the betrayal).
    CoOpVictory,
    /// The Trashy Raccoon extracted with the heist or eliminated all loyalists.
    TraitorHeistVictory,
    /// Double-loss: the raid boss wiped the entire table (neither side claims the vault).
    DoubleLossBossWipe,
}

impl DirectorOutcome {
    /// Maps an `ef_pvpve_betrayal_engine::RaidPhase` terminal state to a [`DirectorOutcome`].
    #[must_use]
    pub const fn from_raid_phase(phase: RaidPhase) -> Option<Self> {
        match phase {
            RaidPhase::SurvivorsWin => Some(Self::CoOpVictory),
            RaidPhase::ArchRaccoonWins => Some(Self::TraitorHeistVictory),
            RaidPhase::BossWins => Some(Self::DoubleLossBossWipe),
            RaidPhase::Lobby | RaidPhase::CoOpBossFight | RaidPhase::BetrayalRevealed1v3 => None,
        }
    }
}

/// Conserved payout record for a single raid seat at settlement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectorSeatPayout {
    /// Seated player identifier.
    pub player_id: PlayerId,
    /// True if this seat held the hidden/revealed Trashy Raccoon contract.
    pub is_traitor: bool,
    /// True if this seat was subjected to a passed emergency vote-kick.
    pub vote_ejected: bool,
    /// Personal gold retained after in-raid transfers (skims, heist, bounty, vote penalties).
    pub personal_gold_kept: u32,
    /// Gold awarded from the shared team vault during settlement.
    pub vault_share_gold: u32,
    /// Gold awarded from remaining bounty escrow during settlement.
    pub bounty_share_gold: u32,
    /// Cumulative gold transferred out of this seat via emergency vote penalties (audit only).
    pub vote_penalty_paid: u32,
    /// Total final gold credited (`personal_gold_kept + vault_share_gold + bounty_share_gold`).
    pub total_gold: u32,
    /// Astral shards awarded at settlement.
    pub shards: u32,
    /// Earned thematic title badge.
    pub badge: String,
}

/// Full conserved settlement ledger reconciling both gold and shard pools with zero drift.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectorPayoutLedger {
    /// Raid session identifier.
    pub session_id: String,
    /// Terminal outcome that closed the raid.
    pub outcome: DirectorOutcome,
    /// Total gold present at session initialization.
    pub initial_gold_pool: u64,
    /// Sum of `total_gold` across all 4 seat payouts.
    pub distributed_gold: u64,
    /// Gold retained by the boss on `DoubleLossBossWipe` (strictly `0` on wins).
    pub boss_retained_gold: u64,
    /// Cumulative gold moved by emergency vote penalties (already inside seat balances).
    pub vote_penalty_volume_gold: u64,
    /// Total shard pool present at session initialization.
    pub initial_shards_pool: u64,
    /// Sum of `shards` across all 4 seat payouts.
    pub distributed_shards: u64,
    /// Shards retained by the boss on `DoubleLossBossWipe` (strictly `0` on wins).
    pub boss_retained_shards: u64,
    /// Guaranteed `true` only when both integer conservation equations hold exactly.
    pub conservation_verified: bool,
    /// Per-seat payouts sorted deterministically by `PlayerId`.
    pub payouts: Vec<DirectorSeatPayout>,
}

/// Settles a terminal raid session into a strictly conserved [`DirectorPayoutLedger`].
///
/// Cross-checks `ef_pvpve_betrayal_engine::settle_raid` directly and guarantees:
/// - `distributed_gold + boss_retained_gold == initial_gold_pool`
/// - `distributed_shards + boss_retained_shards == initial_shards_pool`
pub fn settle_director_ledger(
    session: &PvPvERaidSession,
    traitor_seat: PlayerId,
    vote_ejected_seats: &[PlayerId],
    vote_penalties_paid: &BTreeMap<PlayerId, u32>,
) -> Result<DirectorPayoutLedger, DirectorError> {
    let outcome = DirectorOutcome::from_raid_phase(session.phase).ok_or(DirectorError::Raid(
        ef_pvpve_betrayal_engine::RaidError::RaidNotTerminal {
            phase: session.phase,
        },
    ))?;

    // Reuse the authoritative engine settler to cross-verify vault/bounty/shard distribution.
    let engine_report = settle_raid(session)?;

    let mut payouts = Vec::with_capacity(engine_report.payouts.len());
    let mut distributed_gold = 0u64;
    let mut distributed_shards = 0u64;
    let mut vote_penalty_volume_gold = 0u64;

    for p in engine_report.payouts {
        let personal_gold_kept = session
            .seats
            .get(&p.player_id)
            .map_or(0, |seat| seat.personal_gold);
        let penalty_paid = vote_penalties_paid.get(&p.player_id).copied().unwrap_or(0);
        vote_penalty_volume_gold = vote_penalty_volume_gold.saturating_add(u64::from(penalty_paid));

        let badge = assign_director_badge(
            outcome,
            p.player_id == traitor_seat,
            session.betrayer_killer == Some(p.player_id),
            p.title_badge,
        );

        let expected_seat_total = personal_gold_kept
            .saturating_add(p.vault_share_gold)
            .saturating_add(p.bounty_payout_gold);
        if expected_seat_total != p.final_gold {
            return Err(DirectorError::ConservationViolation {
                resource: "gold",
                expected: u64::from(expected_seat_total),
                actual: u64::from(p.final_gold),
            });
        }

        distributed_gold = distributed_gold.saturating_add(u64::from(p.final_gold));
        distributed_shards = distributed_shards.saturating_add(u64::from(p.shards));

        payouts.push(DirectorSeatPayout {
            player_id: p.player_id,
            is_traitor: p.player_id == traitor_seat,
            vote_ejected: vote_ejected_seats.contains(&p.player_id),
            personal_gold_kept,
            vault_share_gold: p.vault_share_gold,
            bounty_share_gold: p.bounty_payout_gold,
            vote_penalty_paid: penalty_paid,
            total_gold: p.final_gold,
            shards: p.shards,
            badge,
        });
    }

    let initial_gold_pool = u64::from(session.initial_total_gold);
    let boss_retained_gold = u64::from(engine_report.unallocated_gold);
    if distributed_gold.saturating_add(boss_retained_gold) != initial_gold_pool {
        return Err(DirectorError::ConservationViolation {
            resource: "gold",
            expected: initial_gold_pool,
            actual: distributed_gold.saturating_add(boss_retained_gold),
        });
    }

    let initial_shards_pool = u64::from(session.initial_total_shards);
    let boss_retained_shards = u64::from(engine_report.unallocated_shards);
    if distributed_shards.saturating_add(boss_retained_shards) != initial_shards_pool {
        return Err(DirectorError::ConservationViolation {
            resource: "shards",
            expected: initial_shards_pool,
            actual: distributed_shards.saturating_add(boss_retained_shards),
        });
    }

    Ok(DirectorPayoutLedger {
        session_id: session.session_id.clone(),
        outcome,
        initial_gold_pool,
        distributed_gold,
        boss_retained_gold,
        vote_penalty_volume_gold,
        initial_shards_pool,
        distributed_shards,
        boss_retained_shards,
        conservation_verified: true,
        payouts,
    })
}

fn assign_director_badge(
    outcome: DirectorOutcome,
    is_traitor: bool,
    killed_traitor: bool,
    fallback: String,
) -> String {
    if is_traitor {
        match outcome {
            DirectorOutcome::TraitorHeistVictory => BADGE_ARCH_RACCOON.to_owned(),
            DirectorOutcome::CoOpVictory | DirectorOutcome::DoubleLossBossWipe => fallback,
        }
    } else if killed_traitor {
        BADGE_BOUNTY_HUNTER.to_owned()
    } else {
        match outcome {
            DirectorOutcome::CoOpVictory => BADGE_LOYAL_TRAILBLAZER.to_owned(),
            DirectorOutcome::TraitorHeistVictory | DirectorOutcome::DoubleLossBossWipe => {
                BADGE_TRASH_CAN_SURVIVOR.to_owned()
            }
        }
    }
}
