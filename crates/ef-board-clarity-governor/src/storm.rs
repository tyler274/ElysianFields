//! `<= 600 ms` combo-storm stack compression with bit-exact `0 ms` instant-skip parity.

use std::collections::BTreeSet;

use ef_arena_table_ux::{StackVisualEntry, compress_stack_lifo};
use serde::{Deserialize, Serialize};

use crate::error::BoardClarityError;
use crate::hash_digest;

/// Hard maximum animation duration permitted for any compressed combo-storm sequence.
pub const MAX_COMBO_STORM_DURATION_MS: u32 = 600;

/// Exact duration enforced when instant tactical skip is engaged.
pub const INSTANT_SKIP_DURATION_MS: u32 = 0;

/// Baseline uncompressed visual duration per raw LIFO stack entry in milliseconds.
pub const BASE_BEAT_DURATION_MS: u32 = 180;

/// Consecutive repetition threshold triggering loop-shortcut banners.
pub const STORM_TRIGGER_THRESHOLD: usize = 4;

/// Playback mode governing combo-storm stack animation budgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StormPlaybackMode {
    /// Compress consecutive combo runs into a crisp animated sequence strictly `<= 600 ms`.
    #[default]
    CompressedAnimated,
    /// Skip all visual choreography in exactly `0 ms` with identical final state.
    InstantSkip,
}

/// One compressed playback beat preserving exact cumulative gameplay outcomes and LIFO order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompressedStormBeat {
    /// 1-based LIFO resolution rank (`1` resolves first).
    pub rank: usize,
    /// Compressed stack cluster identifier.
    pub cluster_id: u64,
    /// Top-most stack entry ID representing this cluster.
    pub representative_stack_id: u64,
    /// Number of raw identical entries collapsed into this beat.
    pub count: usize,
    /// Allocated animation duration in milliseconds (`0` under [`StormPlaybackMode::InstantSkip`]).
    pub duration_ms: u32,
    /// Exact total damage resolved by this beat.
    pub cumulative_damage: i32,
    /// Exact total life gained by this beat.
    pub cumulative_life_gain: i32,
    /// Exact total cards drawn by this beat.
    pub cumulative_cards_drawn: u32,
    /// Compact cumulative summary label.
    pub cumulative_summary: String,
    /// Exact LIFO-ordered member stack IDs preserved inside this beat.
    pub member_ids: Vec<u64>,
}

/// Deterministic combo-storm playback schedule and terminal resolution state digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StormPlaybackPlan {
    /// Active playback mode.
    pub playback_mode: StormPlaybackMode,
    /// Raw entry count before compression.
    pub raw_entry_count: usize,
    /// Number of compressed beats emitted.
    pub cluster_count: usize,
    /// Number of combo loop banners emitted via `ef-arena-table-ux`.
    pub loop_banner_count: usize,
    /// Hypothetical uncompressed playback time (`raw_entry_count * BASE_BEAT_DURATION_MS`).
    pub uncompressed_duration_ms: u32,
    /// Exact total scheduled duration (`sum(beats.duration_ms)`).
    pub total_duration_ms: u32,
    /// Configured ceiling (`<= MAX_COMBO_STORM_DURATION_MS`).
    pub max_duration_budget_ms: u32,
    /// Timing compression ratio scaled by 100 (`uncompressed / max(total, 1) * 100`).
    pub compression_ratio_x100: u32,
    /// `true` iff instant `0 ms` skip mode was applied.
    pub skip_applied: bool,
    /// Ordered playback beats in exact LIFO resolution sequence.
    pub beats: Vec<CompressedStormBeat>,
    /// Flattened member stack IDs in exact resolution order.
    pub resolved_member_order: Vec<u64>,
    /// Total cumulative damage across all resolved entries.
    pub total_damage: i32,
    /// Total cumulative life gain across all resolved entries.
    pub total_life_gain: i32,
    /// Total cumulative cards drawn across all resolved entries.
    pub total_cards_drawn: u32,
    /// `true` iff `total_duration_ms <= max_duration_budget_ms` (and `== 0` for skip).
    pub within_duration_budget: bool,
    /// Deterministic FNV-1a 64-bit digest over ONLY terminal resolution state (timing-invariant!).
    pub final_state_digest: u64,
}

