//! Payout settlement, bounty ledger reconciliation, and badge assignment conserving total pool.

use std::collections::BTreeMap;

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::raid::{PvPvERaidSession, RaidError, RaidPhase};

/// Title badge awarded to loyal survivors who win the raid.
pub const BADGE_LOYAL_TRAILBLAZER: &str = "Loyal Trailblazer";

/// Title badge awarded to the revealed Trashy Raccoon betrayer.
pub const BADGE_ARCH_RACCOON: &str = "Arch-Raccoon";

/// Title badge awarded to the loyalist who lands the killing blow on the Arch-Raccoon.
pub const BADGE_BOUNTY_HUNTER: &str = "Bounty Hunter";

/// Title badge awarded to players who survive a chaotic loss or stalemate without winning.
pub const BADGE_TRASH_CAN_SURVIVOR: &str = "Trash-Can Survivor";

/// Final settled reward entry for a single raid seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerPayout {
    /// Player receiving this payout entry.
    pub player_id: PlayerId,
    /// Whether this player betrayed the raid squad.
    pub is_betrayer: bool,
    /// Total final gold held by the player after vault and bounty settlement.
    pub final_gold: u32,
    /// Portion of the shared team vault awarded during settlement.
    pub vault_share_gold: u32,
    /// Portion of remaining bounty escrow awarded during settlement.
    pub bounty_payout_gold: u32,
    /// Astral shards awarded at raid settlement.
    pub shards: u32,
    /// Earned thematic title badge.
    pub title_badge: String,
}

/// Complete economy-conserving payout and bounty report for a finished raid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaidPayoutReport {
    /// Session identifier settled.
    pub session_id: String,
    /// Terminal phase that triggered settlement.
    pub final_phase: RaidPhase,
    /// Deterministic payouts sorted by `PlayerId`.
    pub payouts: Vec<PlayerPayout>,
    /// Total gold pool present at raid start.
    pub total_gold_pool: u32,
    /// Sum of `final_gold` across all player payouts.
    pub total_gold_distributed: u32,
    /// Gold retained by the raid boss on `BossWins` (always `0` for `SurvivorsWin`/`ArchRaccoonWins`).
    pub unallocated_gold: u32,
    /// Total shard pool available for the raid.
    pub total_shards_pool: u32,
    /// Sum of `shards` across all player payouts.
    pub total_shards_distributed: u32,
    /// Shards retained by the raid boss on `BossWins` (always `0` for `SurvivorsWin`/`ArchRaccoonWins`).
    pub unallocated_shards: u32,
    /// Guaranteed `true` when both gold and shard totals match their initial pools exactly.
    pub economy_conserved: bool,
}

