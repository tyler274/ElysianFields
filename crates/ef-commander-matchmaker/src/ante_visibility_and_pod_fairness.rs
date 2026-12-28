//! Strict 4-player Commander pod segregation by Ante mode, visibility policy,
//! and lobby-admin override digest, with bounded queue capacity, starvation-free
//! saturating wait-tick aging, bracket spread checking, and deterministic digests.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, pure integer, zero
//! floats, zero `HashMap`/`std::time`/`rand`. Reuses `ef_core::digest::fnv1a_64`
//! and `crate::rule0_pod_matcher::COMMANDER_POD_SEATS` plus
//! `crate::types::{MIN_BRACKET, MAX_BRACKET}`.

use std::collections::BTreeMap;

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::rule0_pod_matcher::COMMANDER_POD_SEATS;
use crate::types::{MAX_BRACKET, MIN_BRACKET};

/// Maximum queued players permitted inside [`SegregatedPodQueue`].
pub const MAX_SEGREGATED_QUEUE_CAPACITY: usize = 256;

/// Default maximum permitted Commander Bracket spread inside a single 4-player pod.
pub const DEFAULT_MAX_BRACKET_SPREAD: u8 = 1;

/// Number of unconditional zero-escape Kani proof harnesses in this module.
pub const POD_SEGREGATION_KANI_HARNESS_COUNT: usize = 2;

/// Strict Ante wagering queue mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PodAnteMode {
    /// Standard zero-Ante queue.
    NoAnte,
    /// Opt-in unanimous Ante queue (never mixed with `NoAnte`).
    AnteEnabled,
}

/// Pod-level decklist visibility segregation policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PodVisibilityPolicy {
    /// Closed host-validation-only decklists.
    Closed,
    /// Commanders revealed publicly; 99 cards hidden.
    CommandersOnly,
    /// Full open decklists.
    Open,
}

/// Exact isolation key governing which tickets may be seated together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PodSegregationKey {
    /// Ante wagering mode (`NoAnte` vs `AnteEnabled`).
    pub ante_mode: PodAnteMode,
    /// Decklist visibility policy.
    pub visibility: PodVisibilityPolicy,
    /// Ruleset override digest (`0` = baseline standard Commander ruleset).
    pub override_digest: u64,
}

impl PodSegregationKey {
    /// Baseline standard zero-Ante, closed-decklist pod key.
    #[must_use]
    pub const fn standard_closed() -> Self {
        Self {
            ante_mode: PodAnteMode::NoAnte,
            visibility: PodVisibilityPolicy::Closed,
            override_digest: 0,
        }
    }
}

/// Single player ticket held inside [`SegregatedPodQueue`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegregatedQueueTicket {
    /// Unique player identifier.
    pub player_id: u64,
    /// Declared Commander Bracket (`1..=5`).
    pub bracket: u8,
    /// Accumulated wait ticks (saturating monotonic aging).
    pub wait_ticks: u64,
    /// Exact segregation key that all 4 seated players must match.
    pub key: PodSegregationKey,
}

/// Errors emitted when enqueueing into [`SegregatedPodQueue`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SegregationQueueError {
    /// Queue reached [`MAX_SEGREGATED_QUEUE_CAPACITY`].
    #[error("segregated queue full: {current} / {max_capacity}")]
    QueueFull {
        /// Current queued ticket count.
        current: usize,
        /// Hard queue ceiling (`256`).
        max_capacity: usize,
    },
    /// Player ID already present in queue.
    #[error("player {player_id} is already queued")]
    DuplicatePlayer {
        /// Repeated player identifier.
        player_id: u64,
    },
    /// Declared bracket fell outside `1..=5`.
    #[error("player {player_id} has invalid bracket {bracket} (expected 1..=5)")]
    InvalidBracket {
        /// Player identifier.
        player_id: u64,
        /// Out-of-range bracket.
        bracket: u8,
    },
}

/// Deterministic 4-player pod assignment emitted by [`SegregatedPodQueue::form_segregated_pods`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegregatedPodAssignment {
    /// Shared segregation key guaranteed identical across all 4 players.
    pub key: PodSegregationKey,
    /// Seated player IDs sorted ascending.
    pub player_ids: [u64; COMMANDER_POD_SEATS],
    /// Brackets aligned to `player_ids`.
    pub brackets: [u8; COMMANDER_POD_SEATS],
    /// Lowest bracket inside this pod.
    pub min_bracket: u8,
    /// Highest bracket inside this pod.
    pub max_bracket: u8,
    /// Exact `max_bracket - min_bracket` spread.
    pub bracket_spread: u8,
    /// `true` when `bracket_spread <= configured max_bracket_spread`.
    pub within_spread_cap: bool,
    /// Highest wait ticks among the 4 seated players.
    pub max_wait_ticks: u64,
    /// Deterministic hex digest sealing pod composition via `ef_core::digest::fnv1a_64`.
    pub pod_digest: String,
}

