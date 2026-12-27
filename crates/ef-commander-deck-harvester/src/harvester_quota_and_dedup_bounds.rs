//! Offline-safe batch quota clamping, deterministic duplicate deck-key
//! rejection (`BTreeSet`), rate-limit token-bucket conservation, and exact
//! accepted + duplicate + rejected accounting for Commander deck harvesting.

use std::collections::BTreeSet;

use crate::schema::HarvestSource;

/// Minimum allowed harvester batch quota.
pub const MIN_HARVESTER_BATCH_QUOTA: u32 = 1;

/// Maximum allowed harvester batch quota.
pub const MAX_HARVESTER_BATCH_QUOTA: u32 = 1024;

/// Default harvester batch quota when unspecified.
pub const DEFAULT_HARVESTER_BATCH_QUOTA: u32 = 64;

/// Maximum allowed rate-limit bucket capacity.
pub const MAX_RATE_BUCKET_CAPACITY: u32 = 1024;

/// Number of unconditional Kani proof harnesses in this module.
pub const HARVESTER_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Error returned when a bounded harvester counter cannot advance safely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarvesterBoundsError {
    /// Incrementing an accounting counter would overflow `u32::MAX`.
    CounterOverflow,
}

/// Candidate classification passed to [`try_step_harvester_pure`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateKind {
    /// Deck key failed validation (empty or invalid characters).
    InvalidKey,
    /// Normalized deck key was already seen in this batch.
    DuplicateKey,
    /// Normalized deck key is valid and unseen in this batch.
    UniqueKey,
}

/// Outcome recorded for each submitted deck candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarvesterDisposition {
    /// Candidate passed validation, dedup, quota, and rate-limit checks.
    Accepted,
    /// Candidate matched an already-seen canonical deck key.
    Duplicate,
    /// Candidate was rejected because the batch quota was already reached.
    RejectedQuota,
    /// Candidate was rejected because the rate-limit bucket was empty.
    RejectedRateLimit,
    /// Candidate was rejected because its deck key was invalid.
    RejectedInvalidKey,
}

/// Exact per-batch disposition counters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HarvesterAccounting {
    /// Number of accepted unique decks (`<= quota`).
    pub accepted: u32,
    /// Number of rejected duplicate deck keys.
    pub duplicate: u32,
    /// Number of candidates rejected due to exhausted batch quota.
    pub rejected_quota: u32,
    /// Number of candidates rejected due to exhausted rate-limit tokens.
    pub rejected_rate_limit: u32,
    /// Number of candidates rejected due to invalid deck keys.
    pub rejected_invalid_key: u32,
}

impl HarvesterAccounting {
    /// Sum of all rejection counters (quota, rate limit, invalid key).
    #[must_use]
    pub const fn total_rejected(self) -> u64 {
        (self.rejected_quota as u64)
            + (self.rejected_rate_limit as u64)
            + (self.rejected_invalid_key as u64)
    }

    /// Exact total submitted count across accepted, duplicate, and rejected.
    #[must_use]
    pub const fn total_processed(self) -> u64 {
        (self.accepted as u64) + (self.duplicate as u64) + self.total_rejected()
    }

    /// Returns `true` when `accepted + duplicate + total_rejected == submitted`.
    #[must_use]
    pub const fn is_conserved(self, submitted: u64) -> bool {
        self.total_processed() == submitted
    }
}

/// Pure snapshot of quota, rate-limit bucket, and accounting counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarvesterStepState {
    /// Configured batch quota (clamped during stepping).
    pub quota: u32,
    /// Configured bucket capacity (clamped during stepping).
    pub bucket_capacity: u32,
    /// Available rate-limit tokens (clamped to effective capacity).
    pub bucket_available: u32,
    /// Current disposition counters.
    pub accounting: HarvesterAccounting,
}

/// Clamps a requested batch quota into
/// `[MIN_HARVESTER_BATCH_QUOTA, MAX_HARVESTER_BATCH_QUOTA]`.
#[must_use]
pub const fn clamp_batch_quota_pure(requested: u32) -> u32 {
    if requested < MIN_HARVESTER_BATCH_QUOTA {
        MIN_HARVESTER_BATCH_QUOTA
    } else if requested > MAX_HARVESTER_BATCH_QUOTA {
        MAX_HARVESTER_BATCH_QUOTA
    } else {
        requested
    }
}

