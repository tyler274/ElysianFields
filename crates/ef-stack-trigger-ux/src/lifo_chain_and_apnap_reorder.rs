//! Visual LIFO stack chain geometry, target-link arcs, counterspell/redirect/copy
//! target-highlight previews, APNAP seat-grouped trigger drag-reorder solver, and
//! stack-interrupt auto-pass banner state machine.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, and strictly ASCII.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::digest::fnv1a_64;
use crate::trigger_queue::PendingTrigger;
use crate::types::{SeatId, StackItemId, StackItemKind};

/// Normalized viewport basis-point ceiling (`10_000` = `100.00%`).
pub const STACK_BPS_MAX: u16 = 10_000;

/// Maximum bounded slice length used by the pure permutation verifier helper.
pub const MAX_PERMUTATION_LEN: usize = 8;

/// Minimal read-only projection of a stack item used for chain layout and highlight previews.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackChainNode {
    /// Unique stack object identifier.
    pub item_id: StackItemId,
    /// Display source name.
    pub source_name: String,
    /// Controller seat index.
    pub controller_seat: SeatId,
    /// Spell, triggered ability, activated ability, or copy.
    pub kind: StackItemKind,
    /// Target IDs currently locked onto this stack item (stack items or permanents/players).
    pub target_ids: Vec<String>,
    /// True if this spell explicitly states it cannot be countered (CR 701.5).
    pub uncounterable: bool,
    /// True if this stack item has legal target slots available for redirection (CR 115.7a).
    pub can_redirect_targets: bool,
}

/// Pure-integer viewport geometry parameters for the LIFO stack tower (all BPS `0..=10_000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackLayoutParams {
    /// Right-hand rail X coordinate (BPS).
    pub rail_x_bps: u16,
    /// Topmost card Y coordinate (BPS).
    pub top_y_bps: u16,
    /// Card width (BPS).
    pub card_width_bps: u16,
    /// Card height (BPS).
    pub card_height_bps: u16,
    /// Vertical spacing between adjacent stack cards (BPS).
    pub vertical_step_bps: u16,
    /// Horizontal bow offset per arc lane for target-link curves (BPS).
    pub arc_lane_offset_bps: u16,
}

impl Default for StackLayoutParams {
    fn default() -> Self {
        Self {
            rail_x_bps: 7_400,
            top_y_bps: 1_200,
            card_width_bps: 2_200,
            card_height_bps: 900,
            vertical_step_bps: 1_020,
            arc_lane_offset_bps: 420,
        }
    }
}

/// Positioned card frame inside the visual LIFO stack chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackChainCardLayout {
    /// Unique stack object identifier.
    pub item_id: StackItemId,
    /// Bottom-based stack index (`0` = bottom/last to resolve, `len - 1` = top/resolves next).
    pub bottom_index: usize,
    /// LIFO resolution rank (`1` = resolves next / top of stack).
    pub resolves_order: usize,
    /// Left X coordinate (BPS).
    pub x_bps: u16,
    /// Top Y coordinate (BPS).
    pub y_bps: u16,
    /// Width (BPS).
    pub width_bps: u16,
    /// Height (BPS).
    pub height_bps: u16,
    /// True iff this card is the topmost object on the stack.
    pub is_top: bool,
}

/// Semantic kind for a target-link quadratic Bezier arc connecting stack items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackLinkArcKind {
    /// Links one stack item targeting another stack item.
    TargetsStackItem,
    /// Links a stack item targeting an off-stack permanent, player, or zone.
    TargetsExternal,
    /// Highlight preview for a counterspell candidate.
    CounterPreview,
    /// Highlight preview for a redirect candidate.
    RedirectPreview,
    /// Highlight preview linking a copy to its source spell/ability.
    CopySourceLink,
}

/// Quadratic Bezier link arc connecting a stack item to its target (all BPS `0..=10_000`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackTargetLinkArc {
    /// Originating stack object.
    pub source_id: StackItemId,
    /// Target identifier string.
    pub target_id: String,
    /// Semantic link style.
    pub kind: StackLinkArcKind,
    pub start_x_bps: u16,
    pub start_y_bps: u16,
    pub control_x_bps: u16,
    pub control_y_bps: u16,
    pub end_x_bps: u16,
    pub end_y_bps: u16,
}