/// Settles a terminal [`PvPvERaidSession`] into an economy-conserving [`RaidPayoutReport`].
///
/// Conservation invariant:
/// - `sum(payout.final_gold) + unallocated_gold == total_gold_pool`
/// - `sum(payout.shards) + unallocated_shards == total_shards_pool`
pub fn settle_raid(session: &PvPvERaidSession) -> Result<RaidPayoutReport, RaidError> {
    if !session.phase.is_terminal() {
        return Err(RaidError::RaidNotTerminal {
            phase: session.phase,
        });
    }

    let vault = session.team_vault_gold;
    let escrow = session.bounty_escrow_gold;
    let total_gold_pool = session.initial_total_gold;
    let total_shards_pool = session.initial_total_shards;

    let mut vault_shares: BTreeMap<PlayerId, u32> = BTreeMap::new();
    let mut bounty_payouts: BTreeMap<PlayerId, u32> = BTreeMap::new();
    let mut shard_awards: BTreeMap<PlayerId, u32> = BTreeMap::new();
    let (unallocated_gold, unallocated_shards) = match session.phase {
        RaidPhase::SurvivorsWin => {
            let recipients = select_survivor_recipients(session);
            distribute_evenly(&recipients, vault, &mut vault_shares);
            distribute_evenly(&recipients, escrow, &mut bounty_payouts);
            distribute_evenly(&recipients, total_shards_pool, &mut shard_awards);
            (0, 0)
        }
        RaidPhase::ArchRaccoonWins => {
            let betrayers: Vec<PlayerId> = session
                .seats
                .iter()
                .filter_map(|(&id, seat)| seat.is_betrayer.then_some(id))
                .collect();
            distribute_evenly(&betrayers, vault, &mut vault_shares);
            distribute_evenly(&betrayers, escrow, &mut bounty_payouts);
            distribute_evenly(&betrayers, total_shards_pool, &mut shard_awards);
            (0, 0)
        }
        RaidPhase::BossWins => (vault.saturating_add(escrow), total_shards_pool),
        RaidPhase::Lobby | RaidPhase::CoOpBossFight | RaidPhase::BetrayalRevealed1v3 => {
            return Err(RaidError::RaidNotTerminal {
                phase: session.phase,
            });
        }
    };

    let mut payouts = Vec::with_capacity(session.seats.len());
    let mut distributed_gold_u64 = 0u64;
    let mut distributed_shards_u64 = 0u64;

    for (&player_id, seat) in &session.seats {
        let vault_share_gold = vault_shares.get(&player_id).copied().unwrap_or(0);
        let bounty_payout_gold = bounty_payouts.get(&player_id).copied().unwrap_or(0);
        let shards = shard_awards.get(&player_id).copied().unwrap_or(0);
        let final_gold = seat
            .personal_gold
            .saturating_add(vault_share_gold)
            .saturating_add(bounty_payout_gold);
        let title_badge = assign_title_badge(
            session.phase,
            seat.is_betrayer,
            seat.alive,
            session.betrayer_killer == Some(player_id),
        )
        .to_owned();

        distributed_gold_u64 = distributed_gold_u64.saturating_add(u64::from(final_gold));
        distributed_shards_u64 = distributed_shards_u64.saturating_add(u64::from(shards));

        payouts.push(PlayerPayout {
            player_id,
            is_betrayer: seat.is_betrayer,
            final_gold,
            vault_share_gold,
            bounty_payout_gold,
            shards,
            title_badge,
        });
    }

    let expected_gold = u64::from(total_gold_pool);
    let actual_gold = distributed_gold_u64.saturating_add(u64::from(unallocated_gold));
    if actual_gold != expected_gold {
        return Err(RaidError::EconomyConservationViolation {
            resource: "gold",
            expected: expected_gold,
            actual: actual_gold,
        });
    }

    let expected_shards = u64::from(total_shards_pool);
    let actual_shards = distributed_shards_u64.saturating_add(u64::from(unallocated_shards));
    if actual_shards != expected_shards {
        return Err(RaidError::EconomyConservationViolation {
            resource: "shards",
            expected: expected_shards,
            actual: actual_shards,
        });
    }

    Ok(RaidPayoutReport {
        session_id: session.session_id.clone(),
        final_phase: session.phase,
        payouts,
        total_gold_pool,
        total_gold_distributed: u32::try_from(distributed_gold_u64).unwrap_or(u32::MAX),
        unallocated_gold,
        total_shards_pool,
        total_shards_distributed: u32::try_from(distributed_shards_u64).unwrap_or(u32::MAX),
        unallocated_shards,
        economy_conserved: true,
    })
}

fn select_survivor_recipients(session: &PvPvERaidSession) -> Vec<PlayerId> {
    let alive_loyalists: Vec<PlayerId> = session
        .seats
        .iter()
        .filter_map(|(&id, seat)| (!seat.is_betrayer && seat.alive).then_some(id))
        .collect();
    if !alive_loyalists.is_empty() {
        return alive_loyalists;
    }
    session
        .seats
        .iter()
        .filter_map(|(&id, seat)| (!seat.is_betrayer).then_some(id))
        .collect()
}

fn distribute_evenly(recipients: &[PlayerId], amount: u32, ledger: &mut BTreeMap<PlayerId, u32>) {
    if recipients.is_empty() || amount == 0 {
        return;
    }
    let count = u32::try_from(recipients.len()).unwrap_or(1);
    let base = amount / count;
    let remainder = amount % count;
    for (idx, &player_id) in recipients.iter().enumerate() {
        let extra = u32::from(u32::try_from(idx).unwrap_or(u32::MAX) < remainder);
        let share = base.saturating_add(extra);
        let entry = ledger.entry(player_id).or_insert(0);
        *entry = entry.saturating_add(share);
    }
}

const fn assign_title_badge(
    phase: RaidPhase,
    is_betrayer: bool,
    alive: bool,
    killed_betrayer: bool,
) -> &'static str {
    if is_betrayer {
        if matches!(phase, RaidPhase::ArchRaccoonWins) || !alive {
            BADGE_ARCH_RACCOON
        } else {
            BADGE_TRASH_CAN_SURVIVOR
        }
    } else if killed_betrayer {
        BADGE_BOUNTY_HUNTER
    } else if matches!(phase, RaidPhase::SurvivorsWin) {
        BADGE_LOYAL_TRAILBLAZER
    } else {
        BADGE_TRASH_CAN_SURVIVOR
    }
}
