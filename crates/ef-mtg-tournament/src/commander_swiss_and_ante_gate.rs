//! 4-player Commander Swiss pod pairing, Rule-0 custom banlist compatibility
//! gate, Ante opt-in pod isolation, and starter-deck protection invariants.
//!
//! Pure-Rust, zero `unsafe`, `wasm32-unknown-unknown`-clean, pure-integer
//! (zero floating-point math), and strictly ASCII.

use std::collections::BTreeSet;

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Exact seat count for a standard Commander tournament pod.
pub const COMMANDER_SWISS_POD_SIZE: usize = 4;

/// Maximum valid basis-point tiebreaker score (`10_000` = `100.00%`).
pub const SWISS_BPS_SCALE: u16 = 10_000;

/// Minimum Opponent Match Win percentage floor (`3_300` bps = `33.00%`).
pub const SWISS_OMW_FLOOR_BPS: u16 = 3_300;

/// Authoritative pod-admission gate enforcing BOTH exact banlist hash parity
/// AND strict Ante opt-in isolation.
///
/// Invariants:
/// - A mismatched banlist hash ALWAYS returns `false`.
/// - A non-Ante player (`player_ante_opt_in == false`) NEVER joins an Ante pod
///   (`pod_ante_enabled == true`), and vice versa (`player_ante_opt_in != pod_ante_enabled`).
#[must_use]
pub const fn can_join_tournament_pod(
    pod_ante_enabled: bool,
    pod_banlist_hash: u64,
    player_ante_opt_in: bool,
    player_banlist_hash: u64,
) -> bool {
    pod_banlist_hash == player_banlist_hash && pod_ante_enabled == player_ante_opt_in
}

/// Computes a deterministic, order-independent, case-insensitive FNV-1a 64-bit
/// hash for a Rule-0 custom banlist / unbanlist pair.
#[must_use]
pub fn compute_tournament_banlist_hash(bans: &[&str], unbans: &[&str]) -> u64 {
    let mut clean_bans: Vec<String> = bans
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    clean_bans.sort();
    clean_bans.dedup();

    let mut clean_unbans: Vec<String> = unbans
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    clean_unbans.sort();
    clean_unbans.dedup();

    let mut buf = Vec::with_capacity(64);
    buf.extend_from_slice(b"EF-SWISS-BANLIST-V1\0B:");
    for b in clean_bans {
        buf.extend_from_slice(b.as_bytes());
        buf.push(b'\n');
    }
    buf.extend_from_slice(b"U:");
    for u in clean_unbans {
        buf.extend_from_slice(u.as_bytes());
        buf.push(b'\n');
    }
    fnv1a_64(&buf)
}

/// Errors emitted when validating players into a Commander Swiss round.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SwissGateError {
    /// Player opted out of Ante (or mismatched queue mode) for this pod.
    #[error(
        "player '{player_id}' rejected: Ante opt-in mismatch (pod={pod_ante}, player={player_ante})"
    )]
    AnteOptInMismatch {
        player_id: String,
        pod_ante: bool,
        player_ante: bool,
    },

    /// Player's Rule-0 banlist hash did not match the tournament pod hash.
    #[error("player '{player_id}' rejected: banlist hash mismatch")]
    BanlistHashMismatch { player_id: String },
}

/// Tournament entrant eligible for 4-player Commander Swiss pod seating.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwissPodEntrant {
    pub player_id: String,
    pub match_points: u32,
    pub omw_bps: u16,
    pub game_win_bps: u16,
    pub ante_opt_in: bool,
    pub banlist_hash: u64,
    pub starter_deck_protected: bool,
}

impl SwissPodEntrant {
    /// Clamps tiebreakers to legal integer bounds (`omw_bps` honors floor `3_300`).
    #[must_use]
    pub const fn clamped_omw_bps(&self) -> u16 {
        if self.omw_bps < SWISS_OMW_FLOOR_BPS {
            SWISS_OMW_FLOOR_BPS
        } else if self.omw_bps > SWISS_BPS_SCALE {
            SWISS_BPS_SCALE
        } else {
            self.omw_bps
        }
    }

    /// Clamps game win percentage to `0..=10_000` bps.
    #[must_use]
    pub const fn clamped_game_win_bps(&self) -> u16 {
        if self.game_win_bps > SWISS_BPS_SCALE {
            SWISS_BPS_SCALE
        } else {
            self.game_win_bps
        }
    }
}

/// Single seated 4-player Commander Swiss pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderSwissPod {
    pub pod_index: usize,
    pub round_number: u32,
    pub ante_enabled: bool,
    pub banlist_hash: u64,
    /// Player IDs in rotated turn seating order (`0..4`).
    pub seated_player_ids: [String; COMMANDER_SWISS_POD_SIZE],
    /// Always `0`: starter decks are never at risk in tournament pods.
    pub starter_decks_at_risk: u32,
    /// Number of seated players protected by Starter Vault exemption.
    pub starter_protected_count: u32,
}

/// Complete deterministic pairing output for a single Commander Swiss round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderSwissRoundPairing {
    pub round_number: u32,
    pub ante_enabled: bool,
    pub banlist_hash: u64,
    pub pods: Vec<CommanderSwissPod>,
    pub bye_player_ids: Vec<String>,
    pub rejected_players: Vec<(String, String)>,
    pub digest_fnv1a64: u64,
}

