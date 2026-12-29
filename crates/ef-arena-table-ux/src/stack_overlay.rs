//! LIFO cascading stack overlay, consecutive combo-trigger compression, and loop banners.

use std::collections::BTreeSet;

use ef_mtg_rules::{AbilityId, CardDefId, PlayerId};
use serde::{Deserialize, Serialize};

/// Default number of consecutive identical triggers before emitting a [`ComboLoopBanner`].
pub const DEFAULT_LOOP_BANNER_THRESHOLD: usize = 4;

/// Single raw spell or ability entry on the LIFO stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackVisualEntry {
    /// Unique stack entry identifier.
    pub stack_id: u64,
    /// Card definition that produced this spell or ability.
    pub source_card_def: CardDefId,
    /// Player controlling this stack entry.
    pub controller: PlayerId,
    /// Optional triggered/activated ability identifier.
    pub ability_id: Option<AbilityId>,
    /// Canonical target signature (must match exactly to compress consecutively).
    pub target_signature: String,
    /// Player-facing title or trigger summary.
    pub label: String,
    /// Estimated damage dealt when this single entry resolves.
    pub estimated_damage: i32,
    /// Estimated life gained by its controller when this single entry resolves.
    pub estimated_life_gain: i32,
    /// Estimated cards drawn when this single entry resolves.
    pub estimated_cards_drawn: u32,
    /// Hex color associated with the controlling seat.
    pub seat_color_hex: String,
}

impl StackVisualEntry {
    fn compression_key(&self) -> (&CardDefId, PlayerId, Option<AbilityId>, &str) {
        (
            &self.source_card_def,
            self.controller,
            self.ability_id,
            self.target_signature.as_str(),
        )
    }
}

/// Consecutive run of identical stack entries compressed without altering LIFO resolution order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackCluster {
    /// Deterministic cluster identifier (seeded from top member `stack_id`).
    pub cluster_id: u64,
    /// Number of consecutive identical entries compressed in this run.
    pub count: usize,
    /// Whether the user expanded this run into individual placements.
    pub is_expanded: bool,
    /// Total estimated damage across all compressed entries.
    pub cumulative_damage: i32,
    /// Total estimated life gain across all compressed entries.
    pub cumulative_life_gain: i32,
    /// Total estimated cards drawn across all compressed entries.
    pub cumulative_cards_drawn: u32,
    /// Human-readable cumulative preview (e.g., `"x24 -> 24 dmg"`).
    pub cumulative_summary: String,
    /// Representative top-most entry of the compressed run.
    pub representative_entry: StackVisualEntry,
    /// Exact LIFO-ordered member stack IDs (index 0 resolves first).
    pub member_ids: Vec<u64>,
    /// Resolution rank among clusters (`1` = top of stack / resolves first).
    pub resolves_rank: usize,
}

/// Quick-resolution actions offered by a [`ComboLoopBanner`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopAction {
    /// Shortcut resolving the requested number of consecutive iterations.
    ShortcutIterations(u32),
    /// Resolve every identical item in this consecutive cluster.
    ResolveAllIdentical,
    /// Pause automatically as soon as the next distinct stack item reaches the top.
    StopAtNextDistinct,
}

/// Banner emitted when a consecutive stack run exceeds the combo loop threshold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComboLoopBanner {
    /// Compressed stack cluster triggering the banner.
    pub cluster_id: u64,
    /// Trigger label displayed inside the loop banner.
    pub trigger_label: String,
    /// Number of consecutive repetitions detected.
    pub repetition_count: usize,
    /// Cumulative preview of resolving the run.
    pub cumulative_summary: String,
    /// Available shortcut actions.
    pub available_actions: Vec<LoopAction>,
}

/// Normalized center-screen cascading placement for a collapsed cluster or expanded stack item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StackSlotPlacement {
    /// Owning stack cluster identifier.
    pub cluster_id: u64,
    /// Top/represented stack entry ID placed at this coordinate.
    pub stack_id: u64,
    /// Normalized X position (`0.0..=1.0`, centered around `0.5`).
    pub x: f32,
    /// Normalized Y position (`0.0..=1.0`, top-of-stack highest).
    pub y: f32,
    /// Draw order (`higher` = closer to viewer / resolves sooner).
    pub z_order: u32,
    /// Relative scale (`1.0` for top entry, tapering downward).
    pub scale: f32,
    /// `true` when this placement represents a collapsed multi-entry summary card.
    pub is_collapsed_summary: bool,
}

/// Complete headless layout of the center-screen LIFO cascading stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct StackOverlayLayout {
    /// Compressed runs in exact LIFO top-down resolution order.
    pub clusters: Vec<StackCluster>,
    /// Normalized screen placements for collapsed or expanded rendering.
    pub placements: Vec<StackSlotPlacement>,
    /// Loop shortcut banners emitted for runs meeting the repetition threshold.
    pub loop_banners: Vec<ComboLoopBanner>,
    /// Total raw entry count before consecutive compression.
    pub total_raw_entries: usize,
    /// Whether any cluster is currently expanded.
    pub is_expanded: bool,
}

