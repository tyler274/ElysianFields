#![forbid(unsafe_code)]
//! Pure-integer massive token-swarm compaction: `65_536`-token bucket folding
//! with exact conservation, disjoint ping-pong read/write bank slot bounds,
//! and overflow-safe workgroup dispatch sizing.
//!
//! Zero-Bevy, zero-float, `wasm32`-clean, pure ASCII. Reuses
//! `crate::indirect::{WORKGROUP_SIZE_1D, ceil_div_checked}` and
//! `crate::pingpong::BankSelector`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::indirect::{WORKGROUP_SIZE_1D, ceil_div_checked};
use crate::pingpong::BankSelector;

/// Hard maximum token count allowed in a single folded bucket (`65_536`).
pub const MAX_TOKENS_PER_BUCKET: u32 = 65_536;

/// Maximum logical buckets permitted in a single compaction batch.
pub const MAX_COMPACTION_BUCKETS: usize = 256;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const MASSIVE_SWARM_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by massive token-swarm compaction checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum MassiveSwarmError {
    /// Fold or creation would exceed `MAX_TOKENS_PER_BUCKET`.
    #[error("token bucket overflow: attempted {attempted}, cap {cap}")]
    BucketOverflow { attempted: u64, cap: u32 },
    /// Unfold or batch removal requested zero or more tokens than present.
    #[error("invalid token split/remove count {requested} for bucket with {available} tokens")]
    InvalidTokenCount { requested: u32, available: u32 },
    /// Ping-pong read and write slots overlapped or exceeded bank bounds.
    #[error("ping-pong read/write slots are not disjoint or have zero capacity")]
    OverlappingPingPongSlots,
    /// Compaction step violated exact conservation (`live_out + reclaimed != live_in`).
    #[error(
        "compaction conservation failed: live_in={live_in} != live_out={live_out} + reclaimed={reclaimed}"
    )]
    ConservationMismatch {
        live_in: u32,
        live_out: u32,
        reclaimed: u32,
    },
    /// Compaction count exceeded slot capacity.
    #[error("compaction count {count} exceeds slot capacity {capacity}")]
    SlotCapacityExceeded { count: u32, capacity: u32 },
    /// Dispatch workgroup size was zero.
    #[error("compute workgroup size must be non-zero")]
    ZeroWorkgroupSize,
    /// Compaction batch exceeded `MAX_COMPACTION_BUCKETS`.
    #[error("compaction batch size {count} exceeds max {max}")]
    TooManyBuckets { count: usize, max: usize },
}

/// Pure-integer folded token bucket capped at `MAX_TOKENS_PER_BUCKET`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompactTokenBucket {
    pub bucket_id: u32,
    pub count: u32,
}

impl CompactTokenBucket {
    /// Creates a new token bucket iff `count <= MAX_TOKENS_PER_BUCKET`.
    pub fn new(bucket_id: u32, count: u32) -> Result<Self, MassiveSwarmError> {
        if count > MAX_TOKENS_PER_BUCKET {
            return Err(MassiveSwarmError::BucketOverflow {
                attempted: u64::from(count),
                cap: MAX_TOKENS_PER_BUCKET,
            });
        }
        Ok(Self { bucket_id, count })
    }
}

/// Folds all tokens from `src` into `dst` with exact conservation and cap check.
pub fn fold_token_buckets(
    dst: &mut CompactTokenBucket,
    src: &mut CompactTokenBucket,
) -> Result<u32, MassiveSwarmError> {
    let combined = u64::from(dst.count) + u64::from(src.count);
    if combined > u64::from(MAX_TOKENS_PER_BUCKET) {
        return Err(MassiveSwarmError::BucketOverflow {
            attempted: combined,
            cap: MAX_TOKENS_PER_BUCKET,
        });
    }
    let moved = src.count;
    dst.count = combined as u32;
    src.count = 0;
    Ok(moved)
}