/// Complete visual layout bundle for the LIFO stack tower.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackChainLayout {
    /// Ordered top-down (index `0` is `resolves_order == 1`).
    pub cards: Vec<StackChainCardLayout>,
    /// Deterministic target-link arcs connecting stack items.
    pub link_arcs: Vec<StackTargetLinkArc>,
    /// Deterministic FNV-1a digest over the layout snapshot.
    pub digest_fnv1a: u64,
}

/// Computes the LIFO resolution order (`1` = top of stack, `len` = bottom) safely without overflow.
#[must_use]
pub const fn lifo_resolves_order(len: usize, bottom_index: usize) -> usize {
    if len == 0 || bottom_index >= len {
        return 0;
    }
    len - bottom_index
}

const fn clamp_bps(val: u32) -> u16 {
    if val > (STACK_BPS_MAX as u32) {
        STACK_BPS_MAX
    } else {
        val as u16
    }
}

/// Builds a deterministic top-down LIFO stack chain layout and target-link arcs.
///
/// `items` is ordered bottom-to-top (`items[0]` = bottom, `items[len - 1]` = top).
#[must_use]
pub fn build_lifo_chain_layout(
    items: &[StackChainNode],
    params: StackLayoutParams,
) -> StackChainLayout {
    let len = items.len();
    let mut cards = Vec::with_capacity(len);
    let mut id_to_center: BTreeMap<String, (u16, u16)> = BTreeMap::new();

    for top_rank in 0..len {
        let bottom_index = len - 1 - top_rank;
        let node = &items[bottom_index];
        let resolves_order = lifo_resolves_order(len, bottom_index);
        let y_raw = u32::from(params.top_y_bps).saturating_add(
            u32::try_from(top_rank)
                .unwrap_or(u32::MAX)
                .saturating_mul(u32::from(params.vertical_step_bps)),
        );
        let x_bps = params.rail_x_bps.min(STACK_BPS_MAX);
        let y_bps = clamp_bps(y_raw);
        let width_bps = params.card_width_bps.min(STACK_BPS_MAX);
        let height_bps = params.card_height_bps.min(STACK_BPS_MAX);

        let mid_y = clamp_bps(u32::from(y_bps).saturating_add(u32::from(height_bps / 2)));
        let _ = id_to_center.insert(node.item_id.0.to_string(), (x_bps, mid_y));

        cards.push(StackChainCardLayout {
            item_id: node.item_id,
            bottom_index,
            resolves_order,
            x_bps,
            y_bps,
            width_bps,
            height_bps,
            is_top: bottom_index + 1 == len,
        });
    }

    let mut link_arcs = Vec::new();
    let mut lane = 0u32;
    for card in &cards {
        let node = &items[card.bottom_index];
        let start_x = card.x_bps;
        let start_y =
            clamp_bps(u32::from(card.y_bps).saturating_add(u32::from(card.height_bps / 2)));
        for target_id in &node.target_ids {
            lane = lane.saturating_add(1);
            let bow = lane
                .min(6)
                .saturating_mul(u32::from(params.arc_lane_offset_bps));
            let (end_x, end_y, kind) = if let Some(&(tx, ty)) = id_to_center.get(target_id) {
                (tx, ty, StackLinkArcKind::TargetsStackItem)
            } else {
                // External targets point leftward toward the battlefield area.
                let ext_x = start_x.saturating_sub(2_400);
                (ext_x, start_y, StackLinkArcKind::TargetsExternal)
            };
            let control_x = start_x
                .min(end_x)
                .saturating_sub(clamp_bps(bow).min(start_x.min(end_x)));
            let control_y = clamp_bps((u32::from(start_y) + u32::from(end_y)) / 2);
            link_arcs.push(StackTargetLinkArc {
                source_id: node.item_id,
                target_id: target_id.clone(),
                kind,
                start_x_bps: start_x,
                start_y_bps: start_y,
                control_x_bps: control_x,
                control_y_bps: control_y,
                end_x_bps: end_x,
                end_y_bps: end_y,
            });
        }
    }

    let mut layout = StackChainLayout {
        cards,
        link_arcs,
        digest_fnv1a: 0,
    };
    layout.digest_fnv1a = compute_json_digest(&layout);
    layout
}

/// Interactive targeting spell/ability preview kind on the stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackInteractionKind {
    /// Previewing a counterspell (CR 701.5).
    Counterspell,
    /// Previewing a target-redirect effect (CR 115.7a).
    RedirectTarget,
    /// Previewing a copy-spell/ability effect (CR 707.10).
    CopySpell,
}

