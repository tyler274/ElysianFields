//! Pure-integer visual-clarity rules for crowded 4-player Commander boards:
//! 1. Token-stack collapse (`>= 10` identical tokens collapse into one badged
//!    stack preserving exact total count).
//! 2. Non-overlapping 4-seat targeting arrow lane assignment
//!    (`0..MAX_ARROW_LANES`, strictly disjoint across distinct seats).
//! 3. Stack overflow folding (`>= 8` stack items fold middle entries while
//!    keeping the bottom origin and top resolving items visible).
//!
//! Pure-Rust, zero-Bevy default features, pure integer, `#![forbid(unsafe_code)]`,
//! `wasm32`-clean, zero floats, zero unordered maps/time/PRNG, pure ASCII.
//! Reuses `crate::clustering::format_count_badge`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::clustering::format_count_badge;

/// Minimum identical token count that collapses into one badged stack.
pub const TOKEN_COLLAPSE_THRESHOLD: u32 = 10;
/// Exact Commander seat count for disjoint arrow-lane partitioning.
pub const COMMANDER_SEAT_COUNT: u8 = 4;
/// Dedicated arrow lanes reserved per seat before wrapping within that seat.
pub const ARROW_LANES_PER_SEAT: u8 = 4;
/// Total arrow lanes (`4 * 4 = 16`, indices `0..16`).
pub const MAX_ARROW_LANES: u8 = COMMANDER_SEAT_COUNT * ARROW_LANES_PER_SEAT;
/// Stack depth threshold at which middle entries fold into a summary pill.
pub const STACK_FOLD_THRESHOLD: usize = 8;
/// Number of bottom origin entries preserved when folding a deep stack.
pub const STACK_VISIBLE_BOTTOM_ITEMS: usize = 1;
/// Number of top resolving entries preserved when folding a deep stack.
pub const STACK_VISIBLE_TOP_ITEMS: usize = 3;
/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const COMPLEX_BOARD_CLARITY_KANI_HARNESS_COUNT: usize = 2;

/// Pure-integer outcome of collapsing one identical-token group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenCollapseOutcome {
    pub total_tokens: u32,
    pub visual_slots: u32,
    pub collapsed: bool,
}

/// Evaluates whether a token count collapses to a single badged slot (`>= 10`).
#[must_use]
pub const fn collapse_token_count_pure(count: u32) -> TokenCollapseOutcome {
    if count >= TOKEN_COLLAPSE_THRESHOLD {
        TokenCollapseOutcome {
            total_tokens: count,
            visual_slots: 1,
            collapsed: true,
        }
    } else {
        TokenCollapseOutcome {
            total_tokens: count,
            visual_slots: count,
            collapsed: false,
        }
    }
}

/// Input token group entry for deterministic collapsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenGroupInput {
    pub group_id: u32,
    pub count: u32,
}

/// Output badged token group preserving exact token count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollapsedTokenGroup {
    pub group_id: u32,
    pub total_tokens: u32,
    pub visual_slots: u32,
    pub collapsed: bool,
    pub badge_label: String,
}

/// Merges duplicate `group_id` entries deterministically and collapses any
/// group with `>= TOKEN_COLLAPSE_THRESHOLD` tokens into one badged stack.
#[must_use]
pub fn collapse_token_groups(groups: &[TokenGroupInput]) -> Vec<CollapsedTokenGroup> {
    let mut totals: BTreeMap<u32, u32> = BTreeMap::new();
    for entry in groups {
        if entry.count == 0 {
            continue;
        }
        let slot = totals.entry(entry.group_id).or_insert(0);
        *slot = slot.saturating_add(entry.count);
    }

    totals
        .into_iter()
        .map(|(group_id, total_tokens)| {
            let outcome = collapse_token_count_pure(total_tokens);
            CollapsedTokenGroup {
                group_id,
                total_tokens: outcome.total_tokens,
                visual_slots: outcome.visual_slots,
                collapsed: outcome.collapsed,
                badge_label: format_count_badge(u64::from(total_tokens)),
            }
        })
        .collect()
}

