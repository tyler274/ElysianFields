#![forbid(unsafe_code)]
//! Pure-integer MTG Arena auto-pass priority decision guard and bounded
//! large-game token stack batching/conservation ledger for thousands of
//! identical tokens.
//!
//! Pure-Rust, zero floats, deterministic, `serde`-serializable, and `wasm32`-clean.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum distinct token archetype buckets tracked per board ledger.
pub const MAX_DISTINCT_TOKEN_BUCKETS: usize = 64;
/// Maximum identical tokens permitted inside one batched bucket.
pub const MAX_TOKENS_PER_BUCKET: u64 = 100_000;
/// Maximum total tokens permitted across all buckets in one ledger.
pub const MAX_TOTAL_TOKENS: u64 = 1_000_000;

/// Deterministic decision returned by [`decide_autopass_priority`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoPassVerdict {
    /// Safe to auto-pass priority immediately.
    AutoPass,
    /// Player disabled auto-pass; hold priority for manual confirmation.
    HoldDisabled,
    /// Querying seat is not the active priority holder; never pass on an opponent's behalf.
    HoldNotPriorityHolder,
    /// Priority holder has at least one legal action; hold priority for player choice.
    HoldHasLegalActions,
}

impl AutoPassVerdict {
    /// Returns `true` strictly when priority should auto-pass.
    #[must_use]
    pub const fn should_pass(self) -> bool {
        matches!(self, Self::AutoPass)
    }
}

/// Pure MTG Arena auto-pass priority decision shared with Kani proofs.
///
/// Returns [`AutoPassVerdict::AutoPass`] strictly when:
/// - `auto_pass_enabled == true`
/// - `querying_seat == priority_seat`
/// - `legal_action_count == 0`
///
/// Never passes for an opponent or when any legal action exists.
#[must_use]
pub const fn decide_autopass_priority(
    priority_seat: u8,
    querying_seat: u8,
    auto_pass_enabled: bool,
    legal_action_count: u32,
) -> AutoPassVerdict {
    if !auto_pass_enabled {
        return AutoPassVerdict::HoldDisabled;
    }
    if querying_seat != priority_seat {
        return AutoPassVerdict::HoldNotPriorityHolder;
    }
    if legal_action_count > 0 {
        return AutoPassVerdict::HoldHasLegalActions;
    }
    AutoPassVerdict::AutoPass
}

/// Errors emitted by [`TokenStackLedger`] capacity and conservation checks.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TokenScaleError {
    /// Adding a new token archetype would exceed `MAX_DISTINCT_TOKEN_BUCKETS`.
    #[error("distinct token bucket cap exceeded ({active}/{max})")]
    DistinctBucketCapExceeded {
        /// Current bucket count.
        active: usize,
        /// Hard distinct bucket cap.
        max: usize,
    },
    /// Operation would push a single bucket past `MAX_TOKENS_PER_BUCKET`.
    #[error("token bucket {bucket_id} cap exceeded (attempted={attempted}, max={max})")]
    BucketTokenCapExceeded {
        /// Target bucket identifier.
        bucket_id: u64,
        /// Resulting token count attempted.
        attempted: u128,
        /// Hard per-bucket ceiling.
        max: u64,
    },
    /// Operation would push total ledger tokens past `MAX_TOTAL_TOKENS`.
    #[error("total token cap exceeded (attempted={attempted}, max={max})")]
    TotalTokenCapExceeded {
        /// Resulting total token count attempted.
        attempted: u128,
        /// Hard global token ceiling.
        max: u64,
    },
    /// Referenced source token bucket does not exist.
    #[error("unknown token bucket {bucket_id}")]
    UnknownBucket {
        /// Missing bucket identifier.
        bucket_id: u64,
    },
    /// Split requested more tokens than exist in the source bucket.
    #[error(
        "insufficient tokens in bucket {bucket_id}: available={available}, requested={requested}"
    )]
    InsufficientTokens {
        /// Source bucket identifier.
        bucket_id: u64,
        /// Tokens currently held.
        available: u64,
        /// Tokens requested to move.
        requested: u64,
    },
}