/// Bit-exact parity proof comparing `CompressedAnimated` (`<= 600 ms`) vs `InstantSkip` (`0 ms`).
#[expect(
    clippy::struct_excessive_bools,
    reason = "parity proof exposes four independent invariant booleans"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StormParityVerification {
    /// Total animated duration in milliseconds (`<= 600 ms`).
    pub animated_duration_ms: u32,
    /// Total instant-skip duration in milliseconds (`== 0 ms`).
    pub instant_skip_duration_ms: u32,
    /// Terminal state digest produced by animated playback.
    pub animated_digest: u64,
    /// Terminal state digest produced by instant skip.
    pub instant_skip_digest: u64,
    /// `true` iff terminal state digests match bit-for-bit.
    pub exact_state_parity: bool,
    /// `true` iff flattened LIFO member resolution sequences match identically.
    pub exact_order_parity: bool,
    /// `true` iff animated duration stays `<= MAX_COMBO_STORM_DURATION_MS`.
    pub within_600ms_budget: bool,
    /// `true` iff instant skip resolves in strictly `0 ms`.
    pub skip_is_zero_ms: bool,
}

/// Compresses `entries_top_down` using `ef_arena_table_ux::compress_stack_lifo` and allocates
/// per-beat playback durations bounded by `max_duration_ms` (`<= 600 ms`, or `0 ms` for skip).
pub fn plan_combo_storm(
    entries_top_down: &[StackVisualEntry],
    playback_mode: StormPlaybackMode,
    max_duration_ms: u32,
) -> Result<StormPlaybackPlan, BoardClarityError> {
    if max_duration_ms > MAX_COMBO_STORM_DURATION_MS {
        return Err(BoardClarityError::InvalidStormDurationCap {
            requested_ms: max_duration_ms,
            max_allowed_ms: MAX_COMBO_STORM_DURATION_MS,
        });
    }

    let overlay = compress_stack_lifo(entries_top_down, STORM_TRIGGER_THRESHOLD, &BTreeSet::new());
    let raw_entry_count = overlay.total_raw_entries;
    let cluster_count = overlay.clusters.len();
    let loop_banner_count = overlay.loop_banners.len();
    let uncompressed_duration_ms = u32::try_from(raw_entry_count)
        .unwrap_or(u32::MAX)
        .saturating_mul(BASE_BEAT_DURATION_MS);

    let skip_applied = playback_mode == StormPlaybackMode::InstantSkip;
    let effective_budget = if skip_applied {
        INSTANT_SKIP_DURATION_MS
    } else {
        max_duration_ms
    };

    // Allocate durations per compressed cluster, proportionally scaled if total exceeds budget.
    let raw_beat_ms: Vec<u32> = overlay
        .clusters
        .iter()
        .map(|cluster| {
            // Sublinear per-cluster duration (180 ms + 20 ms per extra trigger, capped at 300 ms).
            let extras = u32::try_from(cluster.count.saturating_sub(1)).unwrap_or(u32::MAX);
            BASE_BEAT_DURATION_MS
                .saturating_add(extras.saturating_mul(20))
                .min(300)
        })
        .collect();
    let desired_total_ms: u32 = raw_beat_ms.iter().copied().fold(0u32, u32::saturating_add);

    let allocated_ms: Vec<u32> = if skip_applied || effective_budget == 0 || cluster_count == 0 {
        vec![0u32; cluster_count]
    } else if desired_total_ms <= effective_budget {
        raw_beat_ms
    } else {
        // Proportional integer scaling with remainder distribution so sum <= effective_budget.
        let scaled: Vec<u32> = raw_beat_ms
            .iter()
            .map(|&ms| {
                let num = u64::from(ms) * u64::from(effective_budget);
                let den = u64::from(desired_total_ms.max(1));
                u32::try_from(num / den).unwrap_or(0)
            })
            .collect();
        scaled
    };

    let mut beats = Vec::with_capacity(cluster_count);
    let mut resolved_member_order = Vec::with_capacity(raw_entry_count);
    let mut total_damage = 0i32;
    let mut total_life_gain = 0i32;
    let mut total_cards_drawn = 0u32;

    for (cluster, duration_ms) in overlay.clusters.into_iter().zip(allocated_ms) {
        total_damage = total_damage.saturating_add(cluster.cumulative_damage);
        total_life_gain = total_life_gain.saturating_add(cluster.cumulative_life_gain);
        total_cards_drawn = total_cards_drawn.saturating_add(cluster.cumulative_cards_drawn);
        resolved_member_order.extend_from_slice(&cluster.member_ids);
        beats.push(CompressedStormBeat {
            rank: cluster.resolves_rank,
            cluster_id: cluster.cluster_id,
            representative_stack_id: cluster.representative_entry.stack_id,
            count: cluster.count,
            duration_ms,
            cumulative_damage: cluster.cumulative_damage,
            cumulative_life_gain: cluster.cumulative_life_gain,
            cumulative_cards_drawn: cluster.cumulative_cards_drawn,
            cumulative_summary: cluster.cumulative_summary,
            member_ids: cluster.member_ids,
        });
    }

    let total_duration_ms = beats
        .iter()
        .map(|beat| beat.duration_ms)
        .fold(0u32, u32::saturating_add);
    let within_duration_budget = if skip_applied {
        total_duration_ms == INSTANT_SKIP_DURATION_MS
    } else {
        total_duration_ms <= max_duration_ms
    };

    let compression_ratio_x100 = if total_duration_ms == 0 {
        if uncompressed_duration_ms == 0 {
            100
        } else {
            uncompressed_duration_ms.saturating_mul(100)
        }
    } else {
        let num = u64::from(uncompressed_duration_ms) * 100;
        u32::try_from(num / u64::from(total_duration_ms)).unwrap_or(u32::MAX)
    };

    // Terminal state digest excludes timing metadata so animated and instant-skip agree bit-for-bit.
    let mut digest_parts = vec![
        format!("raw={raw_entry_count}"),
        format!("clusters={cluster_count}"),
        format!("dmg={total_damage}"),
        format!("life={total_life_gain}"),
        format!("draw={total_cards_drawn}"),
    ];
    for id in &resolved_member_order {
        digest_parts.push(format!("M:{id}"));
    }

    Ok(StormPlaybackPlan {
        playback_mode,
        raw_entry_count,
        cluster_count,
        loop_banner_count,
        uncompressed_duration_ms,
        total_duration_ms,
        max_duration_budget_ms: max_duration_ms,
        compression_ratio_x100,
        skip_applied,
        beats,
        resolved_member_order,
        total_damage,
        total_life_gain,
        total_cards_drawn,
        within_duration_budget,
        final_state_digest: hash_digest(&digest_parts),
    })
}