/// Clamps a rate-limit bucket capacity into `[1, MAX_RATE_BUCKET_CAPACITY]`.
#[must_use]
pub const fn clamp_bucket_capacity_pure(capacity: u32) -> u32 {
    if capacity < 1 {
        1
    } else if capacity > MAX_RATE_BUCKET_CAPACITY {
        MAX_RATE_BUCKET_CAPACITY
    } else {
        capacity
    }
}

/// Refills a token bucket monotonically without exceeding effective capacity.
/// Returns `(next_available, added_tokens)` satisfying
/// `eff_available + added_tokens == next_available <= eff_capacity`.
#[must_use]
pub const fn refill_step_pure(capacity: u32, available: u32, delta_tokens: u32) -> (u32, u32) {
    let eff_cap = clamp_bucket_capacity_pure(capacity);
    let eff_avail = if available > eff_cap {
        eff_cap
    } else {
        available
    };
    let headroom = eff_cap - eff_avail;
    let added = if delta_tokens > headroom {
        headroom
    } else {
        delta_tokens
    };
    (eff_avail + added, added)
}

/// Consumes at most one token from the bucket.
/// Returns `(next_available, consumed)` conserving tokens exactly.
#[must_use]
pub const fn consume_one_pure(capacity: u32, available: u32) -> (u32, bool) {
    let eff_cap = clamp_bucket_capacity_pure(capacity);
    let eff_avail = if available > eff_cap {
        eff_cap
    } else {
        available
    };
    if eff_avail > 0 {
        (eff_avail - 1, true)
    } else {
        (0, false)
    }
}

/// Pure, fail-closed single-step transition for quota, token bucket, and
/// exact disposition accounting.
///
/// Guarantees when returning `Ok((next, disposition))`:
/// - `next.quota == clamp_batch_quota_pure(state.quota)`
/// - `next.bucket_capacity == clamp_bucket_capacity_pure(state.bucket_capacity)`
/// - `next.bucket_available <= next.bucket_capacity`
/// - `next.accounting.accepted <= next.quota`
/// - `next.accounting.total_processed() == state.accounting.total_processed() + 1`
///
/// # Errors
///
/// Returns [`HarvesterBoundsError::CounterOverflow`] if the target counter is
/// already at `u32::MAX`.
pub fn try_step_harvester_pure(
    state: HarvesterStepState,
    candidate: CandidateKind,
) -> Result<(HarvesterStepState, HarvesterDisposition), HarvesterBoundsError> {
    let eff_quota = clamp_batch_quota_pure(state.quota);
    let eff_cap = clamp_bucket_capacity_pure(state.bucket_capacity);
    let eff_avail = state.bucket_available.min(eff_cap);
    let mut next_acct = state.accounting;
    let mut next_avail = eff_avail;

    let disposition = match candidate {
        CandidateKind::InvalidKey => {
            next_acct.rejected_invalid_key = next_acct
                .rejected_invalid_key
                .checked_add(1)
                .ok_or(HarvesterBoundsError::CounterOverflow)?;
            HarvesterDisposition::RejectedInvalidKey
        }
        CandidateKind::DuplicateKey => {
            next_acct.duplicate = next_acct
                .duplicate
                .checked_add(1)
                .ok_or(HarvesterBoundsError::CounterOverflow)?;
            HarvesterDisposition::Duplicate
        }
        CandidateKind::UniqueKey => {
            if next_acct.accepted >= eff_quota {
                next_acct.rejected_quota = next_acct
                    .rejected_quota
                    .checked_add(1)
                    .ok_or(HarvesterBoundsError::CounterOverflow)?;
                HarvesterDisposition::RejectedQuota
            } else {
                let (after_avail, consumed) = consume_one_pure(eff_cap, eff_avail);
                if !consumed {
                    next_acct.rejected_rate_limit = next_acct
                        .rejected_rate_limit
                        .checked_add(1)
                        .ok_or(HarvesterBoundsError::CounterOverflow)?;
                    HarvesterDisposition::RejectedRateLimit
                } else {
                    next_avail = after_avail;
                    next_acct.accepted = next_acct
                        .accepted
                        .checked_add(1)
                        .ok_or(HarvesterBoundsError::CounterOverflow)?;
                    HarvesterDisposition::Accepted
                }
            }
        }
    };

    Ok((
        HarvesterStepState {
            quota: eff_quota,
            bucket_capacity: eff_cap,
            bucket_available: next_avail,
            accounting: next_acct,
        },
        disposition,
    ))
}

/// Deterministic integer token bucket for offline-safe harvester rate limiting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitBucket {
    capacity: u32,
    available: u32,
}

