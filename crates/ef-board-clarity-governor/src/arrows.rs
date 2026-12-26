//! 4-player Commander stack-trace and target-arrow bundling and decluttering.

use std::collections::{BTreeMap, BTreeSet};

use ef_arena_table_ux::{
    ArrowFilterMode, ArrowKind, DEFAULT_ARROW_AUTO_FILTER_THRESHOLD, TableArrow, TableArrowSet,
    build_arrow_set, format_arrow_label,
};
use serde::{Deserialize, Serialize};

use crate::error::BoardClarityError;
use crate::hash_digest;

/// Default maximum visible arrows rendered simultaneously in 4-player Commander pods.
pub const DEFAULT_FOUR_PLAYER_ARROW_BUDGET: usize = DEFAULT_ARROW_AUTO_FILTER_THRESHOLD;

/// Per-seat summary preserving targeting visibility even when excess arrows are suppressed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatArrowSummary {
    /// Player seat identifier (raw `PlayerId.0` value).
    pub seat_id: u32,
    /// Raw outgoing arrows originating from this seat.
    pub outgoing_raw_count: usize,
    /// Visible outgoing arrows remaining after bundling and budget clamping.
    pub outgoing_visible_count: usize,
    /// Raw incoming arrows targeting this seat directly.
    pub incoming_raw_count: usize,
    /// Lethal arrows targeting this seat (prioritized inside the visibility budget).
    pub incoming_lethal_count: usize,
    /// Outgoing arrows suppressed or collapsed away from raw count.
    pub suppressed_count: usize,
}

/// Consolidated result emitted by [`declutter_four_player_arrows`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclutteredArrowReport {
    /// Caller-requested arrow filter mode.
    pub requested_mode: ArrowFilterMode,
    /// Effective mode applied after auto-spaghetti threshold detection.
    pub effective_mode: ArrowFilterMode,
    /// Enforced hard ceiling on simultaneously visible arrows.
    pub max_visible_arrows: usize,
    /// Total raw arrows submitted before bundling.
    pub raw_arrow_count: usize,
    /// Number of bundled arrow groups produced before visibility filtering.
    pub bundled_arrow_count: usize,
    /// Final deterministically ranked visible arrows (`len <= max_visible_arrows`).
    pub visible_arrows: Vec<TableArrow>,
    /// Number of bundled arrows hidden after filtering/budget clamping.
    pub suppressed_arrow_count: usize,
    /// Number of raw source arrows merged into multi-source bundles.
    pub collapsed_source_count: usize,
    /// Count of lethal arrows surviving in `visible_arrows`.
    pub lethal_arrows_preserved: usize,
    /// `true` iff `visible_arrows.len() <= max_visible_arrows`.
    pub all_within_budget: bool,
    /// Ordered per-seat summary across all seats referenced by the input arrows.
    pub seat_summaries: Vec<SeatArrowSummary>,
    /// Deterministic FNV-1a 64-bit digest.
    pub digest: u64,
}