/// Verifies bit-exact resolution parity between `<= 600 ms` animated compression and `0 ms` skip.
pub fn verify_storm_skip_parity(
    entries_top_down: &[StackVisualEntry],
) -> Result<StormParityVerification, BoardClarityError> {
    let animated = plan_combo_storm(
        entries_top_down,
        StormPlaybackMode::CompressedAnimated,
        MAX_COMBO_STORM_DURATION_MS,
    )?;
    let skipped = plan_combo_storm(
        entries_top_down,
        StormPlaybackMode::InstantSkip,
        MAX_COMBO_STORM_DURATION_MS,
    )?;

    Ok(StormParityVerification {
        animated_duration_ms: animated.total_duration_ms,
        instant_skip_duration_ms: skipped.total_duration_ms,
        animated_digest: animated.final_state_digest,
        instant_skip_digest: skipped.final_state_digest,
        exact_state_parity: animated.final_state_digest == skipped.final_state_digest
            && animated.total_damage == skipped.total_damage
            && animated.total_life_gain == skipped.total_life_gain
            && animated.total_cards_drawn == skipped.total_cards_drawn,
        exact_order_parity: animated.resolved_member_order == skipped.resolved_member_order,
        within_600ms_budget: animated.total_duration_ms <= MAX_COMBO_STORM_DURATION_MS,
        skip_is_zero_ms: skipped.total_duration_ms == INSTANT_SKIP_DURATION_MS,
    })
}