/// Targeting arrow request between Commander seats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetingArrowSpec {
    pub arrow_id: u32,
    pub source_seat: u8,
    pub target_seat: u8,
}

/// Deterministically assigned arrow lane guaranteeing cross-seat disjointness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssignedArrowLane {
    pub arrow_id: u32,
    pub source_seat: u8,
    pub target_seat: u8,
    pub lane_index: u8,
    pub wrapped: bool,
}

/// Computes a deterministic lane index in `0..MAX_ARROW_LANES` partitioned by seat.
///
/// Any two distinct seats modulo `COMMANDER_SEAT_COUNT` receive strictly disjoint lanes.
#[must_use]
pub const fn assign_seat_arrow_lane_pure(source_seat: u8, ordinal_for_seat: u8) -> u8 {
    let seat = source_seat % COMMANDER_SEAT_COUNT;
    let slot = ordinal_for_seat % ARROW_LANES_PER_SEAT;
    seat * ARROW_LANES_PER_SEAT + slot
}

/// Assigns deterministic non-overlapping cross-seat arrow lanes to all targeting arrows.
#[must_use]
pub fn assign_arrow_lanes(arrows: &[TargetingArrowSpec]) -> Vec<AssignedArrowLane> {
    let mut sorted = arrows.to_vec();
    sorted.sort_by_key(|a| {
        (
            a.source_seat % COMMANDER_SEAT_COUNT,
            a.target_seat % COMMANDER_SEAT_COUNT,
            a.arrow_id,
        )
    });

    let mut next_ordinal = [0u8; COMMANDER_SEAT_COUNT as usize];
    let mut assigned = Vec::with_capacity(sorted.len());
    for arrow in sorted {
        let seat = arrow.source_seat % COMMANDER_SEAT_COUNT;
        let ord = next_ordinal[usize::from(seat)];
        next_ordinal[usize::from(seat)] = ord.saturating_add(1);
        let lane_index = assign_seat_arrow_lane_pure(seat, ord);
        assigned.push(AssignedArrowLane {
            arrow_id: arrow.arrow_id,
            source_seat: seat,
            target_seat: arrow.target_seat % COMMANDER_SEAT_COUNT,
            lane_index,
            wrapped: ord >= ARROW_LANES_PER_SEAT,
        });
    }
    assigned
}

/// Verifies that every assigned lane is `< MAX_ARROW_LANES` and no lane is
/// shared between two distinct source seats.
#[must_use]
pub fn verify_cross_seat_lanes_disjoint(assigned: &[AssignedArrowLane]) -> bool {
    let mut lane_owner: [Option<u8>; MAX_ARROW_LANES as usize] = [None; MAX_ARROW_LANES as usize];
    for arrow in assigned {
        if arrow.lane_index >= MAX_ARROW_LANES {
            return false;
        }
        let seat = arrow.source_seat % COMMANDER_SEAT_COUNT;
        let slot = &mut lane_owner[usize::from(arrow.lane_index)];
        match *slot {
            None => *slot = Some(seat),
            Some(owner) if owner == seat => {}
            Some(_) => return false,
        }
    }
    true
}

/// Pure-integer summary of stack overflow folding counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackFoldSummary {
    pub total_items: usize,
    pub folded: bool,
    pub visible_bottom: usize,
    pub hidden_middle: usize,
    pub visible_top: usize,
}

/// Computes exact folding counts keeping top resolving items and bottom origin visible.
#[must_use]
pub const fn compute_stack_fold_summary(total_items: usize) -> StackFoldSummary {
    if total_items < STACK_FOLD_THRESHOLD {
        StackFoldSummary {
            total_items,
            folded: false,
            visible_bottom: total_items,
            hidden_middle: 0,
            visible_top: 0,
        }
    } else {
        let visible_bottom = STACK_VISIBLE_BOTTOM_ITEMS;
        let visible_top = STACK_VISIBLE_TOP_ITEMS;
        let hidden_middle = total_items - visible_bottom - visible_top;
        StackFoldSummary {
            total_items,
            folded: true,
            visible_bottom,
            hidden_middle,
            visible_top,
        }
    }
}