impl RateLimitBucket {
    /// Creates a bounded bucket with clamped capacity and initial token count.
    #[must_use]
    pub const fn new(capacity: u32, initial_tokens: u32) -> Self {
        let eff_cap = clamp_bucket_capacity_pure(capacity);
        let eff_avail = if initial_tokens > eff_cap {
            eff_cap
        } else {
            initial_tokens
        };
        Self {
            capacity: eff_cap,
            available: eff_avail,
        }
    }

    /// Clamped bucket capacity.
    #[must_use]
    pub const fn capacity(self) -> u32 {
        self.capacity
    }

    /// Currently available tokens (`<= capacity`).
    #[must_use]
    pub const fn available(self) -> u32 {
        self.available
    }

    /// Adds up to `delta_tokens` and returns the exact number of tokens added.
    pub fn refill(&mut self, delta_tokens: u32) -> u32 {
        let (next, added) = refill_step_pure(self.capacity, self.available, delta_tokens);
        self.available = next;
        added
    }

    /// Attempts to consume a single token.
    pub fn try_consume(&mut self) -> bool {
        let (next, consumed) = consume_one_pure(self.capacity, self.available);
        self.available = next;
        consumed
    }
}

/// Normalizes a `(source, source_id)` pair into a deterministic ASCII deck key.
/// Returns `None` when `source_id` is empty after trimming or contains
/// whitespace, control, or non-ASCII characters.
#[must_use]
pub fn canonical_deck_key(source: HarvestSource, source_id: &str) -> Option<String> {
    let trimmed = source_id.trim();
    if trimmed.is_empty()
        || trimmed.contains("..")
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_graphic() && b != b':' && b != b'\\')
    {
        return None;
    }
    Some(format!(
        "{}:{}",
        source.as_str(),
        trimmed.to_ascii_lowercase()
    ))
}

/// Deterministic offline-safe batch guard enforcing quota caps, `BTreeSet`
/// deduplication, rate-limit token conservation, and exact disposition counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarvesterBatchGuard {
    quota: u32,
    bucket: RateLimitBucket,
    seen_keys: BTreeSet<String>,
    accounting: HarvesterAccounting,
}

impl HarvesterBatchGuard {
    /// Creates a new batch guard with clamped quota and token bucket.
    #[must_use]
    pub fn new(quota: u32, bucket: RateLimitBucket) -> Self {
        Self {
            quota: clamp_batch_quota_pure(quota),
            bucket,
            seen_keys: BTreeSet::new(),
            accounting: HarvesterAccounting::default(),
        }
    }

    /// Effective batch quota.
    #[must_use]
    pub const fn quota(&self) -> u32 {
        self.quota
    }

    /// Current token bucket snapshot.
    #[must_use]
    pub const fn bucket(&self) -> RateLimitBucket {
        self.bucket
    }

    /// Current exact disposition accounting snapshot.
    #[must_use]
    pub const fn accounting(&self) -> HarvesterAccounting {
        self.accounting
    }

    /// Number of unique accepted canonical deck keys tracked in `seen_keys`.
    #[must_use]
    pub fn seen_count(&self) -> usize {
        self.seen_keys.len()
    }

    /// Refills the underlying rate-limit bucket and returns tokens added.
    pub fn refill(&mut self, delta_tokens: u32) -> u32 {
        self.bucket.refill(delta_tokens)
    }

    /// Evaluates one candidate deck entry against key validation, dedup,
    /// batch quota, and rate-limit token availability.
    ///
    /// # Errors
    ///
    /// Returns [`HarvesterBoundsError::CounterOverflow`] if the target
    /// disposition counter would overflow `u32::MAX`.
    pub fn ingest(
        &mut self,
        source: HarvestSource,
        source_id: &str,
    ) -> Result<HarvesterDisposition, HarvesterBoundsError> {
        let key = canonical_deck_key(source, source_id);
        let candidate = match key.as_deref() {
            None => CandidateKind::InvalidKey,
            Some(k) if self.seen_keys.contains(k) => CandidateKind::DuplicateKey,
            Some(_) => CandidateKind::UniqueKey,
        };

        let snapshot = HarvesterStepState {
            quota: self.quota,
            bucket_capacity: self.bucket.capacity(),
            bucket_available: self.bucket.available(),
            accounting: self.accounting,
        };
        let (next, disposition) = try_step_harvester_pure(snapshot, candidate)?;
        self.bucket = RateLimitBucket::new(next.bucket_capacity, next.bucket_available);
        self.accounting = next.accounting;
        if disposition == HarvesterDisposition::Accepted
            && let Some(k) = key
        {
            self.seen_keys.insert(k);
        }
        Ok(disposition)
    }
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_quota_clamp_and_rate_bucket_conservation() {
        let requested_quota: u32 = kani::any();
        let quota = clamp_batch_quota_pure(requested_quota);
        assert!(quota >= MIN_HARVESTER_BATCH_QUOTA);
        assert!(quota <= MAX_HARVESTER_BATCH_QUOTA);

        let raw_cap: u32 = kani::any();
        let raw_avail: u32 = kani::any();
        let delta: u32 = kani::any();
        let eff_cap = clamp_bucket_capacity_pure(raw_cap);
        let eff_avail = if raw_avail > eff_cap {
            eff_cap
        } else {
            raw_avail
        };

        let (after_refill, added) = refill_step_pure(raw_cap, raw_avail, delta);
        assert!(after_refill <= eff_cap);
        assert!(after_refill >= eff_avail);
        assert_eq!(after_refill, eff_avail + added);
        assert!(added <= delta);

        let (after_consume, consumed) = consume_one_pure(raw_cap, raw_avail);
        assert!(after_consume <= eff_cap);
        if consumed {
            assert_eq!(after_consume + 1, eff_avail);
        } else {
            assert_eq!(eff_avail, 0);
            assert_eq!(after_consume, 0);
        }
    }

