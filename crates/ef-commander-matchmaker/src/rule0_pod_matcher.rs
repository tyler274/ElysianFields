//! Rule-0 4-player Commander pod matchmaker with exact custom banlist hash
//! verification, decklist-visibility policy matching, power-bracket (`1..=4`)
//! spread capping, strict Ante opt-in isolation, and deterministic Swiss 4-pod
//! seating and tiebreaker sorting.
//!
//! Pure-integer, zero-Bevy, offline-only, `wasm32`-clean, and deterministic.

use serde::{Deserialize, Serialize};

use crate::types::{fnv1a_64, strip_control_and_invisible};

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const RULE0_MATCHER_KANI_HARNESS_COUNT: usize = 2;

/// Minimum Rule-0 queue power bracket (`1`).
pub const RULE0_MIN_BRACKET: u8 = 1;

/// Maximum Rule-0 queue power bracket (`4`).
pub const RULE0_MAX_BRACKET: u8 = 4;

/// Number of seats in a standard Commander pod.
pub const COMMANDER_POD_SEATS: usize = 4;

/// Local Rule-0 decklist visibility policy matched strictly per pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PodDecklistPolicy {
    /// Decklists stay hidden from opponents throughout the match.
    Hidden,
    /// Full 99-card decklists are openly revealed before seating.
    Open,
    /// Decklists are submitted only to the host validator (never opponents).
    HostOnly,
}

impl PodDecklistPolicy {
    /// Stable integer discriminant for canonical hashing.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Hidden => 0,
            Self::Open => 1,
            Self::HostOnly => 2,
        }
    }
}

/// Configuration constraints for Rule-0 4-player pod matching.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule0MatchConfig {
    /// Maximum allowed difference `max(bracket) - min(bracket)` inside a pod (`0..=3`).
    pub max_bracket_spread: u8,
    /// Require identical custom banlist hashes (always enforced as `true` by invariant).
    pub require_exact_banlist_hash: bool,
    /// Require identical decklist visibility policies (always enforced as `true` by invariant).
    pub require_matching_visibility: bool,
}

impl Default for Rule0MatchConfig {
    fn default() -> Self {
        Self {
            max_bracket_spread: 1,
            require_exact_banlist_hash: true,
            require_matching_visibility: true,
        }
    }
}

impl Rule0MatchConfig {
    /// Returns a sanitized configuration clamping bracket spread to `0..=3`.
    #[must_use]
    pub const fn sanitized(self) -> Self {
        let max_spread = if self.max_bracket_spread > 3 {
            3
        } else {
            self.max_bracket_spread
        };
        Self {
            max_bracket_spread: max_spread,
            require_exact_banlist_hash: true,
            require_matching_visibility: true,
        }
    }
}

/// Canonicalizes and hashes a custom Rule-0 banlist (house bans + house unbans).
///
/// Order-independent and case-insensitive after trimming whitespace so any two
/// players with the same effective banlist produce the identical 64-bit hash.
#[must_use]
pub fn compute_banlist_hash(banned_cards: &[&str], unbanned_cards: &[&str]) -> u64 {
    let mut bans: Vec<String> = banned_cards
        .iter()
        .map(|s| strip_control_and_invisible(s).trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    bans.sort();
    bans.dedup();

    let mut unbans: Vec<String> = unbanned_cards
        .iter()
        .map(|s| strip_control_and_invisible(s).trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    unbans.sort();
    unbans.dedup();

    let mut payload = String::from("EF-BANLIST-V1\nB:");
    for card in &bans {
        payload.push_str(card);
        payload.push('|');
    }
    payload.push_str("\nU:");
    for card in &unbans {
        payload.push_str(card);
        payload.push('|');
    }
    fnv1a_64(payload.as_bytes())
}

/// Candidate player queued for Rule-0 4-player pod matching.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule0PodCandidate {
    /// Stable unique player identifier (final deterministic tiebreaker).
    pub player_id: String,
    /// Exact custom banlist hash agreed to by this player.
    pub banlist_hash: u64,
    /// Required decklist visibility policy.
    pub visibility_policy: PodDecklistPolicy,
    /// Power bracket in `1..=4` (sanitized on evaluation).
    pub bracket: u8,
    /// Explicit opt-in for Ante stakes (`false` players are strictly isolated).
    pub ante_opt_in: bool,
    /// Accumulated Swiss match points.
    pub match_points: u32,
    /// Opponent match-win percentage in basis points (`0..=10_000`).
    pub opp_match_win_bps: u32,
    /// Personal game-win percentage in basis points (`0..=10_000`).
    pub game_win_bps: u32,
    /// Integer Elo rating used as secondary tiebreaker.
    pub rating_elo: u32,
}

/// Minimal scalar key used for zero-escape Kani compatibility proofs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule0CompatibilityKey {
    /// Custom banlist hash.
    pub banlist_hash: u64,
    /// Visibility policy discriminant (`0=Hidden`, `1=Open`, `2=HostOnly`).
    pub visibility_code: u8,
    /// Power bracket (`1..=4`).
    pub bracket: u8,
    /// Explicit Ante opt-in flag.
    pub ante_opt_in: bool,
}

