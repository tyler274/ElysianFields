//! Bounded token-stack grouping, visible stack capping, overflow badge clamping,
//! and exact multiplicity conservation (`sum(visible) + overflow == input_total`).
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::hash_digest;
use crate::hitbox::MIN_SWARM_CLUSTER_THRESHOLD;

/// Default maximum number of distinct token stacks displayed directly before overflow grouping.
pub const MAX_VISIBLE_TOKEN_STACKS: usize = 16;

/// Default numeric badge ceiling shown on a single token stack (`999+` beyond this value).
pub const MAX_DISPLAY_BADGE_MULTIPLICITY: u32 = 999;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const TOKEN_STACK_GROUP_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by bounded token-stack grouping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenGroupingError {
    #[error("max_visible_stacks must be at least 1 (got {max_visible})")]
    InvalidMaxVisibleStacks { max_visible: usize },
}

/// Splits a total count into `(visible, overflow)` preserving `visible + overflow == total`
/// and `visible <= max_visible`.
#[must_use]
pub const fn split_visible_and_overflow_pure(total_count: u64, max_visible: u64) -> (u64, u64) {
    if total_count <= max_visible {
        (total_count, 0)
    } else {
        (max_visible, total_count - max_visible)
    }
}

/// Clamps a stack multiplicity onto a numeric display badge ceiling while reporting
/// exact excess count (`u64::from(badge) + excess == count`).
#[must_use]
pub const fn clamp_badge_display_pure(count: u64, max_display: u32) -> (u32, u64) {
    let cap = max_display as u64;
    if count <= cap {
        (count as u32, 0)
    } else {
        (max_display, count - cap)
    }
}

/// Verifies exact conservation with overflow-checked addition (`visible + overflow == input_total`).
#[must_use]
pub const fn check_stack_conservation_pure(
    visible_sum: u64,
    overflow_sum: u64,
    input_total: u64,
) -> bool {
    match visible_sum.checked_add(overflow_sum) {
        Some(total) => total == input_total,
        None => false,
    }
}

/// Input token-stack record supplied to [`group_token_stacks_bounded`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenStackInput {
    pub stack_key: String,
    pub power: i32,
    pub toughness: i32,
    pub tapped: bool,
    pub count: u32,
}

/// Grouped token-stack output carrying exact multiplicity and clamped display badge count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupedTokenStack {
    pub stack_key: String,
    pub power: i32,
    pub toughness: i32,
    pub tapped: bool,
    pub total_count: u64,
    pub badge_display_count: u32,
    pub badge_excess_count: u64,
    pub badge_capped: bool,
}

/// Deterministic token-stack grouping plan with overflow accounting and conservation proof flag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenGroupingPlan {
    pub visible_stacks: Vec<GroupedTokenStack>,
    pub overflow_group_count: usize,
    pub overflow_token_count: u64,
    pub total_group_count: usize,
    pub total_input_tokens: u64,
    pub conservation_verified: bool,
    pub swarm_compression_active: bool,
    pub digest: u64,
}

