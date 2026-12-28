//! Bounded deterministic lazy hypergeometric draw-odds cache and rate-limited
//! HSR character banter budget with Book 1-4B Spoiler Firewall and Commercial
//! narrator fallback routing.
//!
//! Pure integer math, zero floats, zero `HashMap`/`std::time`/`rand`,
//! `#![forbid(unsafe_code)]`, `wasm32`-clean, and pure ASCII.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::weather_reactions_and_privacy::{
    DIRECTOR_COMMERCIAL_FALLBACK_UUID, DirectorDistributionMode, scrub_director_line_ascii,
};

/// Maximum entries retained in [`LazyOddsCache`].
pub const MAX_ODDS_CACHE_ENTRIES: usize = 256;

/// Maximum valid basis points (`100.00%`).
pub const MAX_ODDS_BPS: u16 = 10_000;

/// Maximum population supported by the exact `u128` hypergeometric evaluator.
pub const MAX_HYPERGEOM_POP: u32 = 250;

/// Maximum permitted banter line length in ASCII bytes.
pub const MAX_BANTER_LINE_BYTES: usize = 240;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const LAZY_ODDS_BANTER_KANI_HARNESS_COUNT: usize = 2;

/// Composite deterministic cache key for draw-odds queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LazyOddsCacheKey {
    /// Deterministic digest of the remaining library state.
    pub library_digest: u64,
    /// Current hand size at query time.
    pub hand_size: u16,
    /// Number of upcoming draws evaluated.
    pub draw_count: u16,
}

/// Cached pure-integer hypergeometric draw-odds entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedOddsEntry {
    /// Probability of drawing at least one target hit in `draw_count` draws (`0..=10_000`).
    pub at_least_one_bps: u16,
    /// Probability of missing all targets in `draw_count` draws (`0..=10_000`).
    pub miss_all_bps: u16,
    /// Monotonic insertion sequence used for deterministic oldest-entry eviction.
    pub insert_seq: u64,
}

/// Deterministic bounded cache eliminating redundant per-frame hypergeometric recomputation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LazyOddsCache {
    max_entries: usize,
    next_seq: u64,
    hits: u64,
    misses: u64,
    evictions: u64,
    invalidations: u64,
    entries: BTreeMap<LazyOddsCacheKey, CachedOddsEntry>,
}

impl Default for LazyOddsCache {
    fn default() -> Self {
        Self::new(MAX_ODDS_CACHE_ENTRIES)
    }
}

impl LazyOddsCache {
    /// Constructs a bounded lazy odds cache (`max_entries` clamped to `1..=MAX_ODDS_CACHE_ENTRIES`).
    #[must_use]
    pub const fn new(max_entries: usize) -> Self {
        let bounded = if max_entries == 0 {
            1
        } else if max_entries > MAX_ODDS_CACHE_ENTRIES {
            MAX_ODDS_CACHE_ENTRIES
        } else {
            max_entries
        };
        Self {
            max_entries: bounded,
            next_seq: 1,
            hits: 0,
            misses: 0,
            evictions: 0,
            invalidations: 0,
            entries: BTreeMap::new(),
        }
    }

    /// Configured maximum retained entries.
    #[must_use]
    pub const fn max_entries(&self) -> usize {
        self.max_entries
    }

    /// Current entry count.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Total cache hits.
    #[must_use]
    pub const fn hits(&self) -> u64 {
        self.hits
    }

    /// Total cache misses.
    #[must_use]
    pub const fn misses(&self) -> u64 {
        self.misses
    }

    /// Total evicted entries.
    #[must_use]
    pub const fn evictions(&self) -> u64 {
        self.evictions
    }

    /// Total invalidated entries.
    #[must_use]
    pub const fn invalidations(&self) -> u64 {
        self.invalidations
    }

    /// Queries the cached entry for `key`, computing pure-integer odds strictly on miss.
    pub fn get_or_compute(
        &mut self,
        key: LazyOddsCacheKey,
        population: u32,
        successes: u32,
    ) -> CachedOddsEntry {
        if let Some(&existing) = self.entries.get(&key) {
            self.hits = self.hits.saturating_add(1);
            return existing;
        }
        self.misses = self.misses.saturating_add(1);
        let at_least_one_bps =
            hypergeom_hit_bps_pure(population, successes, u32::from(key.draw_count));
        let miss_all_bps = MAX_ODDS_BPS.saturating_sub(at_least_one_bps);
        let entry = CachedOddsEntry {
            at_least_one_bps,
            miss_all_bps,
            insert_seq: self.next_seq,
        };
        self.next_seq = self.next_seq.saturating_add(1);

        if self.entries.len() >= self.max_entries
            && let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(_, v)| v.insert_seq)
                .map(|(k, _)| *k)
        {
            let _ = self.entries.remove(&oldest_key);
            self.evictions = self.evictions.saturating_add(1);
        }
        let _ = self.entries.insert(key, entry);
        entry
    }

    /// Invalidates all cached entries matching a modified `library_digest`.
    pub fn invalidate_for_library(&mut self, library_digest: u64) -> usize {
        let to_remove: Vec<LazyOddsCacheKey> = self
            .entries
            .keys()
            .copied()
            .filter(|k| k.library_digest == library_digest)
            .collect();
        let count = to_remove.len();
        for key in to_remove {
            let _ = self.entries.remove(&key);
        }
        self.invalidations = self.invalidations.saturating_add(count as u64);
        count
    }

    /// Clears the entire cache on deck swap or match reset.
    pub fn invalidate_all(&mut self) -> usize {
        let count = self.entries.len();
        self.entries.clear();
        self.invalidations = self.invalidations.saturating_add(count as u64);
        count
    }
}

const fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

/// Pure-integer overflow-safe probability `P(X >= 1)` in basis points (`0..=10_000`)
/// for drawing `draws` cards without replacement from `population` containing `successes`.
#[must_use]
pub const fn hypergeom_hit_bps_pure(population: u32, successes: u32, draws: u32) -> u16 {
    if population == 0 || successes == 0 || draws == 0 {
        return 0;
    }
    let pop = if population > MAX_HYPERGEOM_POP {
        MAX_HYPERGEOM_POP
    } else {
        population
    };
    let succ = if successes > pop { pop } else { successes };
    let d = if draws > pop { pop } else { draws };
    let failures = pop - succ;
    if d > failures {
        return MAX_ODDS_BPS;
    }

    // P(miss all) = prod_{i=0..d} (failures - i) / (pop - i) with exact GCD cancellation.
    let mut num: u128 = 1;
    let mut den: u128 = 1;
    let mut i: u32 = 0;
    while i < d {
        let mut f = (failures - i) as u128;
        let mut p = (pop - i) as u128;
        let g1 = gcd_u128(f, den);
        if g1 > 1 {
            f /= g1;
            den /= g1;
        }
        let g2 = gcd_u128(num, p);
        if g2 > 1 {
            num /= g2;
            p /= g2;
        }
        while (f > 0 && num > u128::MAX / f) || (p > 0 && den > u128::MAX / p) {
            num >>= 1;
            den >>= 1;
            if num == 0 {
                return MAX_ODDS_BPS;
            }
            if den == 0 {
                return 0;
            }
        }
        num *= f;
        den *= p;
        i += 1;
    }
    while num > u128::MAX / (MAX_ODDS_BPS as u128) {
        num >>= 1;
        den >>= 1;
        if den == 0 {
            return 0;
        }
    }
    if den == 0 {
        return 0;
    }
    let miss_bps = ((num * (MAX_ODDS_BPS as u128)) / den) as u16;
    MAX_ODDS_BPS.saturating_sub(miss_bps)
}

/// Configuration for the rate-limited HSR character banter budget guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BanterBudgetConfig {
    /// Minimum ticks required between consecutive emitted banter lines.
    pub cooldown_ticks: u64,
    /// Maximum total banter emissions permitted per pod.
    pub max_emits_per_pod: u32,
}

impl Default for BanterBudgetConfig {
    fn default() -> Self {
        Self {
            cooldown_ticks: 10,
            max_emits_per_pod: 24,
        }
    }
}

/// Errors emitted when banter emission violates budget, cooldown, or payload bounds.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BanterBudgetError {
    /// Per-pod banter emission cap has been reached.
    #[error("banter pod cap reached ({emits_used}/{max_emits})")]
    PodCapReached { emits_used: u32, max_emits: u32 },
    /// Cooldown window has not elapsed since the previous banter emission.
    #[error("banter cooldown active at tick {current_tick} (last emit {last_emit_tick})")]
    CooldownActive {
        last_emit_tick: u64,
        current_tick: u64,
    },
    /// Tick moved backwards relative to previous emission.
    #[error("non-monotonic banter tick {current_tick} < {last_emit_tick}")]
    NonMonotonicTick {
        last_emit_tick: u64,
        current_tick: u64,
    },
    /// Banter line exceeded [`MAX_BANTER_LINE_BYTES`] or was empty.
    #[error("invalid banter line length {len} (expected 1..={MAX_BANTER_LINE_BYTES})")]
    InvalidLineLength { len: usize },
}

/// Pure scalar check for banter pod-cap and cooldown eligibility.
#[must_use]
pub const fn can_emit_banter_pure(
    emits_used: u32,
    max_emits: u32,
    last_emit_tick: Option<u64>,
    current_tick: u64,
    cooldown_ticks: u64,
) -> bool {
    if emits_used >= max_emits {
        return false;
    }
    match last_emit_tick {
        None => true,
        Some(prev) => {
            if current_tick < prev {
                false
            } else {
                current_tick - prev >= cooldown_ticks
            }
        }
    }
}

