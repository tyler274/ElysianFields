//! Offline season telemetry rollup: queue wait p50/p95, mirror-match rate,
//! color/archetype win-rate bounds, latency tail, and anomaly flags.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::RankedOpsError;
use crate::matchmaker::QueueFormat;

/// Single completed ranked match telemetry sample.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchTelemetryRecord {
    /// Unique match identifier.
    pub match_id: String,
    /// Ranked format played.
    pub format: QueueFormat,
    /// Queue wait duration before pairing (seconds).
    pub queue_wait_secs: u32,
    /// Winning deck archetype label.
    pub winner_archetype: String,
    /// Losing deck archetype label.
    pub loser_archetype: String,
    /// Winning deck color identity label (e.g. `"UW"`, `"BR"`, `"G"`).
    pub winner_colors: String,
    /// Losing deck color identity label.
    pub loser_colors: String,
    /// Whether both decks shared the same archetype.
    pub mirror_match: bool,
    /// Total match duration (seconds).
    pub duration_secs: u32,
    /// Peak observed match latency (ms).
    pub latency_ms: u16,
}

/// Thresholds driving balance and health anomaly flags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryThresholds {
    /// Maximum healthy p95 queue wait (seconds).
    pub max_queue_wait_p95_secs: u32,
    /// Maximum healthy mirror-match rate in basis points (`2500` = `25%`).
    pub max_mirror_match_rate_bps: u32,
    /// Minimum healthy group win rate in basis points (`4000` = `40%`).
    pub min_win_rate_bps: u32,
    /// Maximum healthy group win rate in basis points (`6000` = `60%`).
    pub max_win_rate_bps: u32,
    /// Minimum games required before enforcing win-rate bounds on a color/archetype.
    pub min_sample_size: u32,
    /// Maximum healthy p95 latency (ms).
    pub max_latency_p95_ms: u16,
    /// Minimum expected average match duration (seconds).
    pub min_avg_duration_secs: u32,
    /// Maximum expected average match duration (seconds).
    pub max_avg_duration_secs: u32,
}

impl Default for TelemetryThresholds {
    fn default() -> Self {
        Self {
            max_queue_wait_p95_secs: 90,
            max_mirror_match_rate_bps: 2_500,
            min_win_rate_bps: 4_000,
            max_win_rate_bps: 6_000,
            min_sample_size: 4,
            max_latency_p95_ms: 150,
            min_avg_duration_secs: 180,
            max_avg_duration_secs: 1_800,
        }
    }
}

/// Aggregated win-rate entry for a color identity or archetype.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupWinRate {
    /// Color identity or archetype key.
    pub key: String,
    /// Total wins recorded.
    pub wins: u32,
    /// Total losses recorded.
    pub losses: u32,
    /// Total non-mirror games evaluated (`wins + losses`).
    pub games: u32,
    /// Win rate in basis points (`0..=10_000`).
    pub win_rate_bps: u32,
    /// `true` iff sample is below threshold or within `[min_win_rate_bps, max_win_rate_bps]`.
    pub within_bounds: bool,
}

/// Anomaly emitted when a telemetry metric crosses operational bounds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TelemetryAnomaly {
    /// Queue wait p95 exceeded operational target.
    QueueWaitP95Spike {
        /// Observed p95 wait (seconds).
        observed_secs: u32,
        /// Configured ceiling (seconds).
        limit_secs: u32,
    },
    /// Mirror-match frequency exceeded operational diversity ceiling.
    HighMirrorMatchRate {
        /// Observed mirror rate in bps.
        observed_bps: u32,
        /// Configured ceiling in bps.
        limit_bps: u32,
    },
    /// A color identity fell outside acceptable win-rate bounds.
    ColorWinRateOutOfBounds {
        /// Color identity key.
        color: String,
        /// Observed win rate in bps.
        win_rate_bps: u32,
        /// Games sampled.
        games: u32,
    },
    /// An archetype fell outside acceptable win-rate bounds.
    ArchetypeWinRateOutOfBounds {
        /// Archetype key.
        archetype: String,
        /// Observed win rate in bps.
        win_rate_bps: u32,
        /// Games sampled.
        games: u32,
    },
    /// Match latency tail exceeded operational ceiling.
    HighLatencyTail {
        /// Observed p95 latency (ms).
        observed_ms: u16,
        /// Configured ceiling (ms).
        limit_ms: u16,
    },
    /// Average match duration fell outside healthy pacing bounds.
    AbnormalMatchDuration {
        /// Observed average duration (seconds).
        avg_secs: u32,
    },
}