    #[kani::proof]
    fn kani_harvester_accounting_and_quota_invariants() {
        let quota: u32 = kani::any();
        let bucket_capacity: u32 = kani::any();
        let bucket_available: u32 = kani::any();
        let accepted: u32 = kani::any();
        let duplicate: u32 = kani::any();
        let rejected_quota: u32 = kani::any();
        let rejected_rate_limit: u32 = kani::any();
        let rejected_invalid_key: u32 = kani::any();
        let kind_tag: u8 = kani::any();

        let candidate = match kind_tag % 3 {
            0 => CandidateKind::InvalidKey,
            1 => CandidateKind::DuplicateKey,
            _ => CandidateKind::UniqueKey,
        };
        let state = HarvesterStepState {
            quota,
            bucket_capacity,
            bucket_available,
            accounting: HarvesterAccounting {
                accepted,
                duplicate,
                rejected_quota,
                rejected_rate_limit,
                rejected_invalid_key,
            },
        };

        let eff_quota = clamp_batch_quota_pure(quota);
        let eff_cap = clamp_bucket_capacity_pure(bucket_capacity);
        let eff_avail = if bucket_available > eff_cap {
            eff_cap
        } else {
            bucket_available
        };

        match try_step_harvester_pure(state, candidate) {
            Ok((next, disp)) => {
                assert_eq!(next.quota, eff_quota);
                assert_eq!(next.bucket_capacity, eff_cap);
                assert!(next.bucket_available <= eff_cap);
                assert_eq!(
                    next.accounting.total_processed(),
                    state.accounting.total_processed() + 1
                );

                match candidate {
                    CandidateKind::InvalidKey => {
                        assert_eq!(disp, HarvesterDisposition::RejectedInvalidKey);
                        assert_eq!(next.bucket_available, eff_avail);
                    }
                    CandidateKind::DuplicateKey => {
                        assert_eq!(disp, HarvesterDisposition::Duplicate);
                        assert_eq!(next.bucket_available, eff_avail);
                    }
                    CandidateKind::UniqueKey if accepted >= eff_quota => {
                        assert_eq!(disp, HarvesterDisposition::RejectedQuota);
                        assert_eq!(next.bucket_available, eff_avail);
                    }
                    CandidateKind::UniqueKey if eff_avail == 0 => {
                        assert_eq!(disp, HarvesterDisposition::RejectedRateLimit);
                        assert_eq!(next.bucket_available, 0);
                    }
                    CandidateKind::UniqueKey => {
                        assert_eq!(disp, HarvesterDisposition::Accepted);
                        assert!(next.accounting.accepted <= eff_quota);
                        assert_eq!(next.bucket_available + 1, eff_avail);
                    }
                }
            }
            Err(HarvesterBoundsError::CounterOverflow) => match candidate {
                CandidateKind::InvalidKey => assert_eq!(rejected_invalid_key, u32::MAX),
                CandidateKind::DuplicateKey => assert_eq!(duplicate, u32::MAX),
                CandidateKind::UniqueKey if accepted >= eff_quota => {
                    assert_eq!(rejected_quota, u32::MAX);
                }
                CandidateKind::UniqueKey if eff_avail == 0 => {
                    assert_eq!(rejected_rate_limit, u32::MAX);
                }
                CandidateKind::UniqueKey => assert_eq!(accepted, u32::MAX),
            },
        }
    }
}