/// Splits exactly `split_count` tokens out of `src` into a new bucket.
pub fn unfold_token_bucket(
    src: &mut CompactTokenBucket,
    split_count: u32,
    new_bucket_id: u32,
) -> Result<CompactTokenBucket, MassiveSwarmError> {
    if split_count == 0 || split_count > src.count {
        return Err(MassiveSwarmError::InvalidTokenCount {
            requested: split_count,
            available: src.count,
        });
    }
    src.count -= split_count;
    Ok(CompactTokenBucket {
        bucket_id: new_bucket_id,
        count: split_count,
    })
}

/// Removes exactly `remove_count` tokens from `bucket`, returning remaining count.
pub fn batch_remove_from_bucket(
    bucket: &mut CompactTokenBucket,
    remove_count: u32,
) -> Result<u32, MassiveSwarmError> {
    if remove_count > bucket.count {
        return Err(MassiveSwarmError::InvalidTokenCount {
            requested: remove_count,
            available: bucket.count,
        });
    }
    bucket.count -= remove_count;
    Ok(bucket.count)
}

/// Descriptor for a ping-pong compaction pass's read and write buffer ranges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PingPongSlotPair {
    pub read_bank: u8,
    pub write_bank: u8,
    pub read_offset: u32,
    pub write_offset: u32,
    pub slot_capacity: u32,
}

/// Returns `true` iff read and write ping-pong ranges are valid and strictly disjoint.
#[must_use]
pub const fn are_ping_pong_slots_disjoint(pair: &PingPongSlotPair) -> bool {
    if pair.slot_capacity == 0 || pair.read_bank > 1 || pair.write_bank > 1 {
        return false;
    }
    if pair.read_bank != pair.write_bank {
        return true;
    }
    let r_start = pair.read_offset as u64;
    let r_end = r_start + pair.slot_capacity as u64;
    let w_start = pair.write_offset as u64;
    let w_end = w_start + pair.slot_capacity as u64;
    r_end <= w_start || w_end <= r_start
}

/// Returns the complementary `(read, write)` bank pair for safe double-buffering.
#[must_use]
pub const fn ping_pong_swap(read_bank: BankSelector) -> (BankSelector, BankSelector) {
    match read_bank {
        BankSelector::BankA => (BankSelector::BankA, BankSelector::BankB),
        BankSelector::BankB => (BankSelector::BankB, BankSelector::BankA),
    }
}

/// Validates disjointness, slot capacity bounds, and exact entity conservation
/// for a single ping-pong compaction pass.
pub fn validate_ping_pong_compaction_step(
    pair: &PingPongSlotPair,
    live_in: u32,
    live_out: u32,
    reclaimed: u32,
) -> Result<(), MassiveSwarmError> {
    if !are_ping_pong_slots_disjoint(pair) {
        return Err(MassiveSwarmError::OverlappingPingPongSlots);
    }
    if live_in > pair.slot_capacity {
        return Err(MassiveSwarmError::SlotCapacityExceeded {
            count: live_in,
            capacity: pair.slot_capacity,
        });
    }
    if live_out > pair.slot_capacity {
        return Err(MassiveSwarmError::SlotCapacityExceeded {
            count: live_out,
            capacity: pair.slot_capacity,
        });
    }
    let sum = u64::from(live_out) + u64::from(reclaimed);
    if sum != u64::from(live_in) {
        return Err(MassiveSwarmError::ConservationMismatch {
            live_in,
            live_out,
            reclaimed,
        });
    }
    Ok(())
}

/// Overflow-safe `ceil_div(element_count, workgroup_size)` reusing `crate::indirect::ceil_div_checked`.
#[must_use]
pub const fn overflow_safe_dispatch_groups(element_count: u32, workgroup_size: u32) -> Option<u32> {
    ceil_div_checked(element_count, workgroup_size)
}

/// Validated 1D compute dispatch plan covering all tokens without overflow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MassiveDispatchPlan {
    pub total_tokens: u32,
    pub workgroup_size: u32,
    pub groups_x: u32,
    pub total_invocations: u64,
    pub skip_zero_work: bool,
}