/// Pure conserving split/merge helper shared with Kani proofs.
///
/// Moves `move_count` tokens from `source_count` into `dest_count`, failing closed
/// (`None`) if inputs exceed `max_per_bucket`, `move_count > source_count`, or the
/// destination would exceed `max_per_bucket`.
#[must_use]
pub const fn split_token_count_pure(
    source_count: u64,
    dest_count: u64,
    move_count: u64,
    max_per_bucket: u64,
) -> Option<(u64, u64)> {
    if source_count > max_per_bucket || dest_count > max_per_bucket {
        return None;
    }
    if move_count > source_count {
        return None;
    }
    let Some(next_dest) = dest_count.checked_add(move_count) else {
        return None;
    };
    if next_dest > max_per_bucket {
        return None;
    }
    Some((source_count - move_count, next_dest))
}

/// Pure conserving token destruction helper shared with Kani proofs.
///
/// Returns `(remaining, destroyed)` strictly satisfying `remaining + destroyed == available`.
#[must_use]
pub const fn destroy_token_count_pure(available: u64, destroy_count: u64) -> (u64, u64) {
    let removed = if destroy_count < available {
        destroy_count
    } else {
        available
    };
    (available - removed, removed)
}

/// Deterministic batched ledger keeping large identical token swarms bounded and
/// strictly conserving token counts across split, merge, and destroy operations.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TokenStackLedger {
    buckets: BTreeMap<u64, u64>,
    total_tokens: u64,
}