impl Rule0PodCandidate {
    /// Extracts the scalar compatibility key for constant-time checks.
    #[must_use]
    pub const fn compatibility_key(&self) -> Rule0CompatibilityKey {
        Rule0CompatibilityKey {
            banlist_hash: self.banlist_hash,
            visibility_code: self.visibility_policy.code(),
            bracket: sanitize_rule0_bracket(self.bracket),
            ante_opt_in: self.ante_opt_in,
        }
    }
}

/// Clamps any raw bracket scalar into `RULE0_MIN_BRACKET..=RULE0_MAX_BRACKET` (`1..=4`).
#[must_use]
pub const fn sanitize_rule0_bracket(bracket: u8) -> u8 {
    if bracket < RULE0_MIN_BRACKET {
        RULE0_MIN_BRACKET
    } else if bracket > RULE0_MAX_BRACKET {
        RULE0_MAX_BRACKET
    } else {
        bracket
    }
}

/// Reason a candidate set failed Rule-0 pod compatibility validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule0IncompatibilityReason {
    /// Banlist hashes do not match exactly across all four seats.
    BanlistHashMismatch,
    /// Decklist visibility policies differ across seats.
    VisibilityMismatch,
    /// Ante opt-in flags are mixed between opted-in and opted-out players.
    AnteOptInMismatch,
    /// Power bracket spread exceeds `max_bracket_spread`.
    BracketSpreadExceeded,
}

/// Pure scalar compatibility check for exactly four seats.
///
/// Enforces:
/// 1. Identical `banlist_hash` across all 4 seats.
/// 2. Identical `visibility_code` across all 4 seats.
/// 3. Identical `ante_opt_in` across all 4 seats (zero mixing!).
/// 4. `max(bracket) - min(bracket) <= max_bracket_spread` (clamped `0..=3`).
pub const fn check_4seat_compatibility(
    seats: [Rule0CompatibilityKey; COMMANDER_POD_SEATS],
    max_bracket_spread: u8,
) -> Result<(), Rule0IncompatibilityReason> {
    let spread_cap = if max_bracket_spread > 3 {
        3
    } else {
        max_bracket_spread
    };
    let h0 = seats[0].banlist_hash;
    let v0 = seats[0].visibility_code;
    let a0 = seats[0].ante_opt_in;
    let mut min_b = sanitize_rule0_bracket(seats[0].bracket);
    let mut max_b = min_b;

    let mut i = 1;
    while i < COMMANDER_POD_SEATS {
        if seats[i].banlist_hash != h0 {
            return Err(Rule0IncompatibilityReason::BanlistHashMismatch);
        }
        if seats[i].visibility_code != v0 {
            return Err(Rule0IncompatibilityReason::VisibilityMismatch);
        }
        if seats[i].ante_opt_in != a0 {
            return Err(Rule0IncompatibilityReason::AnteOptInMismatch);
        }
        let b = sanitize_rule0_bracket(seats[i].bracket);
        if b < min_b {
            min_b = b;
        }
        if b > max_b {
            max_b = b;
        }
        i += 1;
    }

    if max_b - min_b > spread_cap {
        return Err(Rule0IncompatibilityReason::BracketSpreadExceeded);
    }
    Ok(())
}

/// Convenience boolean wrapper over [`check_4seat_compatibility`].
#[must_use]
pub const fn are_4seats_rule0_compatible(
    seats: [Rule0CompatibilityKey; COMMANDER_POD_SEATS],
    max_bracket_spread: u8,
) -> bool {
    check_4seat_compatibility(seats, max_bracket_spread).is_ok()
}

/// Formed 4-player Rule-0 Commander pod with deterministic seating order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule0MatchedPod {
    /// Zero-based pod index within the round.
    pub pod_index: usize,
    /// Shared custom banlist hash guaranteed identical across all 4 seats.
    pub banlist_hash: u64,
    /// Shared decklist visibility policy guaranteed identical across all 4 seats.
    pub visibility_policy: PodDecklistPolicy,
    /// Shared Ante opt-in flag (`true` iff all 4 players explicitly opted in).
    pub is_ante_pod: bool,
    /// Minimum sanitized bracket in the pod.
    pub min_bracket: u8,
    /// Maximum sanitized bracket in the pod.
    pub max_bracket: u8,
    /// Actual bracket spread (`max_bracket - min_bracket <= max_bracket_spread`).
    pub bracket_spread: u8,
    /// Seat-ordered player identifiers (seat 0..3).
    pub seat_player_ids: [String; COMMANDER_POD_SEATS],
    /// Lowercase 16-hex FNV-1a digest uniquely fingerprinting this pod.
    pub pod_digest_hex: String,
}