/// Offline season telemetry rollup report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeasonTelemetryReport {
    /// Season ordinal summarized.
    pub season: u32,
    /// Total completed matches ingested.
    pub total_matches: usize,
    /// Median queue wait time (seconds).
    pub queue_wait_p50_secs: u32,
    /// 95th percentile queue wait time (seconds).
    pub queue_wait_p95_secs: u32,
    /// Number of mirror matches recorded.
    pub mirror_match_count: u32,
    /// Mirror-match rate in basis points (`0..=10_000`).
    pub mirror_match_rate_bps: u32,
    /// Mean match latency (ms).
    pub avg_latency_ms: u32,
    /// 95th percentile match latency (ms).
    pub latency_p95_ms: u16,
    /// Mean match duration (seconds).
    pub avg_duration_secs: u32,
    /// Per-color win-rate breakdown (mirror matches excluded from W/L distortion).
    pub color_win_rates: Vec<GroupWinRate>,
    /// Per-archetype win-rate breakdown (mirror matches excluded from W/L distortion).
    pub archetype_win_rates: Vec<GroupWinRate>,
    /// Operational anomalies detected across the dataset.
    pub anomalies: Vec<TelemetryAnomaly>,
    /// `true` iff `anomalies` is empty.
    pub healthy: bool,
}

/// Exact integer nearest-rank percentile on a non-empty ascending slice.
#[must_use]
pub fn compute_percentile_u32(sorted: &[u32], percentile: u8) -> u32 {
    if sorted.is_empty() {
        return 0;
    }
    let p = u64::from(percentile.clamp(1, 100));
    let n = sorted.len() as u64;
    let rank = (p * n).div_ceil(100).max(1) as usize;
    sorted[(rank - 1).min(sorted.len() - 1)]
}

fn build_group_win_rates(
    tallies: BTreeMap<String, (u32, u32)>,
    thresholds: &TelemetryThresholds,
) -> Vec<GroupWinRate> {
    tallies
        .into_iter()
        .map(|(key, (wins, losses))| {
            let games = wins.saturating_add(losses);
            let win_rate_bps = if games == 0 {
                5_000
            } else {
                ((u64::from(wins) * 10_000) / u64::from(games)) as u32
            };
            let within_bounds = games < thresholds.min_sample_size
                || (win_rate_bps >= thresholds.min_win_rate_bps
                    && win_rate_bps <= thresholds.max_win_rate_bps);
            GroupWinRate {
                key,
                wins,
                losses,
                games,
                win_rate_bps,
                within_bounds,
            }
        })
        .collect()
}

