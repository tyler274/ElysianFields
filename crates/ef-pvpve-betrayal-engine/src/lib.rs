//! Live 2-4p Co-Op and Trashy Raccoon 1v3 betrayal PvPvE raid coordinator.
#![forbid(unsafe_code)]

pub mod betrayal;
pub mod betrayal_escrow_safety;
pub mod raid;
pub mod resolution;
pub mod satchel_hook;

use ef_mtg_rules::PlayerId;
use ef_roguelike_pvpve::{BetrayalLobbyRule, DEFAULT_EXTRACTION_STASH_TARGET};
use serde::{Deserialize, Serialize};

pub use betrayal::{
    BetrayalEvent, BetrayalPlan, DEFAULT_AHA_ANNOUNCEMENT_CUE, DEFAULT_LOOT_HEIST_PCT,
    MAX_LOOT_HEIST_PCT, MIN_LOOT_HEIST_PCT, arm_betrayal_plan, derive_secret_token,
    trigger_raccoon_betrayal,
};
pub use betrayal_escrow_safety::{
    BETRAYAL_ESCROW_KANI_HARNESS_COUNT, BETRAYAL_REPUTATION_PENALTY, DEFAULT_STARTING_REPUTATION,
    ESCROW_SEAT_COUNT, EscrowLootResult, EscrowSettlementError, EscrowSlotClass,
    PodEscrowSettlementReceipt, SeatEscrowLedger, SeatExtractionOutcome, check_unanimous_ante_gate,
    compute_escrow_settlement_digest, count_ante_opt_ins, resolve_loot_attempt_pure,
    settle_pod_betrayal_escrow, settle_seat_escrow_pure,
};
pub use raid::{
    DEFAULT_BASE_BOSS_HP, DEFAULT_BASE_BOSS_TOUGHNESS, DEFAULT_INITIAL_TEAM_VAULT, DEFAULT_SEAT_HP,
    DEFAULT_SEAT_STARTING_GOLD, DEFAULT_SHARD_POOL_PER_SEAT, DamageOutcome, DamageTarget,
    MAX_RAID_SEATS, MIN_RAID_SEATS, PvPvERaidSession, RaidError, RaidPhase, RaidSeatState,
    SecretPlanEntry,
};
pub use resolution::{
    BADGE_ARCH_RACCOON, BADGE_BOUNTY_HUNTER, BADGE_LOYAL_TRAILBLAZER, BADGE_TRASH_CAN_SURVIVOR,
    PlayerPayout, RaidPayoutReport, settle_raid,
};
pub use satchel_hook::{
    BetrayalSatchelTransfer, settle_raid_extractions, trigger_raccoon_betrayal_with_satchels,
};

/// Deterministic end-to-end report produced by [`simulate_pvpve_raccoon_betrayal`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PvPvEBatrayalReport {
    /// Input seed controlling betrayer seat, heist percentage, and outcome branch.
    pub seed: u64,
    /// Identifier of the simulated raid session.
    pub session_id: String,
    /// Number of players seated in the raid (`4`).
    pub player_count: usize,
    /// Authoritative betrayal event emitted mid-raid.
    pub betrayal_event: BetrayalEvent,
    /// Final terminal phase reached.
    pub final_phase: RaidPhase,
    /// Fully settled economy-conserving payout report.
    pub payout_report: RaidPayoutReport,
    /// Ordered history of emitted stage/audio cues.
    pub emitted_cues: Vec<String>,
    /// Verified economy conservation flag across gold and shards.
    pub economy_conserved: bool,
}

/// Runs a deterministic 4-player Co-Op raid culminating in a Trashy Raccoon betrayal and settlement.
///
/// The `seed` deterministically selects:
/// - Which seat (`1..=4`) executes the betrayal gambit.
/// - The heist percentage within `35..=60`.
/// - The terminal branch (`0` = `SurvivorsWin`, `1` = `ArchRaccoonWins`, `2` = `BossWins`).
pub fn simulate_pvpve_raccoon_betrayal(seed: u64) -> PvPvEBatrayalReport {
    let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let session_id = format!("pvpve-sim-{seed:016x}");
    let rule = BetrayalLobbyRule::PvPvEBetrayalEnabled {
        extraction_stash_target: DEFAULT_EXTRACTION_STASH_TARGET,
        max_syndicate_size: 2,
    };

    let mut session = PvPvERaidSession::new(
        session_id.clone(),
        seats.clone(),
        rule,
        "Stellaron Trash-Lord",
        DEFAULT_BASE_BOSS_HP,
        DEFAULT_SEAT_STARTING_GOLD,
        DEFAULT_INITIAL_TEAM_VAULT,
    )
    .expect("valid 4-seat raid session");

    let _ = session
        .start_boss_fight()
        .expect("lobby transitions to co-op boss fight");

    for &seat in &seats {
        let _ = session
            .contribute_to_vault(seat, 20)
            .expect("each seat contributes 20 gold");
    }

    let betrayer_idx = usize::try_from(seed % 4).unwrap_or(0);
    let betrayer = seats[betrayer_idx];
    let heist_span = u64::from(MAX_LOOT_HEIST_PCT - MIN_LOOT_HEIST_PCT + 1);
    let heist_pct =
        MIN_LOOT_HEIST_PCT + u8::try_from((seed.rotate_right(4)) % heist_span).unwrap_or(0);
    let token = derive_secret_token(&session_id, betrayer, seed);
    let plan = BetrayalPlan::new(betrayer, heist_pct, DEFAULT_AHA_ANNOUNCEMENT_CUE)
        .expect("valid heist pct in 35..=60");
    arm_betrayal_plan(&mut session, plan, token.clone()).expect("arm secret betrayal plan");

    for &seat in &seats {
        let _ = session
            .attack_boss(seat, 25)
            .expect("opening co-op round boss damage");
    }

    let betrayal_event =
        trigger_raccoon_betrayal(&mut session, betrayer, &token).expect("trigger betrayal gambit");

    let loyalists: Vec<PlayerId> = seats.into_iter().filter(|&id| id != betrayer).collect();
    match (seed >> 8) % 3 {
        0 => {
            // Survivors band together, claim the bounty on the Arch-Raccoon, and finish the boss.
            let _ = session
                .attack_seat(loyalists[0], betrayer, 20)
                .expect("first strike on betrayer");
            let _ = session
                .attack_seat(loyalists[1], betrayer, 25)
                .expect("killing blow on betrayer");
            let remaining = u32::try_from(session.boss_hp.max(1)).unwrap_or(1);
            let _ = session
                .attack_boss(loyalists[2], remaining)
                .expect("loyalists slay raid boss");
        }
        1 => {
            // Arch-Raccoon eliminates all loyal survivors to steal the entire vault.
            for &loyalist in &loyalists {
                let _ = session
                    .attack_seat(betrayer, loyalist, 50)
                    .expect("betrayer knocks out loyalist");
            }
        }
        _ => {
            // Boss unleashes an overwhelming AoE wipe against all seats.
            let _ = session.apply_boss_aoe(50).expect("boss AoE wipes raid");
        }
    }

    let payout_report = settle_raid(&session).expect("terminal raid settles cleanly");
    PvPvEBatrayalReport {
        seed,
        session_id,
        player_count: session.seats.len(),
        betrayal_event,
        final_phase: session.phase,
        economy_conserved: payout_report.economy_conserved,
        emitted_cues: session.emitted_cues,
        payout_report,
    }
}