/// Convenience wrapper using [`DEFAULT_LOOP_BANNER_THRESHOLD`] with all clusters collapsed.
#[must_use]
pub fn build_stack_overlay(entries_top_down: &[StackVisualEntry]) -> StackOverlayLayout {
    compress_stack_lifo(
        entries_top_down,
        DEFAULT_LOOP_BANNER_THRESHOLD,
        &BTreeSet::new(),
    )
}

/// Compresses consecutive identical stack entries while preserving exact LIFO resolution order.
#[must_use]
pub fn compress_stack_lifo(
    entries_top_down: &[StackVisualEntry],
    loop_threshold: usize,
    expanded_clusters: &BTreeSet<u64>,
) -> StackOverlayLayout {
    let total_raw_entries = entries_top_down.len();
    if entries_top_down.is_empty() {
        return StackOverlayLayout::default();
    }

    let mut runs: Vec<Vec<&StackVisualEntry>> = Vec::new();
    for entry in entries_top_down {
        let matches_prev = runs
            .last()
            .and_then(|run| run.first())
            .is_some_and(|head| head.compression_key() == entry.compression_key());
        if matches_prev {
            if let Some(last) = runs.last_mut() {
                last.push(entry);
            }
        } else {
            runs.push(vec![entry]);
        }
    }

    let effective_threshold = loop_threshold.max(2);
    let mut clusters = Vec::with_capacity(runs.len());
    let mut loop_banners = Vec::new();
    let mut placements = Vec::new();
    let mut any_expanded = false;
    let mut placement_index = 0usize;

    for (idx, run) in runs.into_iter().enumerate() {
        let rep = run[0].clone();
        let cluster_id = rep.stack_id;
        let count = run.len();
        let is_expanded = count > 1 && expanded_clusters.contains(&cluster_id);
        if is_expanded {
            any_expanded = true;
        }

        let mut cumulative_damage = 0i32;
        let mut cumulative_life_gain = 0i32;
        let mut cumulative_cards_drawn = 0u32;
        let mut member_ids = Vec::with_capacity(count);

        for item in &run {
            cumulative_damage = cumulative_damage.saturating_add(item.estimated_damage);
            cumulative_life_gain = cumulative_life_gain.saturating_add(item.estimated_life_gain);
            cumulative_cards_drawn =
                cumulative_cards_drawn.saturating_add(item.estimated_cards_drawn);
            member_ids.push(item.stack_id);
        }

        let cumulative_summary = format_cumulative_summary(
            count,
            cumulative_damage,
            cumulative_life_gain,
            cumulative_cards_drawn,
        );

        if count >= effective_threshold {
            let shortcut_step = u32::try_from(count).unwrap_or(u32::MAX);
            loop_banners.push(ComboLoopBanner {
                cluster_id,
                trigger_label: rep.label.clone(),
                repetition_count: count,
                cumulative_summary: cumulative_summary.clone(),
                available_actions: vec![
                    LoopAction::ShortcutIterations(shortcut_step),
                    LoopAction::ResolveAllIdentical,
                    LoopAction::StopAtNextDistinct,
                ],
            });
        }

        if is_expanded {
            for item_id in &member_ids {
                placements.push(make_placement(cluster_id, *item_id, placement_index, false));
                placement_index += 1;
            }
        } else {
            placements.push(make_placement(
                cluster_id,
                rep.stack_id,
                placement_index,
                count > 1,
            ));
            placement_index += 1;
        }

        clusters.push(StackCluster {
            cluster_id,
            count,
            is_expanded,
            cumulative_damage,
            cumulative_life_gain,
            cumulative_cards_drawn,
            cumulative_summary,
            representative_entry: rep,
            member_ids,
            resolves_rank: idx + 1,
        });
    }

    let total_placements = placements.len();
    for (idx, placement) in placements.iter_mut().enumerate() {
        placement.z_order = u32::try_from(total_placements.saturating_sub(idx)).unwrap_or(0);
    }

    StackOverlayLayout {
        clusters,
        placements,
        loop_banners,
        total_raw_entries,
        is_expanded: any_expanded,
    }
}

fn make_placement(
    cluster_id: u64,
    stack_id: u64,
    idx: usize,
    is_collapsed_summary: bool,
) -> StackSlotPlacement {
    #[allow(clippy::cast_precision_loss)]
    let depth = idx as f32;
    let x = (0.50 + (depth * 0.014)).clamp(0.15, 0.85);
    let y = (0.28 + (depth * 0.062)).clamp(0.10, 0.82);
    let scale = (1.0 - depth * 0.045).clamp(0.68, 1.0);
    StackSlotPlacement {
        cluster_id,
        stack_id,
        x,
        y,
        z_order: 0,
        scale,
        is_collapsed_summary,
    }
}

fn format_cumulative_summary(count: usize, dmg: i32, life_gain: i32, cards_drawn: u32) -> String {
    let mut parts = Vec::new();
    if dmg != 0 {
        parts.push(format!("{dmg} dmg"));
    }
    if life_gain != 0 {
        if life_gain > 0 {
            parts.push(format!("+{life_gain} life"));
        } else {
            parts.push(format!("{life_gain} life"));
        }
    }
    if cards_drawn > 0 {
        parts.push(format!("draw {cards_drawn}"));
    }

    if parts.is_empty() {
        format!("x{count} -> resolve")
    } else {
        format!("x{count} -> {}", parts.join(", "))
    }
}