/// Pure equality check enforcing strict Ante, visibility, and override isolation.
#[must_use]
pub const fn keys_match_pure(a: PodSegregationKey, b: PodSegregationKey) -> bool {
    (a.ante_mode as u8) == (b.ante_mode as u8)
        && (a.visibility as u8) == (b.visibility as u8)
        && a.override_digest == b.override_digest
}

/// Pure saturating wait-tick aging function (starvation-free, overflow-safe).
#[must_use]
pub const fn age_wait_ticks_pure(current: u64, delta: u64) -> u64 {
    current.saturating_add(delta)
}

/// Pure exact bracket-spread computation across 4 seated players.
#[must_use]
pub const fn compute_pod_bracket_spread_pure(brackets: [u8; COMMANDER_POD_SEATS]) -> (u8, u8, u8) {
    let mut lo = brackets[0];
    let mut hi = brackets[0];
    let mut idx = 1usize;
    while idx < COMMANDER_POD_SEATS {
        if brackets[idx] < lo {
            lo = brackets[idx];
        }
        if brackets[idx] > hi {
            hi = brackets[idx];
        }
        idx += 1;
    }
    (lo, hi, hi - lo)
}

/// Bounded deterministic matchmaking queue enforcing strict 4-player pod segregation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegregatedPodQueue {
    tickets: BTreeMap<u64, SegregatedQueueTicket>,
}

