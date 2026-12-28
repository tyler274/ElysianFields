//! Secret Trashy Raccoon betrayal gambit: atomic vault heist, 1vN flip, cue, and bounty pool.

use ef_mtg_rules::PlayerId;
use ef_roguelike_pvpve::{BETRAYAL_STINGER_CUE, BetrayalLobbyRule};
use serde::{Deserialize, Serialize};

use crate::raid::{PvPvERaidSession, RaidError, RaidPhase, SecretPlanEntry};

/// Minimum allowed percentage of the team vault stolen during a betrayal heist.
pub const MIN_LOOT_HEIST_PCT: u8 = 35;

/// Maximum allowed percentage of the team vault stolen during a betrayal heist.
pub const MAX_LOOT_HEIST_PCT: u8 = 60;

/// Default percentage of the team vault stolen during a betrayal heist.
pub const DEFAULT_LOOT_HEIST_PCT: u8 = 50;

/// Default Aha announcement cue emitted when the Trashy Raccoon reveals betrayal.
pub const DEFAULT_AHA_ANNOUNCEMENT_CUE: &str = BETRAYAL_STINGER_CUE;

/// Pre-armed secret betrayal gambit belonging to a single seated player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BetrayalPlan {
    /// Player designated to execute the heist.
    pub betrayer: PlayerId,
    /// Percentage of the shared team vault seized atomically (`35..=60`).
    pub loot_heist_pct: u8,
    /// Stage/audio announcement cue emitted upon reveal.
    pub aha_announcement_cue: String,
}

impl BetrayalPlan {
    /// Constructs a validated betrayal plan enforcing `35..=60` heist percentage.
    pub fn new(
        betrayer: PlayerId,
        loot_heist_pct: u8,
        aha_announcement_cue: impl Into<String>,
    ) -> Result<Self, RaidError> {
        if !(MIN_LOOT_HEIST_PCT..=MAX_LOOT_HEIST_PCT).contains(&loot_heist_pct) {
            return Err(RaidError::InvalidLootHeistPct {
                pct: loot_heist_pct,
            });
        }
        Ok(Self {
            betrayer,
            loot_heist_pct,
            aha_announcement_cue: aha_announcement_cue.into(),
        })
    }
}

/// Authoritative event emitted when [`trigger_raccoon_betrayal`] succeeds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BetrayalEvent {
    /// Seat revealed as the Arch-Raccoon.
    pub betrayer: PlayerId,
    /// Heist percentage applied against the pre-betrayal team vault.
    pub loot_heist_pct: u8,
    /// Gold moved atomically from the team vault into the betrayer's personal stash.
    pub gold_stolen: u32,
    /// Gold moved atomically from the remaining team vault into the betrayer's bounty escrow.
    pub bounty_pool_assigned: u32,
    /// Remaining gold inside the shared team vault after heist and bounty escrow.
    pub remaining_team_vault: u32,
    /// Emitted Aha announcement cue string.
    pub aha_announcement_cue: String,
    /// Resulting raid phase (`RaidPhase::BetrayalRevealed1v3`).
    pub new_phase: RaidPhase,
    /// Number of living loyal survivors now opposing the Arch-Raccoon.
    pub survivor_count: usize,
}

/// Deterministically derives a hex secret betrayal token for a session seat and seed.
#[must_use]
pub fn derive_secret_token(session_id: &str, player: PlayerId, seed: u64) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in session_id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash ^= u64::from(player.0);
    hash = hash.wrapping_mul(0x0100_0000_01b3);
    hash ^= seed;
    hash = hash.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    hash ^= hash >> 30;
    hash = hash.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    hash ^= hash >> 27;
    hash = hash.wrapping_mul(0x94d0_49bb_1331_11eb);
    hash ^= hash >> 31;
    format!("raccoon-{hash:016x}")
}

fn has_control_or_invisible(text: &str) -> bool {
    text.chars().any(|ch| {
        ch.is_control()
            || matches!(
                ch,
                '\u{00AD}'
                    | '\u{061C}'
                    | '\u{180E}'
                    | '\u{200B}'..='\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2060}'..='\u{2069}'
                    | '\u{FEFF}'
            )
    })
}

/// Arms a secret Trashy Raccoon betrayal plan for `plan.betrayer`.
///
/// Fails closed if the lobby is `PureCoOpOnly`, the session is terminal, the seat is missing
/// or eliminated, the heist percentage is out of range, the secret token is empty, or the seat
/// has already armed/executed a betrayal.
pub fn arm_betrayal_plan(
    session: &mut PvPvERaidSession,
    plan: BetrayalPlan,
    secret_token: impl Into<String>,
) -> Result<(), RaidError> {
    if matches!(session.lobby_rule, BetrayalLobbyRule::PureCoOpOnly) {
        return Err(RaidError::BetrayalDisabled);
    }
    if session.phase.is_terminal() {
        return Err(RaidError::RaidAlreadyTerminated {
            phase: session.phase,
        });
    }
    if !(MIN_LOOT_HEIST_PCT..=MAX_LOOT_HEIST_PCT).contains(&plan.loot_heist_pct) {
        return Err(RaidError::InvalidLootHeistPct {
            pct: plan.loot_heist_pct,
        });
    }

    let player_id = plan.betrayer;
    let seat = session
        .seats
        .get(&player_id)
        .ok_or(RaidError::UnknownSeat { player_id })?;
    if !seat.alive {
        return Err(RaidError::PlayerEliminated { player_id });
    }
    if seat.is_betrayer || session.secret_plans.contains_key(&player_id) {
        return Err(RaidError::DoubleBetrayal { player_id });
    }

    let token = secret_token.into();
    if token.trim().is_empty() || has_control_or_invisible(&token) {
        return Err(RaidError::InvalidSecretToken { player_id });
    }

    session.secret_plans.insert(
        player_id,
        SecretPlanEntry {
            plan,
            secret_token: token,
            consumed: false,
        },
    );
    Ok(())
}