/// Groups token inputs by `(stack_key, power, toughness, tapped)` deterministically,
/// keeping at most `max_visible_stacks` visible and rolling any remainder into overflow
/// totals with zero dropped tokens.
pub fn group_token_stacks_bounded(
    inputs: &[TokenStackInput],
    max_visible_stacks: usize,
) -> Result<TokenGroupingPlan, TokenGroupingError> {
    if max_visible_stacks == 0 {
        return Err(TokenGroupingError::InvalidMaxVisibleStacks {
            max_visible: max_visible_stacks,
        });
    }

    let mut grouped: BTreeMap<(&str, i32, i32, bool), u64> = BTreeMap::new();
    let mut total_input_tokens: u64 = 0;

    for item in inputs {
        if item.count == 0 {
            continue;
        }
        let add = u64::from(item.count);
        total_input_tokens = total_input_tokens.saturating_add(add);
        let key = (
            item.stack_key.as_str(),
            item.power,
            item.toughness,
            item.tapped,
        );
        let entry = grouped.entry(key).or_insert(0);
        *entry = entry.saturating_add(add);
    }

    let mut all_groups: Vec<GroupedTokenStack> = grouped
        .into_iter()
        .map(|((stack_key, power, toughness, tapped), total_count)| {
            let (badge_display_count, badge_excess_count) =
                clamp_badge_display_pure(total_count, MAX_DISPLAY_BADGE_MULTIPLICITY);
            GroupedTokenStack {
                stack_key: stack_key.to_owned(),
                power,
                toughness,
                tapped,
                total_count,
                badge_display_count,
                badge_excess_count,
                badge_capped: badge_excess_count > 0,
            }
        })
        .collect();

    // Prioritize highest-multiplicity stacks first, with deterministic lexicographic tie-breaks.
    all_groups.sort_by(|a, b| {
        b.total_count
            .cmp(&a.total_count)
            .then_with(|| a.stack_key.cmp(&b.stack_key))
            .then_with(|| a.power.cmp(&b.power))
            .then_with(|| a.toughness.cmp(&b.toughness))
            .then_with(|| a.tapped.cmp(&b.tapped))
    });

    let total_group_count = all_groups.len();
    let (visible_len_u64, overflow_len_u64) =
        split_visible_and_overflow_pure(total_group_count as u64, max_visible_stacks as u64);
    let visible_len = visible_len_u64 as usize;
    let overflow_group_count = overflow_len_u64 as usize;

    let overflow_slice = all_groups.split_off(visible_len);
    let visible_stacks = all_groups;

    let visible_sum: u64 = visible_stacks
        .iter()
        .map(|g| g.total_count)
        .fold(0_u64, u64::saturating_add);
    let overflow_token_count: u64 = overflow_slice
        .iter()
        .map(|g| g.total_count)
        .fold(0_u64, u64::saturating_add);
    let conservation_verified =
        check_stack_conservation_pure(visible_sum, overflow_token_count, total_input_tokens);
    let swarm_compression_active = total_input_tokens >= MIN_SWARM_CLUSTER_THRESHOLD as u64;

    let mut digest_parts = Vec::with_capacity(visible_stacks.len() + 4);
    digest_parts.push("token-stack-grouping-v1".to_owned());
    digest_parts.push(total_group_count.to_string());
    digest_parts.push(overflow_group_count.to_string());
    digest_parts.push(overflow_token_count.to_string());
    for g in &visible_stacks {
        digest_parts.push(format!(
            "{}:{}/{}:{}:{}",
            g.stack_key, g.power, g.toughness, g.tapped, g.total_count
        ));
    }
    let digest = hash_digest(&digest_parts);

    Ok(TokenGroupingPlan {
        visible_stacks,
        overflow_group_count,
        overflow_token_count,
        total_group_count,
        total_input_tokens,
        conservation_verified,
        swarm_compression_active,
        digest,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that visible/overflow splitting and badge clamping
    /// preserve exact totals without overflow or dropped tokens.
    #[kani::proof]
    fn proof_visible_overflow_split_and_badge_conserved() {
        let total: u64 = kani::any();
        let max_vis: u64 = kani::any();
        let (vis, ovf) = split_visible_and_overflow_pure(total, max_vis);
        assert!(vis <= max_vis);
        assert!(vis.checked_add(ovf) == Some(total));

        let max_badge: u32 = kani::any();
        let (badge, excess) = clamp_badge_display_pure(total, max_badge);
        assert!(badge <= max_badge);
        assert!((badge as u64).checked_add(excess) == Some(total));
    }

    /// Proves unconditionally that `check_stack_conservation_pure` holds if and only if
    /// `visible_sum + overflow_sum` equals `input_total` without `u64` wraparound.
    #[kani::proof]
    fn proof_group_sum_conservation_no_dropped_tokens() {
        let visible_sum: u64 = kani::any();
        let overflow_sum: u64 = kani::any();
        let input_total: u64 = kani::any();
        let ok = check_stack_conservation_pure(visible_sum, overflow_sum, input_total);
        let expected = visible_sum.checked_add(overflow_sum) == Some(input_total);
        assert!(ok == expected);
    }
}