/// Visual highlight state applied to each stack card during an interaction preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackHighlightState {
    /// No special highlight.
    None,
    /// Valid counterspell target.
    CounterableTarget,
    /// Valid redirect target.
    RedirectTarget,
    /// Valid copy source.
    CopySource,
    /// Invalid or protected target (for example, uncounterable spell or non-redirectable item).
    IllegalTarget,
}

/// Per-item highlight preview emitted by [`preview_stack_interaction_highlights`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackHighlightEntry {
    pub item_id: StackItemId,
    pub highlight: StackHighlightState,
    pub reason_label: String,
    pub cr_ref: String,
}

/// Computes target-highlight previews for counterspell, redirect, or copy interactions.
#[must_use]
pub fn preview_stack_interaction_highlights(
    items: &[StackChainNode],
    interaction: StackInteractionKind,
    focused_target_id: Option<StackItemId>,
) -> Vec<StackHighlightEntry> {
    items
        .iter()
        .map(|node| {
            let focused = focused_target_id.is_some_and(|id| id == node.item_id);
            let (highlight, reason, cr_ref) = match interaction {
                StackInteractionKind::Counterspell => {
                    if !matches!(node.kind, StackItemKind::Spell) {
                        (
                            StackHighlightState::IllegalTarget,
                            "Abilities require stifle-style counter (not a spell).",
                            "CR 701.5a",
                        )
                    } else if node.uncounterable {
                        (
                            StackHighlightState::IllegalTarget,
                            "This spell cannot be countered.",
                            "CR 701.5a",
                        )
                    } else if focused {
                        (
                            StackHighlightState::CounterableTarget,
                            "Selected counterspell target.",
                            "CR 701.5a",
                        )
                    } else {
                        (
                            StackHighlightState::CounterableTarget,
                            "Legal counterspell target.",
                            "CR 701.5a",
                        )
                    }
                }
                StackInteractionKind::RedirectTarget => {
                    if node.can_redirect_targets && !node.target_ids.is_empty() {
                        (
                            StackHighlightState::RedirectTarget,
                            "Targets can be changed.",
                            "CR 115.7a",
                        )
                    } else {
                        (
                            StackHighlightState::IllegalTarget,
                            "No redirectable targets.",
                            "CR 115.7a",
                        )
                    }
                }
                StackInteractionKind::CopySpell => {
                    if matches!(node.kind, StackItemKind::Spell | StackItemKind::Copy) {
                        (
                            StackHighlightState::CopySource,
                            "Legal spell copy source.",
                            "CR 707.10",
                        )
                    } else {
                        (
                            StackHighlightState::IllegalTarget,
                            "Not a spell on the stack.",
                            "CR 707.10",
                        )
                    }
                }
            };
            StackHighlightEntry {
                item_id: node.item_id,
                highlight,
                reason_label: reason.to_owned(),
                cr_ref: cr_ref.to_owned(),
            }
        })
        .collect()
}

/// Seat-grouped pending triggers ordered in APNAP placement sequence (CR 603.3b).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApnapSeatGroup {
    /// Controlling player seat.
    pub seat: SeatId,
    /// `0` = active player (placed first / bottom), increasing in turn order (top).
    pub apnap_order: usize,
    /// Trigger IDs controlled by this seat in bottom-to-top stack placement order.
    pub trigger_ids: Vec<String>,
}

/// Output of a deterministic APNAP trigger drag-reorder operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApnapReorderResult {
    /// Updated seat-grouped trigger buckets.
    pub groups: Vec<ApnapSeatGroup>,
    /// Flattened bottom-to-top LIFO stack placement sequence.
    pub flat_bottom_to_top: Vec<String>,
    /// Deterministic FNV-1a digest over the resulting order.
    pub digest_fnv1a: u64,
}

/// Typed errors returned when dragging or reordering APNAP trigger groups.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ApnapReorderError {
    /// Attempted to reorder triggers belonging to a seat not present in the queue.
    #[error("seat {seat} has no pending triggers in this APNAP batch")]
    SeatNotFound { seat: SeatId },
    /// Attempted to drag a trigger beyond the bounds of its seat's controlled group.
    #[error("index {index} out of bounds for seat {seat} trigger group (len {len})")]
    IndexOutOfBounds {
        seat: SeatId,
        index: usize,
        len: usize,
    },
    /// Attempted to drag a trigger across seat boundaries (forbidden by CR 603.3b).
    #[error("cross-seat APNAP reorder is illegal (CR 603.3b)")]
    CrossSeatReorderForbidden,
}