/// Triggers the Trashy Raccoon betrayal gambit atomically for `player`.
///
/// 1. Validates lobby opt-in, active co-op phase, seat liveness, no double betrayal, and token match.
/// 2. Atomically transfers `loot_heist_pct`% (35-60%) of `team_vault_gold` to the betrayer's stash.
/// 3. Escrows half of the remaining team vault (rounded up) as the Survivor bounty pool on the
///    betrayer's head, strictly conserving total gold circulation.
/// 4. Flips the raid phase to [`RaidPhase::BetrayalRevealed1v3`] and emits `aha_announcement_cue`.
pub fn trigger_raccoon_betrayal(
    session: &mut PvPvERaidSession,
    player: PlayerId,
    secret_token: &str,
) -> Result<BetrayalEvent, RaidError> {
    if matches!(session.lobby_rule, BetrayalLobbyRule::PureCoOpOnly) {
        return Err(RaidError::BetrayalDisabled);
    }
    if session.phase.is_terminal() {
        return Err(RaidError::RaidAlreadyTerminated {
            phase: session.phase,
        });
    }

    let seat = session
        .seats
        .get(&player)
        .ok_or(RaidError::UnknownSeat { player_id: player })?;
    if !seat.alive {
        return Err(RaidError::PlayerEliminated { player_id: player });
    }
    if seat.is_betrayer {
        return Err(RaidError::DoubleBetrayal { player_id: player });
    }

    if let Some(active_betrayer) = session.active_betrayer {
        return Err(RaidError::BetrayalAlreadyActive { active_betrayer });
    }
    if session.phase != RaidPhase::CoOpBossFight {
        return Err(RaidError::InvalidPhase {
            expected: "co_op_boss_fight",
            actual: session.phase,
        });
    }

    let entry = session
        .secret_plans
        .get(&player)
        .ok_or(RaidError::NoBetrayalPlan { player_id: player })?;
    if entry.consumed {
        return Err(RaidError::DoubleBetrayal { player_id: player });
    }
    if !constant_time_eq(entry.secret_token.as_bytes(), secret_token.as_bytes()) {
        return Err(RaidError::InvalidSecretToken { player_id: player });
    }

    let plan = entry.plan.clone();
    if !(MIN_LOOT_HEIST_PCT..=MAX_LOOT_HEIST_PCT).contains(&plan.loot_heist_pct) {
        return Err(RaidError::InvalidLootHeistPct {
            pct: plan.loot_heist_pct,
        });
    }

    // All validation passed; mutate state atomically.
    let pre_vault = session.team_vault_gold;
    let stolen_u64 = (u64::from(pre_vault) * u64::from(plan.loot_heist_pct)) / 100;
    let gold_stolen = u32::try_from(stolen_u64).unwrap_or(pre_vault);
    let vault_after_heist = pre_vault.saturating_sub(gold_stolen);
    let bounty_pool_assigned = vault_after_heist.div_ceil(2);
    let remaining_team_vault = vault_after_heist.saturating_sub(bounty_pool_assigned);

    session.team_vault_gold = remaining_team_vault;
    session.bounty_escrow_gold = session
        .bounty_escrow_gold
        .saturating_add(bounty_pool_assigned);
    session.active_betrayer = Some(player);
    session.phase = RaidPhase::BetrayalRevealed1v3;
    session.emitted_cues.push(plan.aha_announcement_cue.clone());

    if let Some(betrayer_seat) = session.seats.get_mut(&player) {
        betrayer_seat.is_betrayer = true;
        betrayer_seat.personal_gold = betrayer_seat.personal_gold.saturating_add(gold_stolen);
        betrayer_seat.bounty_value = bounty_pool_assigned;
    }
    if let Some(stored) = session.secret_plans.get_mut(&player) {
        stored.consumed = true;
    }

    let survivor_count = session
        .seats
        .values()
        .filter(|s| s.alive && !s.is_betrayer)
        .count();

    Ok(BetrayalEvent {
        betrayer: player,
        loot_heist_pct: plan.loot_heist_pct,
        gold_stolen,
        bounty_pool_assigned,
        remaining_team_vault,
        aha_announcement_cue: plan.aha_announcement_cue,
        new_phase: session.phase,
        survivor_count,
    })
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let mut diff = a.len() ^ b.len();
    let max_len = a.len().max(b.len());
    for i in 0..max_len {
        let ab = a.get(i).copied().unwrap_or(0);
        let bb = b.get(i).copied().unwrap_or(0);
        diff |= usize::from(ab ^ bb);
    }
    diff == 0
}