/// Aggregates match records into a deterministic offline season telemetry report.
pub fn rollup_season_telemetry(
    season: u32,
    records: &[MatchTelemetryRecord],
    thresholds: &TelemetryThresholds,
) -> Result<SeasonTelemetryReport, RankedOpsError> {
    if records.is_empty() {
        return Err(RankedOpsError::EmptyTelemetryInput);
    }

    let mut waits = Vec::with_capacity(records.len());
    let mut latencies = Vec::with_capacity(records.len());
    let mut sum_latency = 0_u64;
    let mut sum_duration = 0_u64;
    let mut mirror_match_count = 0_u32;
    let mut color_tallies: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    let mut archetype_tallies: BTreeMap<String, (u32, u32)> = BTreeMap::new();

    for rec in records {
        if rec.match_id.trim().is_empty() {
            return Err(RankedOpsError::InvalidTelemetryRecord {
                detail: "match_id must not be empty".to_owned(),
            });
        }
        if rec.winner_archetype.trim().is_empty() || rec.loser_archetype.trim().is_empty() {
            return Err(RankedOpsError::InvalidTelemetryRecord {
                detail: format!("empty archetype label in match `{}`", rec.match_id),
            });
        }
        waits.push(rec.queue_wait_secs);
        latencies.push(u32::from(rec.latency_ms));
        sum_latency += u64::from(rec.latency_ms);
        sum_duration += u64::from(rec.duration_secs);

        if rec.mirror_match {
            mirror_match_count = mirror_match_count.saturating_add(1);
        } else {
            color_tallies
                .entry(rec.winner_colors.clone())
                .or_insert((0, 0))
                .0 += 1;
            color_tallies
                .entry(rec.loser_colors.clone())
                .or_insert((0, 0))
                .1 += 1;
            archetype_tallies
                .entry(rec.winner_archetype.clone())
                .or_insert((0, 0))
                .0 += 1;
            archetype_tallies
                .entry(rec.loser_archetype.clone())
                .or_insert((0, 0))
                .1 += 1;
        }
    }

    waits.sort_unstable();
    latencies.sort_unstable();

    let total_matches = records.len();
    let queue_wait_p50_secs = compute_percentile_u32(&waits, 50);
    let queue_wait_p95_secs = compute_percentile_u32(&waits, 95);
    let latency_p95_ms = compute_percentile_u32(&latencies, 95).min(u32::from(u16::MAX)) as u16;
    let avg_latency_ms = (sum_latency / total_matches as u64) as u32;
    let avg_duration_secs = (sum_duration / total_matches as u64) as u32;
    let mirror_match_rate_bps =
        ((u64::from(mirror_match_count) * 10_000) / total_matches as u64) as u32;

    let color_win_rates = build_group_win_rates(color_tallies, thresholds);
    let archetype_win_rates = build_group_win_rates(archetype_tallies, thresholds);

    let mut anomalies = Vec::new();
    if queue_wait_p95_secs > thresholds.max_queue_wait_p95_secs {
        anomalies.push(TelemetryAnomaly::QueueWaitP95Spike {
            observed_secs: queue_wait_p95_secs,
            limit_secs: thresholds.max_queue_wait_p95_secs,
        });
    }
    if mirror_match_rate_bps > thresholds.max_mirror_match_rate_bps {
        anomalies.push(TelemetryAnomaly::HighMirrorMatchRate {
            observed_bps: mirror_match_rate_bps,
            limit_bps: thresholds.max_mirror_match_rate_bps,
        });
    }
    if latency_p95_ms > thresholds.max_latency_p95_ms {
        anomalies.push(TelemetryAnomaly::HighLatencyTail {
            observed_ms: latency_p95_ms,
            limit_ms: thresholds.max_latency_p95_ms,
        });
    }
    if avg_duration_secs < thresholds.min_avg_duration_secs
        || avg_duration_secs > thresholds.max_avg_duration_secs
    {
        anomalies.push(TelemetryAnomaly::AbnormalMatchDuration {
            avg_secs: avg_duration_secs,
        });
    }
    for group in &color_win_rates {
        if !group.within_bounds {
            anomalies.push(TelemetryAnomaly::ColorWinRateOutOfBounds {
                color: group.key.clone(),
                win_rate_bps: group.win_rate_bps,
                games: group.games,
            });
        }
    }
    for group in &archetype_win_rates {
        if !group.within_bounds {
            anomalies.push(TelemetryAnomaly::ArchetypeWinRateOutOfBounds {
                archetype: group.key.clone(),
                win_rate_bps: group.win_rate_bps,
                games: group.games,
            });
        }
    }

    let healthy = anomalies.is_empty();
    Ok(SeasonTelemetryReport {
        season,
        total_matches,
        queue_wait_p50_secs,
        queue_wait_p95_secs,
        mirror_match_count,
        mirror_match_rate_bps,
        avg_latency_ms,
        latency_p95_ms,
        avg_duration_secs,
        color_win_rates,
        archetype_win_rates,
        anomalies,
        healthy,
    })
}