/// Concrete folded view of a LIFO stack ordered bottom (origin) to top (next resolving).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoldedStackView {
    pub total_items: usize,
    pub folded: bool,
    pub bottom_origin_ids: Vec<u32>,
    pub hidden_middle_count: usize,
    pub top_resolving_ids: Vec<u32>,
}

/// Folds middle entries whenever `bottom_to_top_ids.len() >= STACK_FOLD_THRESHOLD`.
#[must_use]
pub fn fold_stack_entries(bottom_to_top_ids: &[u32]) -> FoldedStackView {
    let summary = compute_stack_fold_summary(bottom_to_top_ids.len());
    if !summary.folded {
        return FoldedStackView {
            total_items: summary.total_items,
            folded: false,
            bottom_origin_ids: bottom_to_top_ids.to_vec(),
            hidden_middle_count: 0,
            top_resolving_ids: Vec::new(),
        };
    }

    let bottom_end = summary.visible_bottom;
    let top_start = summary.total_items - summary.visible_top;
    FoldedStackView {
        total_items: summary.total_items,
        folded: true,
        bottom_origin_ids: bottom_to_top_ids[..bottom_end].to_vec(),
        hidden_middle_count: summary.hidden_middle,
        top_resolving_ids: bottom_to_top_ids[top_start..].to_vec(),
    }
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    /// Proves token collapse exact count conservation (`>= 10` -> 1 badged stack)
    /// and strict cross-seat arrow lane disjointness across all symbolic inputs
    /// with zero assumption escapes.
    #[kani::proof]
    fn verify_token_collapse_and_arrow_lane_disjointness() {
        let count: u32 = kani::any();
        let outcome = collapse_token_count_pure(count);
        assert!(outcome.total_tokens == count);
        assert!(outcome.visual_slots <= outcome.total_tokens);
        if count >= TOKEN_COLLAPSE_THRESHOLD {
            assert!(outcome.collapsed);
            assert!(outcome.visual_slots == 1);
        } else {
            assert!(!outcome.collapsed);
            assert!(outcome.visual_slots == count);
        }

        let seat_a: u8 = kani::any();
        let seat_b: u8 = kani::any();
        let ord_a: u8 = kani::any();
        let ord_b: u8 = kani::any();
        let lane_a = assign_seat_arrow_lane_pure(seat_a, ord_a);
        let lane_b = assign_seat_arrow_lane_pure(seat_b, ord_b);
        assert!(lane_a < MAX_ARROW_LANES);
        assert!(lane_b < MAX_ARROW_LANES);
        if (seat_a % COMMANDER_SEAT_COUNT) != (seat_b % COMMANDER_SEAT_COUNT) {
            assert!(lane_a != lane_b);
        }
    }

    /// Proves stack overflow folding conserves exact total item counts and
    /// preserves top resolving + bottom origin anchors whenever depth `>= 8`,
    /// with zero assumption escapes.
    #[kani::proof]
    fn verify_stack_fold_conservation_and_anchors() {
        let total_items: usize = kani::any();
        let summary = compute_stack_fold_summary(total_items);
        assert!(summary.total_items == total_items);
        assert!(
            summary.visible_bottom + summary.hidden_middle + summary.visible_top == total_items
        );
        if total_items >= STACK_FOLD_THRESHOLD {
            assert!(summary.folded);
            assert!(summary.visible_bottom == STACK_VISIBLE_BOTTOM_ITEMS);
            assert!(summary.visible_top == STACK_VISIBLE_TOP_ITEMS);
            assert!(
                summary.hidden_middle
                    == total_items - STACK_VISIBLE_BOTTOM_ITEMS - STACK_VISIBLE_TOP_ITEMS
            );
        } else {
            assert!(!summary.folded);
            assert!(summary.hidden_middle == 0);
        }
    }
}