/// Input request to emit a rate-limited HSR character banter line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BanterEmitRequest {
    pub current_tick: u64,
    pub spoiler_book_index: u8,
    pub distribution_mode: DirectorDistributionMode,
    pub voice_uuid: String,
    pub voice_non_commercial_only: bool,
    pub raw_line: String,
}

/// Sanitized banter decision emitted by [`BanterBudgetGuard::try_emit`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BanterEmitDecision {
    pub sanitized_line: String,
    pub spoiler_scrubbed: bool,
    pub active_voice_uuid: String,
    pub voice_fallback_used: bool,
    pub emits_used: u32,
}

/// Stateful per-pod HSR character banter rate limiter with spoiler & licensing gates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BanterBudgetGuard {
    config: BanterBudgetConfig,
    emits_used: u32,
    last_emit_tick: Option<u64>,
}

impl BanterBudgetGuard {
    /// Creates a new banter budget guard.
    #[must_use]
    pub const fn new(config: BanterBudgetConfig) -> Self {
        Self {
            config,
            emits_used: 0,
            last_emit_tick: None,
        }
    }

    /// Emissions used so far in this pod.
    #[must_use]
    pub const fn emits_used(&self) -> u32 {
        self.emits_used
    }

    /// Validates pod cap, cooldown, line bounds, Book 1-4B Spoiler Firewall, and
    /// Commercial narrator fallback before advancing counters.
    pub fn try_emit(
        &mut self,
        req: &BanterEmitRequest,
    ) -> Result<BanterEmitDecision, BanterBudgetError> {
        if self.emits_used >= self.config.max_emits_per_pod {
            return Err(BanterBudgetError::PodCapReached {
                emits_used: self.emits_used,
                max_emits: self.config.max_emits_per_pod,
            });
        }
        if let Some(prev) = self.last_emit_tick {
            if req.current_tick < prev {
                return Err(BanterBudgetError::NonMonotonicTick {
                    last_emit_tick: prev,
                    current_tick: req.current_tick,
                });
            }
            if req.current_tick - prev < self.config.cooldown_ticks {
                return Err(BanterBudgetError::CooldownActive {
                    last_emit_tick: prev,
                    current_tick: req.current_tick,
                });
            }
        }
        let line_len = req.raw_line.len();
        if line_len == 0 || line_len > MAX_BANTER_LINE_BYTES {
            return Err(BanterBudgetError::InvalidLineLength { len: line_len });
        }

        let (sanitized_line, spoiler_scrubbed) =
            scrub_director_line_ascii(&req.raw_line, req.spoiler_book_index);
        let trimmed_voice = req.voice_uuid.trim();
        let fallback_needed = matches!(req.distribution_mode, DirectorDistributionMode::Commercial)
            && (req.voice_non_commercial_only
                || trimmed_voice.is_empty()
                || trimmed_voice.starts_with("local-clone-"));
        let (active_voice_uuid, voice_fallback_used) = if fallback_needed {
            (DIRECTOR_COMMERCIAL_FALLBACK_UUID.to_owned(), true)
        } else {
            (req.voice_uuid.clone(), false)
        };

        self.emits_used = self.emits_used.saturating_add(1);
        self.last_emit_tick = Some(req.current_tick);

        Ok(BanterEmitDecision {
            sanitized_line,
            spoiler_scrubbed,
            active_voice_uuid,
            voice_fallback_used,
            emits_used: self.emits_used,
        })
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: banter eligibility enforces pod cap, monotonic tick, and cooldown.
    #[kani::proof]
    fn prove_banter_budget_enforces_cap_and_cooldown() {
        let used: u32 = kani::any();
        let cap: u32 = kani::any();
        let has_prev: bool = kani::any();
        let prev: u64 = kani::any();
        let now: u64 = kani::any();
        let cooldown: u64 = kani::any();
        let last = if has_prev { Some(prev) } else { None };
        let ok = can_emit_banter_pure(used, cap, last, now, cooldown);
        if used >= cap {
            assert!(!ok);
        } else if let Some(p) = last {
            if now < p || now - p < cooldown {
                assert!(!ok);
            } else {
                assert!(ok);
            }
        } else {
            assert!(ok);
        }
    }

    /// Zero-escape proof: hypergeometric BPS is strictly bounded `0..=10_000` with exact zero endpoints.
    #[kani::proof]
    fn prove_hypergeom_hit_bps_bounded_and_exact_endpoints() {
        let pop: u32 = kani::any();
        let succ: u32 = kani::any();
        let draws: u32 = kani::any();
        let bps = hypergeom_hit_bps_pure(pop, succ, draws);
        assert!(bps <= MAX_ODDS_BPS);
        if pop == 0 || succ == 0 || draws == 0 {
            assert_eq!(bps, 0);
        }
    }
}