/// Groups pending triggers by seat in APNAP turn order starting at `active_seat`.
#[must_use]
pub fn group_triggers_apnap(
    triggers: &[PendingTrigger],
    active_seat: SeatId,
    seat_count: u8,
) -> Vec<ApnapSeatGroup> {
    let n = seat_count.max(1);
    let mut by_seat: BTreeMap<SeatId, Vec<String>> = BTreeMap::new();
    for tr in triggers {
        by_seat
            .entry(tr.controller_seat)
            .or_default()
            .push(tr.trigger_id.clone());
    }

    let mut groups = Vec::new();
    for offset in 0..n {
        let seat = SeatId((active_seat.0.wrapping_add(offset)) % n);
        if let Some(trigger_ids) = by_seat.remove(&seat) {
            groups.push(ApnapSeatGroup {
                seat,
                apnap_order: usize::from(offset),
                trigger_ids,
            });
        }
    }
    for (seat, trigger_ids) in by_seat {
        let apnap_order = groups.len();
        groups.push(ApnapSeatGroup {
            seat,
            apnap_order,
            trigger_ids,
        });
    }
    groups
}

/// Pure bounded permutation helper computing a move-element bijection on `0..len` (`len <= 8`).
#[must_use]
pub const fn apply_bounded_move_permutation(
    len: usize,
    from_idx: usize,
    to_idx: usize,
) -> [usize; MAX_PERMUTATION_LEN] {
    let mut out = [0, 1, 2, 3, 4, 5, 6, 7];
    let n = if len > MAX_PERMUTATION_LEN {
        MAX_PERMUTATION_LEN
    } else {
        len
    };
    if n == 0 || from_idx >= n || to_idx >= n || from_idx == to_idx {
        return out;
    }

    let moved = out[from_idx];
    if from_idx < to_idx {
        let mut i = from_idx;
        while i < to_idx {
            out[i] = out[i + 1];
            i += 1;
        }
    } else {
        let mut i = from_idx;
        while i > to_idx {
            out[i] = out[i - 1];
            i -= 1;
        }
    }
    out[to_idx] = moved;
    out
}

/// Reorders a single trigger within its controlling seat's APNAP group (preserving CR 603.3b).
pub fn reorder_seat_trigger(
    groups: &[ApnapSeatGroup],
    seat: SeatId,
    from_idx: usize,
    to_idx: usize,
) -> Result<ApnapReorderResult, ApnapReorderError> {
    let mut updated = groups.to_vec();
    let Some(group) = updated.iter_mut().find(|g| g.seat == seat) else {
        return Err(ApnapReorderError::SeatNotFound { seat });
    };
    let len = group.trigger_ids.len();
    if from_idx >= len {
        return Err(ApnapReorderError::IndexOutOfBounds {
            seat,
            index: from_idx,
            len,
        });
    }
    if to_idx >= len {
        return Err(ApnapReorderError::IndexOutOfBounds {
            seat,
            index: to_idx,
            len,
        });
    }

    if from_idx != to_idx {
        let item = group.trigger_ids.remove(from_idx);
        group.trigger_ids.insert(to_idx, item);
    }

    let mut flat_bottom_to_top = Vec::new();
    for g in &updated {
        flat_bottom_to_top.extend(g.trigger_ids.iter().cloned());
    }
    let mut result = ApnapReorderResult {
        groups: updated,
        flat_bottom_to_top,
        digest_fnv1a: 0,
    };
    result.digest_fnv1a = compute_json_digest(&result);
    Ok(result)
}

/// Validates that a drag attempting to move a trigger from `from_seat` to `to_seat` is legal.
pub const fn validate_same_seat_drag(
    from_seat: SeatId,
    to_seat: SeatId,
) -> Result<(), ApnapReorderError> {
    if from_seat.0 == to_seat.0 {
        Ok(())
    } else {
        Err(ApnapReorderError::CrossSeatReorderForbidden)
    }
}

/// Checks that two trigger ID lists are an exact bijection (same elements, no duplicates).
#[must_use]
pub fn is_trigger_bijection(before: &[String], after: &[String]) -> bool {
    if before.len() != after.len() {
        return false;
    }
    let a: BTreeSet<&str> = before.iter().map(String::as_str).collect();
    let b: BTreeSet<&str> = after.iter().map(String::as_str).collect();
    a.len() == before.len() && b.len() == after.len() && a == b
}