/// Bundles matching arrows, invokes `ef_arena_table_ux::build_arrow_set`, and clamps visible
/// arrows to `max_visible_arrows` by tactical urgency (lethal > hovered > highlighted > stack >
/// combat > trigger).
pub fn declutter_four_player_arrows(
    raw_arrows: &[TableArrow],
    requested_mode: ArrowFilterMode,
    max_visible_arrows: usize,
    hovered_id: Option<u64>,
) -> Result<DeclutteredArrowReport, BoardClarityError> {
    if max_visible_arrows == 0 {
        return Err(BoardClarityError::InvalidArrowBudget { max_visible_arrows });
    }

    // 1. Bundle arrows sharing `(kind, source_cluster_or_object, target_player, target_object)`.
    let mut bundle_map: BTreeMap<(u8, u64, Option<u32>, Option<u64>), TableArrow> = BTreeMap::new();
    for arrow in raw_arrows {
        let kind_key = arrow_kind_order(arrow.kind);
        let source_key = arrow.source_cluster_id.unwrap_or(arrow.source_object_id.0);
        let target_player = arrow.target_player_id.map(|p| p.0);
        let target_object = arrow.target_object_id.map(|o| o.0);
        let key = (kind_key, source_key, target_player, target_object);

        bundle_map
            .entry(key)
            .and_modify(|existing| {
                existing.count = existing.count.saturating_add(arrow.count);
                existing.total_damage = existing.total_damage.saturating_add(arrow.total_damage);
                existing.is_lethal |= arrow.is_lethal;
                existing.is_highlighted |= arrow.is_highlighted;
                existing.arrow_id = existing.arrow_id.min(arrow.arrow_id);
                let target_label = format_target_label(existing);
                existing.label = format_arrow_label(
                    existing.count,
                    &target_label,
                    existing.total_damage,
                    existing.is_lethal,
                );
            })
            .or_insert_with(|| {
                let mut cloned = arrow.clone();
                let target_label = format_target_label(&cloned);
                cloned.label = format_arrow_label(
                    cloned.count,
                    &target_label,
                    cloned.total_damage,
                    cloned.is_lethal,
                );
                cloned
            });
    }

    let bundled: Vec<TableArrow> = bundle_map.into_values().collect();
    let bundled_arrow_count = bundled.len();
    let collapsed_source_count = raw_arrows.len().saturating_sub(bundled_arrow_count);

    // 2. Delegate auto-spaghetti filtering to ef-arena-table-ux.
    let arrow_set: TableArrowSet =
        build_arrow_set(&bundled, requested_mode, max_visible_arrows, hovered_id);

    // 3. Rank candidates deterministically and hard-clamp to `max_visible_arrows`.
    let mut ranked: Vec<TableArrow> = if arrow_set.visible_arrows.is_empty() && !bundled.is_empty()
    {
        // Never leave the board completely blind when active arrows exist; promote top-ranked entries.
        bundled.clone()
    } else {
        arrow_set.visible_arrows.clone()
    };

    ranked.sort_by_key(|arrow| {
        let matches_hover = hovered_id.is_some_and(|id| {
            arrow.source_cluster_id == Some(id)
                || arrow.source_object_id.0 == id
                || arrow.target_object_id.is_some_and(|o| o.0 == id)
                || arrow.target_player_id.is_some_and(|p| u64::from(p.0) == id)
        });
        (
            std::cmp::Reverse(arrow.is_lethal),
            std::cmp::Reverse(matches_hover),
            std::cmp::Reverse(arrow.is_highlighted),
            arrow_kind_priority(arrow.kind),
            std::cmp::Reverse(arrow.total_damage),
            arrow.arrow_id,
        )
    });
    ranked.truncate(max_visible_arrows);

    let suppressed_arrow_count = bundled_arrow_count.saturating_sub(ranked.len());
    let lethal_arrows_preserved = ranked.iter().filter(|a| a.is_lethal).count();
    let all_within_budget = ranked.len() <= max_visible_arrows;

    // 4. Build per-seat summaries across every referenced target/source seat.
    let mut seats: BTreeSet<u32> = BTreeSet::new();
    let mut out_raw: BTreeMap<u32, usize> = BTreeMap::new();
    let mut out_vis: BTreeMap<u32, usize> = BTreeMap::new();
    let mut in_raw: BTreeMap<u32, usize> = BTreeMap::new();
    let mut in_lethal: BTreeMap<u32, usize> = BTreeMap::new();

    for arrow in raw_arrows {
        let src_seat = infer_seat_from_object(arrow.source_object_id.0);
        let _ = seats.insert(src_seat);
        *out_raw.entry(src_seat).or_default() += 1;
        if let Some(target_player) = arrow.target_player_id {
            let _ = seats.insert(target_player.0);
            *in_raw.entry(target_player.0).or_default() += 1;
            if arrow.is_lethal {
                *in_lethal.entry(target_player.0).or_default() += 1;
            }
        }
    }
    for arrow in &ranked {
        let src_seat = infer_seat_from_object(arrow.source_object_id.0);
        *out_vis.entry(src_seat).or_default() += 1;
    }

    let seat_summaries: Vec<SeatArrowSummary> = seats
        .into_iter()
        .map(|seat_id| {
            let outgoing_raw_count = out_raw.get(&seat_id).copied().unwrap_or(0);
            let outgoing_visible_count = out_vis.get(&seat_id).copied().unwrap_or(0);
            let incoming_raw_count = in_raw.get(&seat_id).copied().unwrap_or(0);
            let incoming_lethal_count = in_lethal.get(&seat_id).copied().unwrap_or(0);
            SeatArrowSummary {
                seat_id,
                outgoing_raw_count,
                outgoing_visible_count,
                incoming_raw_count,
                incoming_lethal_count,
                suppressed_count: outgoing_raw_count.saturating_sub(outgoing_visible_count),
            }
        })
        .collect();

    let mut digest_parts = vec![
        format!("raw={}", raw_arrows.len()),
        format!("bundled={bundled_arrow_count}"),
        format!("vis={}", ranked.len()),
        format!("cap={max_visible_arrows}"),
        format!("lethal={lethal_arrows_preserved}"),
        format!("ok={}", u8::from(all_within_budget)),
    ];
    for arrow in &ranked {
        digest_parts.push(format!(
            "AR:{}:x{}:dmg{}:L{}",
            arrow.arrow_id,
            arrow.count,
            arrow.total_damage,
            u8::from(arrow.is_lethal)
        ));
    }

    Ok(DeclutteredArrowReport {
        requested_mode,
        effective_mode: arrow_set.effective_filter_mode,
        max_visible_arrows,
        raw_arrow_count: raw_arrows.len(),
        bundled_arrow_count,
        visible_arrows: ranked,
        suppressed_arrow_count,
        collapsed_source_count,
        lethal_arrows_preserved,
        all_within_budget,
        seat_summaries,
        digest: hash_digest(&digest_parts),
    })
}

const fn arrow_kind_order(kind: ArrowKind) -> u8 {
    match kind {
        ArrowKind::AttackRed => 0,
        ArrowKind::BlockCyan => 1,
        ArrowKind::SpellTargetGold => 2,
        ArrowKind::TriggerLinkPurple => 3,
    }
}

const fn arrow_kind_priority(kind: ArrowKind) -> u8 {
    match kind {
        ArrowKind::SpellTargetGold => 0,
        ArrowKind::AttackRed => 1,
        ArrowKind::BlockCyan => 2,
        ArrowKind::TriggerLinkPurple => 3,
    }
}

fn format_target_label(arrow: &TableArrow) -> String {
    if let Some(player) = arrow.target_player_id {
        format!("Seat {}", player.0)
    } else if let Some(obj) = arrow.target_object_id {
        format!("Obj {}", obj.0)
    } else {
        "Stack".to_owned()
    }
}

/// Deterministic seat bucketing for showcase/synthetic object IDs (`1000..=1999` -> Seat 1, etc.)
/// with fallback to `(object_id % 4) + 1`.
fn infer_seat_from_object(object_id: u64) -> u32 {
    if (1_000..5_000).contains(&object_id) {
        u32::try_from(object_id / 1_000).unwrap_or(1)
    } else {
        u32::try_from((object_id % 4) + 1).unwrap_or(1)
    }
}
