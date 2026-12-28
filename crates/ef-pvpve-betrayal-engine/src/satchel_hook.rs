//! Additive extraction-satchel loot transfer hook for Trashy Raccoon
//! betrayals and terminal raid settlements.
//!
//! Guarantees:
//! - Only **unsecured** `raid_satchel` rough minerals drop on betrayal or wipe.
//! - Safe-pocket items, permanently learned designs, Master Intaglio
//!   Schematics, secured stash minerals, and soulbound starter decks NEVER drop.

use ef_lapidary_extraction::RaidLossReason;
use ef_mtg_rules::PlayerId;
use ef_roguelike_pvpve::{BetrayalDropReport, PvPvEExtractionBag, SafeExtractionReport};
use serde::{Deserialize, Serialize};

use crate::betrayal::{BetrayalEvent, trigger_raccoon_betrayal};
use crate::raid::{PvPvERaidSession, RaidError, RaidPhase};

/// Aggregate report of unsecured-satchel mineral transfers triggered by a
/// Trashy Raccoon betrayal event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BetrayalSatchelTransfer {
    /// Seat that executed the betrayal gambit.
    pub betrayer: PlayerId,
    /// Per-victim drop outcomes for every non-betraying seat registered in the bag.
    pub victim_reports: Vec<BetrayalDropReport>,
    /// Total count of unsecured mineral lots dropped across victims.
    pub total_unsecured_dropped: usize,
    /// Total count of safe-pocket mineral lots preserved across victims.
    pub total_safe_pocket_preserved: usize,
    /// Total count of permanently learned designs preserved across victims.
    pub total_designs_preserved: usize,
    /// Total count of Master Intaglio Schematics preserved across victims.
    pub total_schematics_preserved: usize,
    /// Total count of soulbound starter cards preserved across victims.
    pub total_soulbound_preserved: usize,
}

/// Triggers a Trashy Raccoon betrayal atomically on `session` AND transfers
/// ONLY unsecured `raid_satchel` rough minerals from every non-betraying seat
/// registered in `extraction_bag` into the betrayer's raid satchel (or open
/// loot pool if the betrayer has no registered vault).
///
/// Safe-pocket minerals, secured stash, learned designs, Master Intaglio
/// Schematics, and soulbound starter decks remain strictly untouched.
pub fn trigger_raccoon_betrayal_with_satchels(
    session: &mut PvPvERaidSession,
    extraction_bag: &mut PvPvEExtractionBag,
    player: PlayerId,
    secret_token: &str,
) -> Result<(BetrayalEvent, BetrayalSatchelTransfer), RaidError> {
    let event = trigger_raccoon_betrayal(session, player, secret_token)?;

    let victim_seats: Vec<PlayerId> = extraction_bag
        .seat_ids()
        .into_iter()
        .filter(|&seat| seat != player)
        .collect();

    let mut victim_reports = Vec::with_capacity(victim_seats.len());
    let mut total_unsecured_dropped = 0usize;
    let mut total_safe_pocket_preserved = 0usize;
    let mut total_designs_preserved = 0usize;
    let mut total_schematics_preserved = 0usize;
    let mut total_soulbound_preserved = 0usize;

    for victim in victim_seats {
        let schematics_before = extraction_bag
            .vault(victim)
            .map_or(0, |v| v.grimoire().intaglio_schematic_len());
        let Ok(report) =
            extraction_bag.resolve_raid_wipe(victim, RaidLossReason::RaccoonBetrayal, Some(player))
        else {
            continue;
        };
        total_unsecured_dropped =
            total_unsecured_dropped.saturating_add(report.outcome.dropped_minerals.len());
        total_safe_pocket_preserved =
            total_safe_pocket_preserved.saturating_add(report.outcome.preserved_safe_pocket_count);
        total_designs_preserved =
            total_designs_preserved.saturating_add(report.outcome.preserved_design_count);
        total_schematics_preserved = total_schematics_preserved.saturating_add(schematics_before);
        total_soulbound_preserved =
            total_soulbound_preserved.saturating_add(report.outcome.preserved_soulbound_card_count);
        victim_reports.push(report);
    }

    let transfer = BetrayalSatchelTransfer {
        betrayer: player,
        victim_reports,
        total_unsecured_dropped,
        total_safe_pocket_preserved,
        total_designs_preserved,
        total_schematics_preserved,
        total_soulbound_preserved,
    };
    Ok((event, transfer))
}

/// Settles extraction satchels once `session` reaches a terminal phase:
/// - `SurvivorsWin`: safely extracts every non-betraying seat's satchel.
/// - `ArchRaccoonWins`: safely extracts every betrayer seat's satchel.
/// - `BossWins`: wipes every registered seat's unsecured satchel only
///   (safe-pocket, secured stash, designs, schematics, and soulbound cards
///   survive).
pub fn settle_raid_extractions(
    session: &PvPvERaidSession,
    extraction_bag: &mut PvPvEExtractionBag,
) -> Result<Vec<SafeExtractionReport>, RaidError> {
    if !session.phase.is_terminal() {
        return Err(RaidError::RaidNotTerminal {
            phase: session.phase,
        });
    }

    let mut extracted = Vec::new();
    let seats = extraction_bag.seat_ids();
    match session.phase {
        RaidPhase::SurvivorsWin => {
            for seat in seats {
                let is_betrayer = session.seats.get(&seat).is_some_and(|s| s.is_betrayer);
                if !is_betrayer && let Ok(report) = extraction_bag.extract_safely(seat) {
                    extracted.push(report);
                }
            }
        }
        RaidPhase::ArchRaccoonWins => {
            for seat in seats {
                let is_betrayer = session.seats.get(&seat).is_some_and(|s| s.is_betrayer);
                if is_betrayer && let Ok(report) = extraction_bag.extract_safely(seat) {
                    extracted.push(report);
                }
            }
        }
        RaidPhase::BossWins => {
            for seat in seats {
                let _ = extraction_bag.resolve_raid_wipe(seat, RaidLossReason::Defeat, None);
            }
        }
        RaidPhase::Lobby | RaidPhase::CoOpBossFight | RaidPhase::BetrayalRevealed1v3 => {
            return Err(RaidError::RaidNotTerminal {
                phase: session.phase,
            });
        }
    }
    Ok(extracted)
}