/// Computes an overflow-safe 1D dispatch plan using `workgroup_size` (or default `64`).
pub fn plan_massive_swarm_dispatch(
    total_tokens: u32,
    workgroup_size: u32,
) -> Result<MassiveDispatchPlan, MassiveSwarmError> {
    let wg = if workgroup_size == 0 {
        return Err(MassiveSwarmError::ZeroWorkgroupSize);
    } else {
        workgroup_size
    };
    let groups_x = overflow_safe_dispatch_groups(total_tokens, wg)
        .ok_or(MassiveSwarmError::ZeroWorkgroupSize)?;
    let total_invocations = u64::from(groups_x) * u64::from(wg);
    Ok(MassiveDispatchPlan {
        total_tokens,
        workgroup_size: wg,
        groups_x,
        total_invocations,
        skip_zero_work: total_tokens == 0,
    })
}

/// Sums total tokens across a bounded compaction batch and emits its default
/// 1D dispatch plan (`WORKGROUP_SIZE_1D = 64`).
pub fn plan_bucket_batch_dispatch(
    buckets: &[CompactTokenBucket],
) -> Result<(u64, MassiveDispatchPlan), MassiveSwarmError> {
    if buckets.len() > MAX_COMPACTION_BUCKETS {
        return Err(MassiveSwarmError::TooManyBuckets {
            count: buckets.len(),
            max: MAX_COMPACTION_BUCKETS,
        });
    }
    let mut total: u64 = 0;
    for b in buckets {
        if b.count > MAX_TOKENS_PER_BUCKET {
            return Err(MassiveSwarmError::BucketOverflow {
                attempted: u64::from(b.count),
                cap: MAX_TOKENS_PER_BUCKET,
            });
        }
        total += u64::from(b.count);
    }
    let capped_u32 = if total > u64::from(u32::MAX) {
        return Err(MassiveSwarmError::BucketOverflow {
            attempted: total,
            cap: u32::MAX,
        });
    } else {
        total as u32
    };
    let plan = plan_massive_swarm_dispatch(capped_u32, WORKGROUP_SIZE_1D)?;
    Ok((total, plan))
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn proof_token_bucket_fold_and_unfold_conserve_exact() {
        let dst_init: u32 = kani::any();
        let src_init: u32 = kani::any();
        let split: u32 = kani::any();

        let mut dst = CompactTokenBucket {
            bucket_id: 1,
            count: dst_init,
        };
        let mut src = CompactTokenBucket {
            bucket_id: 2,
            count: src_init,
        };
        let combined = u64::from(dst_init) + u64::from(src_init);
        let fold_res = fold_token_buckets(&mut dst, &mut src);
        if combined <= u64::from(MAX_TOKENS_PER_BUCKET) {
            assert!(fold_res == Ok(src_init));
            assert!(u64::from(dst.count) + u64::from(src.count) == combined);
            assert!(src.count == 0);
        } else {
            assert!(fold_res.is_err());
            assert!(dst.count == dst_init && src.count == src_init);
        }

        let mut source = CompactTokenBucket {
            bucket_id: 3,
            count: src_init,
        };
        let unfold_res = unfold_token_bucket(&mut source, split, 4);
        if split > 0 && split <= src_init {
            assert!(unfold_res.is_ok());
            if let Ok(new_b) = unfold_res {
                assert!(u64::from(source.count) + u64::from(new_b.count) == u64::from(src_init));
            }
        } else {
            assert!(unfold_res.is_err());
            assert!(source.count == src_init);
        }
    }

    #[kani::proof]
    fn proof_dispatch_ceil_div_covers_all_elements_without_overflow() {
        let elements: u32 = kani::any();
        let wg: u32 = kani::any();
        let res = overflow_safe_dispatch_groups(elements, wg);
        if wg == 0 {
            assert!(res.is_none());
        } else {
            assert!(res.is_some());
            if let Some(groups) = res {
                let covered = u64::from(groups) * u64::from(wg);
                assert!(covered >= u64::from(elements));
                assert!(covered < u64::from(elements) + u64::from(wg));
            }
        }
    }
}