impl SegregatedPodQueue {
    /// Creates an empty segregated queue.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            tickets: BTreeMap::new(),
        }
    }

    /// Returns the number of players currently waiting in the queue.
    #[must_use]
    pub fn len(&self) -> usize {
        self.tickets.len()
    }

    /// Returns `true` when no players are waiting in the queue.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tickets.is_empty()
    }

    /// Enqueues a validated ticket enforcing capacity `<= 256`, uniqueness, and `1..=5` bracket.
    pub fn enqueue(&mut self, ticket: SegregatedQueueTicket) -> Result<(), SegregationQueueError> {
        if self.tickets.len() >= MAX_SEGREGATED_QUEUE_CAPACITY {
            return Err(SegregationQueueError::QueueFull {
                current: self.tickets.len(),
                max_capacity: MAX_SEGREGATED_QUEUE_CAPACITY,
            });
        }
        if self.tickets.contains_key(&ticket.player_id) {
            return Err(SegregationQueueError::DuplicatePlayer {
                player_id: ticket.player_id,
            });
        }
        if ticket.bracket < MIN_BRACKET || ticket.bracket > MAX_BRACKET {
            return Err(SegregationQueueError::InvalidBracket {
                player_id: ticket.player_id,
                bracket: ticket.bracket,
            });
        }
        self.tickets.insert(ticket.player_id, ticket);
        Ok(())
    }

    /// Advances wait ticks for every queued ticket using saturating addition.
    pub fn advance_wait_ticks(&mut self, delta: u64) {
        for ticket in self.tickets.values_mut() {
            ticket.wait_ticks = age_wait_ticks_pure(ticket.wait_ticks, delta);
        }
    }

    /// Forms deterministic, strictly segregated 4-player pods prioritizing longest-waiting
    /// tickets first while respecting `max_bracket_spread`.
    pub fn form_segregated_pods(&mut self, max_bracket_spread: u8) -> Vec<SegregatedPodAssignment> {
        let mut buckets: BTreeMap<PodSegregationKey, Vec<SegregatedQueueTicket>> = BTreeMap::new();
        for &ticket in self.tickets.values() {
            buckets.entry(ticket.key).or_default().push(ticket);
        }

        let mut formed = Vec::new();
        let mut consumed_ids = Vec::new();

        for (key, mut pool) in buckets {
            // Starvation-free ordering: longest wait first, then bracket ASC, player_id ASC.
            pool.sort_by(|a, b| {
                b.wait_ticks
                    .cmp(&a.wait_ticks)
                    .then_with(|| a.bracket.cmp(&b.bracket))
                    .then_with(|| a.player_id.cmp(&b.player_id))
            });

            let mut used = vec![false; pool.len()];
            for anchor_idx in 0..pool.len() {
                if used[anchor_idx] {
                    continue;
                }
                let anchor = pool[anchor_idx];
                let mut group_indices = vec![anchor_idx];
                let mut cur_lo = anchor.bracket;
                let mut cur_hi = anchor.bracket;

                for cand_idx in (anchor_idx + 1)..pool.len() {
                    if used[cand_idx] {
                        continue;
                    }
                    let cand = pool[cand_idx];
                    let next_lo = cur_lo.min(cand.bracket);
                    let next_hi = cur_hi.max(cand.bracket);
                    if next_hi - next_lo <= max_bracket_spread {
                        group_indices.push(cand_idx);
                        cur_lo = next_lo;
                        cur_hi = next_hi;
                        if group_indices.len() == COMMANDER_POD_SEATS {
                            break;
                        }
                    }
                }

                if group_indices.len() == COMMANDER_POD_SEATS {
                    let mut group: Vec<SegregatedQueueTicket> = group_indices
                        .into_iter()
                        .map(|idx| {
                            used[idx] = true;
                            pool[idx]
                        })
                        .collect();
                    group.sort_by_key(|t| t.player_id);

                    let player_ids = [
                        group[0].player_id,
                        group[1].player_id,
                        group[2].player_id,
                        group[3].player_id,
                    ];
                    let brackets = [
                        group[0].bracket,
                        group[1].bracket,
                        group[2].bracket,
                        group[3].bracket,
                    ];
                    let max_wait_ticks = group.iter().map(|t| t.wait_ticks).max().unwrap_or(0);
                    let (min_bracket, max_bracket, bracket_spread) =
                        compute_pod_bracket_spread_pure(brackets);

                    let payload = serde_json::to_vec(&(key, player_ids, brackets, bracket_spread))
                        .unwrap_or_default();
                    let pod_digest = format!("{:016x}", fnv1a_64(&payload));

                    for id in player_ids {
                        consumed_ids.push(id);
                    }
                    formed.push(SegregatedPodAssignment {
                        key,
                        player_ids,
                        brackets,
                        min_bracket,
                        max_bracket,
                        bracket_spread,
                        within_spread_cap: bracket_spread <= max_bracket_spread,
                        max_wait_ticks,
                        pod_digest,
                    });
                }
            }
        }

        for id in consumed_ids {
            let _ = self.tickets.remove(&id);
        }

        formed
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// segregation keys match iff Ante mode, visibility policy, and override digest match.
    #[kani::proof]
    fn proof_segregation_key_strictly_isolates_ante_visibility_and_override() {
        let a_ante = if kani::any::<bool>() {
            PodAnteMode::AnteEnabled
        } else {
            PodAnteMode::NoAnte
        };
        let b_ante = if kani::any::<bool>() {
            PodAnteMode::AnteEnabled
        } else {
            PodAnteMode::NoAnte
        };
        let a_vis = match kani::any::<u8>() % 3 {
            0 => PodVisibilityPolicy::Closed,
            1 => PodVisibilityPolicy::CommandersOnly,
            _ => PodVisibilityPolicy::Open,
        };
        let b_vis = match kani::any::<u8>() % 3 {
            0 => PodVisibilityPolicy::Closed,
            1 => PodVisibilityPolicy::CommandersOnly,
            _ => PodVisibilityPolicy::Open,
        };
        let a_ov: u64 = kani::any();
        let b_ov: u64 = kani::any();

        let ka = PodSegregationKey {
            ante_mode: a_ante,
            visibility: a_vis,
            override_digest: a_ov,
        };
        let kb = PodSegregationKey {
            ante_mode: b_ante,
            visibility: b_vis,
            override_digest: b_ov,
        };
        assert!(keys_match_pure(ka, kb) == (ka == kb));
    }

    /// Unconditional proof (zero assumption escapes):
    /// saturating aging never decreases wait ticks and spread stays in `0..=4` for valid brackets.
    #[kani::proof]
    fn proof_aging_saturates_and_spread_check_exact() {
        let cur: u64 = kani::any();
        let delta: u64 = kani::any();
        assert!(age_wait_ticks_pure(cur, delta) >= cur);

        let b0 = (kani::any::<u8>() % 5) + 1;
        let b1 = (kani::any::<u8>() % 5) + 1;
        let b2 = (kani::any::<u8>() % 5) + 1;
        let b3 = (kani::any::<u8>() % 5) + 1;
        let (lo, hi, spread) = compute_pod_bracket_spread_pure([b0, b1, b2, b3]);
        assert!(lo <= hi);
        assert!(spread == hi - lo);
        assert!(spread <= 4);
    }
}