/// Visual mode of the stack-interrupt auto-pass banner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterruptBannerMode {
    /// Banner is hidden (no active interrupt).
    #[default]
    Hidden,
    /// Auto-pass was interrupted by a new stack item with a legal response window.
    InterruptedAutoPass,
    /// Player explicitly chose Hold Priority while responding.
    HoldingPriority,
}

/// User actions available on [`AutoPassInterruptBanner`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterruptBannerAction {
    /// Clear the interrupt and resume auto-passing.
    ResumeAutoPass,
    /// Escalate to Hold Priority / Full Control for this stack window.
    HoldPriority,
    /// Resolve the topmost stack object and keep banner updated.
    ResolveTop,
}

/// Explicit UI banner surfaced when a new stack item interrupts an active auto-pass yield.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AutoPassInterruptBanner {
    pub mode: InterruptBannerMode,
    pub trigger_item_id: Option<StackItemId>,
    pub source_label: String,
    pub auto_pass_suspended: bool,
    pub can_resume_auto_pass: bool,
    pub headline: String,
    pub detail: String,
}

impl AutoPassInterruptBanner {
    /// Handles a new spell or ability entering the stack.
    pub fn on_new_stack_item(
        &mut self,
        item_id: StackItemId,
        source_label: impl Into<String>,
        auto_pass_was_active: bool,
        has_legal_response: bool,
    ) {
        if auto_pass_was_active && has_legal_response {
            let label = source_label.into();
            self.mode = InterruptBannerMode::InterruptedAutoPass;
            self.trigger_item_id = Some(item_id);
            self.source_label = label.clone();
            self.auto_pass_suspended = true;
            self.can_resume_auto_pass = true;
            self.headline = format!("Auto-Pass Paused: {label}");
            self.detail =
                "A new item was added to the stack. Choose Hold Priority or Resume Auto-Pass."
                    .to_owned();
        }
    }

    /// Applies an explicit banner button action.
    pub fn apply_action(&mut self, action: InterruptBannerAction) {
        match action {
            InterruptBannerAction::ResumeAutoPass => {
                self.mode = InterruptBannerMode::Hidden;
                self.trigger_item_id = None;
                self.source_label.clear();
                self.auto_pass_suspended = false;
                self.can_resume_auto_pass = false;
                self.headline.clear();
                self.detail.clear();
            }
            InterruptBannerAction::HoldPriority => {
                self.mode = InterruptBannerMode::HoldingPriority;
                self.auto_pass_suspended = true;
                self.can_resume_auto_pass = true;
                self.headline = "Holding Priority".to_owned();
                self.detail =
                    "Priority stays paused until you resolve the top item or resume auto-pass."
                        .to_owned();
            }
            InterruptBannerAction::ResolveTop => {
                if matches!(self.mode, InterruptBannerMode::InterruptedAutoPass) {
                    self.detail =
                        "Top item resolved. Resume auto-pass or continue responding.".to_owned();
                }
            }
        }
    }

    /// Clears the banner automatically when the stack empties.
    pub fn on_stack_empty(&mut self) {
        self.apply_action(InterruptBannerAction::ResumeAutoPass);
    }
}

fn compute_json_digest<T: Serialize>(value: &T) -> u64 {
    serde_json::to_vec(value)
        .map(|bytes| fnv1a_64(&bytes))
        .unwrap_or(0)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn verify_apnap_reorder_is_bijection() {
        let len = usize::from(kani::any::<u8>() % 9);
        let from_idx = usize::from(kani::any::<u8>() % 9);
        let to_idx = usize::from(kani::any::<u8>() % 9);

        let perm = apply_bounded_move_permutation(len, from_idx, to_idx);
        let mut seen = [false; MAX_PERMUTATION_LEN];
        let mut i = 0usize;
        while i < len {
            let val = perm[i];
            assert!(val < len);
            assert!(!seen[val]);
            seen[val] = true;
            i += 1;
        }
    }

    #[kani::proof]
    fn verify_lifo_top_index_safety() {
        let len = usize::from(kani::any::<u8>() % 17);
        let idx = usize::from(kani::any::<u8>() % 17);
        let order = lifo_resolves_order(len, idx);
        if len == 0 || idx >= len {
            assert_eq!(order, 0);
        } else {
            assert!(order >= 1 && order <= len);
            if idx + 1 == len {
                assert_eq!(order, 1);
            }
            if idx == 0 {
                assert_eq!(order, len);
            }
        }
    }
}