impl TokenStackLedger {
    /// Creates an empty token stack ledger.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            buckets: BTreeMap::new(),
            total_tokens: 0,
        }
    }

    /// Number of active non-empty token archetype buckets.
    #[must_use]
    pub fn bucket_count(&self) -> usize {
        self.buckets.len()
    }

    /// Exact total number of live tokens across all buckets.
    #[must_use]
    pub const fn total_tokens(&self) -> u64 {
        self.total_tokens
    }

    /// Token count currently held in `bucket_id` (`0` if absent).
    #[must_use]
    pub fn bucket_tokens(&self, bucket_id: u64) -> u64 {
        self.buckets.get(&bucket_id).copied().unwrap_or(0)
    }

    /// Adds `count` identical tokens into `bucket_id`, rejecting bucket and total caps.
    pub fn spawn_tokens(&mut self, bucket_id: u64, count: u64) -> Result<u64, TokenScaleError> {
        if count == 0 {
            return Ok(self.bucket_tokens(bucket_id));
        }
        let existing = self.bucket_tokens(bucket_id);
        if existing == 0 && self.buckets.len() >= MAX_DISTINCT_TOKEN_BUCKETS {
            return Err(TokenScaleError::DistinctBucketCapExceeded {
                active: self.buckets.len(),
                max: MAX_DISTINCT_TOKEN_BUCKETS,
            });
        }
        let next_bucket = u128::from(existing) + u128::from(count);
        if next_bucket > u128::from(MAX_TOKENS_PER_BUCKET) {
            return Err(TokenScaleError::BucketTokenCapExceeded {
                bucket_id,
                attempted: next_bucket,
                max: MAX_TOKENS_PER_BUCKET,
            });
        }
        let next_total = u128::from(self.total_tokens) + u128::from(count);
        if next_total > u128::from(MAX_TOTAL_TOKENS) {
            return Err(TokenScaleError::TotalTokenCapExceeded {
                attempted: next_total,
                max: MAX_TOTAL_TOKENS,
            });
        }
        let stored = next_bucket as u64;
        let _prev = self.buckets.insert(bucket_id, stored);
        self.total_tokens = next_total as u64;
        Ok(stored)
    }

    /// Moves `move_count` tokens from `source_id` into `dest_id` with exact conservation.
    pub fn split_bucket(
        &mut self,
        source_id: u64,
        dest_id: u64,
        move_count: u64,
    ) -> Result<(), TokenScaleError> {
        let Some(&src_count) = self.buckets.get(&source_id) else {
            return Err(TokenScaleError::UnknownBucket {
                bucket_id: source_id,
            });
        };
        if source_id == dest_id || move_count == 0 {
            if move_count > src_count {
                return Err(TokenScaleError::InsufficientTokens {
                    bucket_id: source_id,
                    available: src_count,
                    requested: move_count,
                });
            }
            return Ok(());
        }
        if move_count > src_count {
            return Err(TokenScaleError::InsufficientTokens {
                bucket_id: source_id,
                available: src_count,
                requested: move_count,
            });
        }
        let dst_count = self.bucket_tokens(dest_id);
        let creates_new_bucket = dst_count == 0;
        let empties_source = move_count == src_count;
        if creates_new_bucket && !empties_source && self.buckets.len() >= MAX_DISTINCT_TOKEN_BUCKETS
        {
            return Err(TokenScaleError::DistinctBucketCapExceeded {
                active: self.buckets.len(),
                max: MAX_DISTINCT_TOKEN_BUCKETS,
            });
        }
        let Some((next_src, next_dst)) =
            split_token_count_pure(src_count, dst_count, move_count, MAX_TOKENS_PER_BUCKET)
        else {
            return Err(TokenScaleError::BucketTokenCapExceeded {
                bucket_id: dest_id,
                attempted: u128::from(dst_count) + u128::from(move_count),
                max: MAX_TOKENS_PER_BUCKET,
            });
        };

        if next_src == 0 {
            let _removed = self.buckets.remove(&source_id);
        } else {
            let _prev = self.buckets.insert(source_id, next_src);
        }
        let _prev = self.buckets.insert(dest_id, next_dst);
        Ok(())
    }

    /// Merges all tokens from `source_id` into `dest_id` with exact conservation.
    pub fn merge_buckets(&mut self, source_id: u64, dest_id: u64) -> Result<u64, TokenScaleError> {
        let Some(&src_count) = self.buckets.get(&source_id) else {
            return Err(TokenScaleError::UnknownBucket {
                bucket_id: source_id,
            });
        };
        self.split_bucket(source_id, dest_id, src_count)?;
        Ok(self.bucket_tokens(dest_id))
    }

    /// Destroys up to `requested` tokens from `bucket_id`, returning exact count destroyed.
    pub fn destroy_tokens(
        &mut self,
        bucket_id: u64,
        requested: u64,
    ) -> Result<u64, TokenScaleError> {
        let Some(&available) = self.buckets.get(&bucket_id) else {
            return Err(TokenScaleError::UnknownBucket { bucket_id });
        };
        let (remaining, destroyed) = destroy_token_count_pure(available, requested);
        if remaining == 0 {
            let _removed = self.buckets.remove(&bucket_id);
        } else {
            let _prev = self.buckets.insert(bucket_id, remaining);
        }
        self.total_tokens = self.total_tokens.saturating_sub(destroyed);
        Ok(destroyed)
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves auto-pass triggers strictly iff `auto_pass_enabled`,
    /// `querying_seat == priority_seat`, and `legal_action_count == 0`.
    /// Unconditional proof (zero escapes).
    #[kani::proof]
    fn prove_autopass_only_zero_actions_for_holder() {
        let priority_seat: u8 = kani::any();
        let querying_seat: u8 = kani::any();
        let auto_pass_enabled: bool = kani::any();
        let legal_action_count: u32 = kani::any();

        let verdict = decide_autopass_priority(
            priority_seat,
            querying_seat,
            auto_pass_enabled,
            legal_action_count,
        );
        let expected_pass =
            auto_pass_enabled && querying_seat == priority_seat && legal_action_count == 0;
        assert!(verdict.should_pass() == expected_pass);
    }

    /// Proves token split/merge strictly conserves token count within `max_per_bucket`
    /// and token destruction strictly satisfies `remaining + destroyed == available`.
    /// Unconditional proof (zero escapes).
    #[kani::proof]
    fn prove_token_split_and_destroy_conserve_exact() {
        let source_count: u64 = kani::any();
        let dest_count: u64 = kani::any();
        let move_count: u64 = kani::any();
        let max_per_bucket: u64 = kani::any();
        let destroy_count: u64 = kani::any();

        if let Some((next_src, next_dst)) =
            split_token_count_pure(source_count, dest_count, move_count, max_per_bucket)
        {
            assert!(next_src <= max_per_bucket);
            assert!(next_dst <= max_per_bucket);
            assert!(
                u128::from(next_src) + u128::from(next_dst)
                    == u128::from(source_count) + u128::from(dest_count)
            );
        }

        let (remaining, destroyed) = destroy_token_count_pure(source_count, destroy_count);
        assert!(remaining <= source_count);
        assert!(destroyed <= destroy_count);
        assert!(remaining + destroyed == source_count);
    }
}