/// Result of running deterministic Swiss 4-player Rule-0 pod matchmaking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule0RoundSeating {
    /// Round ordinal (1-based).
    pub round: u32,
    /// Formed compatible 4-player pods.
    pub pods: Vec<Rule0MatchedPod>,
    /// Player IDs that could not form a complete compatible 4-player pod.
    pub unmatched_player_ids: Vec<String>,
    /// Lowercase 16-hex FNV-1a digest over the entire round seating.
    pub round_digest_hex: String,
}

/// Sorts candidates deterministically by Swiss tiebreakers:
/// `(match_points DESC, opp_match_win_bps DESC, game_win_bps DESC, rating_elo DESC, player_id ASC)`.
#[must_use]
pub fn sort_swiss_standings(mut candidates: Vec<Rule0PodCandidate>) -> Vec<Rule0PodCandidate> {
    candidates.sort_by(|a, b| {
        b.match_points
            .cmp(&a.match_points)
            .then_with(|| b.opp_match_win_bps.cmp(&a.opp_match_win_bps))
            .then_with(|| b.game_win_bps.cmp(&a.game_win_bps))
            .then_with(|| b.rating_elo.cmp(&a.rating_elo))
            .then_with(|| a.player_id.cmp(&b.player_id))
    });
    candidates
}

/// Partitions contenders into exact `(banlist_hash, visibility_policy, ante_opt_in)`
/// compatibility pools, sorts each pool by Swiss tiebreakers, forms 4-player pods
/// respecting `max_bracket_spread`, and rotates seat order deterministically by `round`.
#[must_use]
pub fn seat_swiss_4pods(
    round: u32,
    candidates: &[Rule0PodCandidate],
    cfg: Rule0MatchConfig,
) -> Rule0RoundSeating {
    let c = cfg.sanitized();
    let mut sorted = sort_swiss_standings(candidates.to_vec());
    // Deduplicate identical player IDs deterministically while preserving top standing.
    let mut seen = std::collections::BTreeSet::new();
    sorted.retain(|p| seen.insert(p.player_id.clone()));

    let mut used = vec![false; sorted.len()];
    let mut pods = Vec::new();
    let rotation = usize::try_from(round.saturating_sub(1)).unwrap_or(0) % COMMANDER_POD_SEATS;

    for i in 0..sorted.len() {
        if used[i] {
            continue;
        }
        let anchor = &sorted[i];
        let mut group = vec![i];
        let mut min_b = sanitize_rule0_bracket(anchor.bracket);
        let mut max_b = min_b;

        for (j, cand) in sorted.iter().enumerate().skip(i + 1) {
            if group.len() == COMMANDER_POD_SEATS {
                break;
            }
            if used[j] {
                continue;
            }
            if cand.banlist_hash != anchor.banlist_hash
                || cand.visibility_policy != anchor.visibility_policy
                || cand.ante_opt_in != anchor.ante_opt_in
            {
                continue;
            }
            let cb = sanitize_rule0_bracket(cand.bracket);
            let next_min = min_b.min(cb);
            let next_max = max_b.max(cb);
            if next_max - next_min > c.max_bracket_spread {
                continue;
            }
            min_b = next_min;
            max_b = next_max;
            group.push(j);
        }

        if group.len() == COMMANDER_POD_SEATS {
            let keys = [
                sorted[group[0]].compatibility_key(),
                sorted[group[1]].compatibility_key(),
                sorted[group[2]].compatibility_key(),
                sorted[group[3]].compatibility_key(),
            ];
            if !are_4seats_rule0_compatible(keys, c.max_bracket_spread) {
                continue;
            }
            for &idx in &group {
                used[idx] = true;
            }
            let seat_shift = (rotation + pods.len()) % COMMANDER_POD_SEATS;
            let s0 = sorted[group[seat_shift % COMMANDER_POD_SEATS]]
                .player_id
                .clone();
            let s1 = sorted[group[(seat_shift + 1) % COMMANDER_POD_SEATS]]
                .player_id
                .clone();
            let s2 = sorted[group[(seat_shift + 2) % COMMANDER_POD_SEATS]]
                .player_id
                .clone();
            let s3 = sorted[group[(seat_shift + 3) % COMMANDER_POD_SEATS]]
                .player_id
                .clone();
            let seat_player_ids = [s0, s1, s2, s3];
            let pod_digest_hex = compute_pod_digest_hex(
                round,
                pods.len(),
                anchor.banlist_hash,
                anchor.visibility_policy,
                anchor.ante_opt_in,
                &seat_player_ids,
            );
            pods.push(Rule0MatchedPod {
                pod_index: pods.len(),
                banlist_hash: anchor.banlist_hash,
                visibility_policy: anchor.visibility_policy,
                is_ante_pod: anchor.ante_opt_in,
                min_bracket: min_b,
                max_bracket: max_b,
                bracket_spread: max_b - min_b,
                seat_player_ids,
                pod_digest_hex,
            });
        }
    }

    let unmatched_player_ids: Vec<String> = sorted
        .iter()
        .enumerate()
        .filter(|(idx, _)| !used[*idx])
        .map(|(_, p)| p.player_id.clone())
        .collect();

    let round_digest_hex = compute_round_digest_hex(round, &pods, &unmatched_player_ids);
    Rule0RoundSeating {
        round,
        pods,
        unmatched_player_ids,
        round_digest_hex,
    }
}