/// Pairs eligible entrants into balanced 4-player Commander Swiss pods,
/// strictly isolating Ante queues and rejecting mismatched banlist hashes.
///
/// Rejected players are recorded in `rejected_players` with an ASCII reason and
/// NEVER seated into any pod.
#[must_use]
pub fn pair_commander_swiss_round(
    round_number: u32,
    pod_ante_enabled: bool,
    pod_banlist_hash: u64,
    entrants: &[SwissPodEntrant],
) -> CommanderSwissRoundPairing {
    let mut admitted: Vec<&SwissPodEntrant> = Vec::with_capacity(entrants.len());
    let mut rejected_players: Vec<(String, String)> = Vec::new();
    let mut seen_player_ids: BTreeSet<&str> = BTreeSet::new();

    for entrant in entrants {
        if !seen_player_ids.insert(entrant.player_id.as_str()) {
            rejected_players.push((entrant.player_id.clone(), "duplicate_player_id".to_string()));
            continue;
        }
        if entrant.banlist_hash != pod_banlist_hash {
            rejected_players.push((
                entrant.player_id.clone(),
                "banlist_hash_mismatch".to_string(),
            ));
            continue;
        }
        if entrant.ante_opt_in != pod_ante_enabled {
            rejected_players.push((
                entrant.player_id.clone(),
                "ante_opt_in_mismatch".to_string(),
            ));
            continue;
        }
        admitted.push(entrant);
    }

    // Deterministic Swiss standings order: match_points DESC, OMW% DESC, GW% DESC, player_id ASC.
    admitted.sort_by(|a, b| {
        b.match_points
            .cmp(&a.match_points)
            .then_with(|| b.clamped_omw_bps().cmp(&a.clamped_omw_bps()))
            .then_with(|| b.clamped_game_win_bps().cmp(&a.clamped_game_win_bps()))
            .then_with(|| a.player_id.cmp(&b.player_id))
    });

    let full_pods = admitted.len() / COMMANDER_SWISS_POD_SIZE;
    let mut pods = Vec::with_capacity(full_pods);

    for pod_index in 0..full_pods {
        let base = pod_index * COMMANDER_SWISS_POD_SIZE;
        let group = &admitted[base..base + COMMANDER_SWISS_POD_SIZE];
        let rot = (round_number as usize).wrapping_add(pod_index) % COMMANDER_SWISS_POD_SIZE;
        let seated_player_ids = [
            group[rot].player_id.clone(),
            group[(rot + 1) % COMMANDER_SWISS_POD_SIZE]
                .player_id
                .clone(),
            group[(rot + 2) % COMMANDER_SWISS_POD_SIZE]
                .player_id
                .clone(),
            group[(rot + 3) % COMMANDER_SWISS_POD_SIZE]
                .player_id
                .clone(),
        ];
        let starter_protected_count =
            u32::try_from(group.iter().filter(|e| e.starter_deck_protected).count())
                .unwrap_or(u32::MAX);

        pods.push(CommanderSwissPod {
            pod_index,
            round_number,
            ante_enabled: pod_ante_enabled,
            banlist_hash: pod_banlist_hash,
            seated_player_ids,
            starter_decks_at_risk: 0,
            starter_protected_count,
        });
    }

    let bye_player_ids: Vec<String> = admitted[full_pods * COMMANDER_SWISS_POD_SIZE..]
        .iter()
        .map(|e| e.player_id.clone())
        .collect();

    rejected_players.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    let mut pairing = CommanderSwissRoundPairing {
        round_number,
        ante_enabled: pod_ante_enabled,
        banlist_hash: pod_banlist_hash,
        pods,
        bye_player_ids,
        rejected_players,
        digest_fnv1a64: 0,
    };
    pairing.digest_fnv1a64 = serde_json::to_vec(&pairing)
        .map(|bytes| fnv1a_64(&bytes))
        .unwrap_or(0);
    pairing
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): non-Ante players are NEVER seated in Ante pods
    /// (and Ante/non-Ante queues never mix).
    #[kani::proof]
    fn kani_non_ante_player_never_seated_in_ante_pod() {
        let pod_ante: bool = kani::any();
        let pod_hash: u64 = kani::any();
        let player_ante: bool = kani::any();
        let player_hash: u64 = kani::any();

        let allowed = can_join_tournament_pod(pod_ante, pod_hash, player_ante, player_hash);
        if pod_ante && !player_ante {
            assert!(!allowed);
        }
        if pod_ante != player_ante {
            assert!(!allowed);
        }
    }

    /// Harness 2 (zero-escape): a mismatched Rule-0 custom banlist hash NEVER
    /// allows joining a tournament pod.
    #[kani::proof]
    fn kani_mismatched_banlist_hash_never_joins_pod() {
        let pod_ante: bool = kani::any();
        let pod_hash: u64 = kani::any();
        let player_ante: bool = kani::any();
        let player_hash: u64 = kani::any();

        let allowed = can_join_tournament_pod(pod_ante, pod_hash, player_ante, player_hash);
        if pod_hash != player_hash {
            assert!(!allowed);
        }
    }
}