fn compute_pod_digest_hex(
    round: u32,
    pod_index: usize,
    banlist_hash: u64,
    visibility: PodDecklistPolicy,
    is_ante: bool,
    seats: &[String; COMMANDER_POD_SEATS],
) -> String {
    let mut s = format!(
        "POD:{round}:{pod_index}:{banlist_hash:016x}:{}:{}:",
        visibility.code(),
        u8::from(is_ante)
    );
    for id in seats {
        s.push_str(id);
        s.push('|');
    }
    format!("{:016x}", fnv1a_64(s.as_bytes()))
}

fn compute_round_digest_hex(round: u32, pods: &[Rule0MatchedPod], unmatched: &[String]) -> String {
    let mut s = format!("ROUND:{round}:");
    for pod in pods {
        s.push_str(&pod.pod_digest_hex);
        s.push(',');
    }
    s.push_str("UNMATCHED:");
    for id in unmatched {
        s.push_str(id);
        s.push('|');
    }
    format!("{:016x}", fnv1a_64(s.as_bytes()))
}

/// Computes the deterministic FNV-1a 64-bit hex digest of a [`Rule0RoundSeating`].
#[must_use]
pub fn rule0_round_digest_hex(seating: &Rule0RoundSeating) -> String {
    compute_round_digest_hex(seating.round, &seating.pods, &seating.unmatched_player_ids)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: non-Ante players are never paired into Ante pods.
    #[kani::proof]
    fn proof_non_ante_players_never_paired_into_ante_pods() {
        let h: u64 = kani::any();
        let v: u8 = kani::any();
        let b0: u8 = kani::any();
        let b1: u8 = kani::any();
        let b2: u8 = kani::any();
        let b3: u8 = kani::any();
        let a0: bool = kani::any();
        let a1: bool = kani::any();
        let a2: bool = kani::any();
        let a3: bool = kani::any();
        let spread: u8 = kani::any();
        let seats = [
            Rule0CompatibilityKey {
                banlist_hash: h,
                visibility_code: v,
                bracket: b0,
                ante_opt_in: a0,
            },
            Rule0CompatibilityKey {
                banlist_hash: h,
                visibility_code: v,
                bracket: b1,
                ante_opt_in: a1,
            },
            Rule0CompatibilityKey {
                banlist_hash: h,
                visibility_code: v,
                bracket: b2,
                ante_opt_in: a2,
            },
            Rule0CompatibilityKey {
                banlist_hash: h,
                visibility_code: v,
                bracket: b3,
                ante_opt_in: a3,
            },
        ];
        if are_4seats_rule0_compatible(seats, spread) {
            assert!(a0 == a1 && a1 == a2 && a2 == a3);
        }
    }

    /// Zero-escape proof: banlist hash mismatch never forms a pod.
    #[kani::proof]
    fn proof_banlist_hash_mismatch_never_forms_pod() {
        let h0: u64 = kani::any();
        let h1: u64 = kani::any();
        let h2: u64 = kani::any();
        let h3: u64 = kani::any();
        let v: u8 = kani::any();
        let b: u8 = kani::any();
        let a: bool = kani::any();
        let spread: u8 = kani::any();
        let seats = [
            Rule0CompatibilityKey {
                banlist_hash: h0,
                visibility_code: v,
                bracket: b,
                ante_opt_in: a,
            },
            Rule0CompatibilityKey {
                banlist_hash: h1,
                visibility_code: v,
                bracket: b,
                ante_opt_in: a,
            },
            Rule0CompatibilityKey {
                banlist_hash: h2,
                visibility_code: v,
                bracket: b,
                ante_opt_in: a,
            },
            Rule0CompatibilityKey {
                banlist_hash: h3,
                visibility_code: v,
                bracket: b,
                ante_opt_in: a,
            },
        ];
        if are_4seats_rule0_compatible(seats, spread) {
            assert!(h0 == h1 && h1 == h2 && h2 == h3);
        }
    }
}
