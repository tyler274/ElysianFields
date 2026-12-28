//! Latency and rating-band widening queue matcher with anti-rematch cooldowns,
//! party-size balance checks, and 4-player Commander pod assembly.

use std::collections::{BTreeMap, BTreeSet};

use ef_net_session_sync::{
    AuthoritativeSyncCoordinator, DEFAULT_SYNC_SPECTATOR_DELAY_TICKS, MIN_SYNC_COMMANDER_SEATS,
    SeatZoneState,
};
use serde::{Deserialize, Serialize};

use crate::error::RankedOpsError;

/// Competitive matchmaking queue format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum QueueFormat {
    /// Ranked 1v1 constructed duel.
    Standard1v1,
    /// Ranked 1v1 Booster Draft league match.
    BoosterDraft,
    /// Ranked 4-player Commander pod.
    CommanderPod4p,
}

/// Regional datacenter buckets used for latency estimation and compatibility audits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RegionCode {
    /// North America East.
    NaEast,
    /// North America West.
    NaWest,
    /// Europe Central.
    EuCentral,
    /// Asia Pacific Tokyo.
    ApTokyo,
}

/// Configuration for rating-band widening, latency caps, cooldowns, and party balance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchmakerConfig {
    /// Starting allowed MMR difference between matched players.
    pub initial_rating_band: i32,
    /// Additional MMR spread granted each widening interval.
    pub band_widen_per_step: i32,
    /// Seconds between widening steps.
    pub widen_interval_secs: u32,
    /// Hard cap on rating band expansion.
    pub max_rating_band: i32,
    /// Starting max ping delta (ms).
    pub initial_latency_ms: u16,
    /// Additional ping allowance granted each widening interval.
    pub latency_widen_per_step_ms: u16,
    /// Hard cap on latency tolerance (ms).
    pub max_latency_ms: u16,
    /// Number of matches before two players may be rematched cleanly.
    pub anti_rematch_cooldown_matches: u32,
    /// Maximum allowed difference in party size for 1v1/pod pairing.
    pub max_party_size_delta: u8,
    /// Maximum allowed party size in queue.
    pub max_party_size: u8,
}

impl Default for MatchmakerConfig {
    fn default() -> Self {
        Self {
            initial_rating_band: 100,
            band_widen_per_step: 50,
            widen_interval_secs: 15,
            max_rating_band: 600,
            initial_latency_ms: 60,
            latency_widen_per_step_ms: 25,
            max_latency_ms: 180,
            anti_rematch_cooldown_matches: 3,
            max_party_size_delta: 1,
            max_party_size: 4,
        }
    }
}

/// Computes the widened rating band allowed after waiting `wait_secs`.
#[must_use]
pub const fn effective_rating_band(wait_secs: u32, config: &MatchmakerConfig) -> i32 {
    let base = if config.initial_rating_band < 0 {
        0
    } else {
        config.initial_rating_band
    };
    let step = if config.band_widen_per_step < 0 {
        0
    } else {
        config.band_widen_per_step
    };
    let cap = if config.max_rating_band < 0 {
        0
    } else {
        config.max_rating_band
    };
    let interval = if config.widen_interval_secs == 0 {
        1
    } else {
        config.widen_interval_secs
    };
    let steps = wait_secs / interval;
    let steps_i32 = if steps > i32::MAX as u32 {
        i32::MAX
    } else {
        steps as i32
    };
    let grown = base.saturating_add(steps_i32.saturating_mul(step));
    if grown > cap { cap } else { grown }
}

/// Computes the widened latency tolerance (ms) allowed after waiting `wait_secs`.
#[must_use]
pub const fn effective_latency_cap_ms(wait_secs: u32, config: &MatchmakerConfig) -> u16 {
    let interval = if config.widen_interval_secs == 0 {
        1
    } else {
        config.widen_interval_secs
    };
    let steps = wait_secs / interval;
    let steps_u16 = if steps > u16::MAX as u32 {
        u16::MAX
    } else {
        steps as u16
    };
    let grown = config
        .initial_latency_ms
        .saturating_add(steps_u16.saturating_mul(config.latency_widen_per_step_ms));
    if grown > config.max_latency_ms {
        config.max_latency_ms
    } else {
        grown
    }
}

/// A player ticket waiting in the matchmaking queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueEntry {
    /// Unique player identifier.
    pub player_id: String,
    /// Optional party identifier when queued with friends.
    pub party_id: Option<String>,
    /// Number of players in the party (`1` for solo queue).
    pub party_size: u8,
    /// Matchmaking rating used for band checks.
    pub rating: i32,
    /// Rating deviation uncertainty.
    pub rd: u32,
    /// Home region code.
    pub region: RegionCode,
    /// Measured round-trip latency (ms).
    pub ping_ms: u16,
    /// Seconds elapsed since entering queue.
    pub wait_secs: u32,
    /// Queue format requested.
    pub format: QueueFormat,
    /// Recent opponent IDs under anti-rematch cooldown.
    pub recent_opponents: BTreeSet<String>,
}

/// Reason two candidate tickets could not be paired on the current tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchRejectionReason {
    /// Queue formats differ.
    FormatMismatch,
    /// Rating gap exceeded widened rating band.
    RatingBandExceeded,
    /// Ping exceeded widened latency cap.
    LatencyExceeded,
    /// Anti-rematch cooldown is active between these players.
    AntiRematchCooldown,
    /// Party size delta exceeded configured balance limit.
    PartySizeImbalance,
}

/// A matched pair or 4-player Commander pod emitted by the queue matcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormedMatch {
    /// Deterministic match identifier.
    pub match_id: String,
    /// Queue format of this match.
    pub format: QueueFormat,
    /// Matched player identifiers.
    pub player_ids: Vec<String>,
    /// Maximum wait time among matched players (seconds).
    pub max_wait_secs: u32,
    /// Rating spread (`max_rating - min_rating`).
    pub rating_spread: i32,
    /// Maximum ping observed among matched players (ms).
    pub max_ping_ms: u16,
    /// Maximum party-size delta across matched seats.
    pub party_size_delta: u8,
    /// Optional authoritative session sync digest for 4-player pods.
    pub sync_checkpoint_checksum: Option<u64>,
}

/// Output produced by a single `MatchmakerQueue::tick_match_1v1` pass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchTickResult {
    /// Matches formed on this tick.
    pub formed_matches: Vec<FormedMatch>,
    /// Remaining queue tickets still waiting.
    pub remaining_count: usize,
    /// Counts of pair rejections by reason observed during this tick.
    pub rejection_counts: BTreeMap<String, u32>,
}

/// Deterministic offline matchmaking queue with anti-rematch cooldown tracking.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MatchmakerQueue {
    /// Active configuration.
    pub config: MatchmakerConfig,
    entries: Vec<QueueEntry>,
    cooldowns: BTreeMap<(String, String), u32>,
    next_match_seq: u64,
}

impl MatchmakerQueue {
    /// Creates an empty matchmaking queue with `config`.
    #[must_use]
    pub fn new(config: MatchmakerConfig) -> Self {
        Self {
            config,
            entries: Vec::new(),
            cooldowns: BTreeMap::new(),
            next_match_seq: 1,
        }
    }

    /// Returns the number of tickets currently waiting.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if no tickets are waiting.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Enqueues a validated player ticket.
    pub fn enqueue(&mut self, entry: QueueEntry) -> Result<(), RankedOpsError> {
        if entry.player_id.trim().is_empty() {
            return Err(RankedOpsError::InvalidQueueEntry {
                player_id: entry.player_id,
                reason: "player_id must not be empty".to_owned(),
            });
        }
        if entry.party_size == 0 || entry.party_size > self.config.max_party_size {
            return Err(RankedOpsError::InvalidPartySize {
                party_id: entry.party_id.unwrap_or_else(|| entry.player_id.clone()),
                size: usize::from(entry.party_size),
                max_size: usize::from(self.config.max_party_size),
            });
        }
        if self.entries.iter().any(|e| e.player_id == entry.player_id) {
            return Err(RankedOpsError::DuplicatePlayer {
                player_id: entry.player_id,
            });
        }
        self.entries.push(entry);
        Ok(())
    }

    /// Advances wait time for every ticket currently in queue.
    pub fn advance_wait(&mut self, secs: u32) {
        for entry in &mut self.entries {
            entry.wait_secs = entry.wait_secs.saturating_add(secs);
        }
    }

    /// Records a completed pairing between `player_a` and `player_b` for cooldown tracking.
    pub fn record_recent_match(&mut self, player_a: &str, player_b: &str) {
        let key = ordered_pair_key(player_a, player_b);
        let _ = self
            .cooldowns
            .insert(key, self.config.anti_rematch_cooldown_matches);
    }

    /// Decrements active anti-rematch cooldowns by one match cycle.
    pub fn decay_cooldowns(&mut self) {
        self.cooldowns.retain(|_, remaining| {
            if *remaining > 1 {
                *remaining -= 1;
                true
            } else {
                false
            }
        });
    }

    fn is_on_cooldown(&self, a: &QueueEntry, b: &QueueEntry) -> bool {
        if a.recent_opponents.contains(&b.player_id) || b.recent_opponents.contains(&a.player_id) {
            return true;
        }
        let key = ordered_pair_key(&a.player_id, &b.player_id);
        self.cooldowns.get(&key).copied().unwrap_or(0) > 0
    }

    /// Checks whether two tickets are compatible under current widened bands and rules.
    pub fn check_pair_compatibility(
        &self,
        a: &QueueEntry,
        b: &QueueEntry,
    ) -> Result<(), MatchRejectionReason> {
        if a.format != b.format {
            return Err(MatchRejectionReason::FormatMismatch);
        }
        if self.is_on_cooldown(a, b) {
            return Err(MatchRejectionReason::AntiRematchCooldown);
        }
        let party_delta = a.party_size.abs_diff(b.party_size);
        if party_delta > self.config.max_party_size_delta {
            return Err(MatchRejectionReason::PartySizeImbalance);
        }
        let wait_anchor = a.wait_secs.max(b.wait_secs);
        let band = effective_rating_band(wait_anchor, &self.config);
        let rating_gap = a.rating.abs_diff(b.rating);
        if band < 0 || rating_gap > band as u32 {
            return Err(MatchRejectionReason::RatingBandExceeded);
        }
        let lat_cap = effective_latency_cap_ms(wait_anchor, &self.config);
        let worst_ping = a.ping_ms.max(b.ping_ms);
        if worst_ping > lat_cap {
            return Err(MatchRejectionReason::LatencyExceeded);
        }
        Ok(())
    }

    /// Runs a deterministic greedy 1v1 matchmaking pass (oldest tickets prioritized).
    pub fn tick_match_1v1(&mut self) -> MatchTickResult {
        self.entries.sort_by(|a, b| {
            b.wait_secs
                .cmp(&a.wait_secs)
                .then(a.player_id.cmp(&b.player_id))
        });

        let mut matched = vec![false; self.entries.len()];
        let mut formed_matches = Vec::new();
        let mut rejection_counts: BTreeMap<String, u32> = BTreeMap::new();

        for i in 0..self.entries.len() {
            if matched[i] || self.entries[i].format == QueueFormat::CommanderPod4p {
                continue;
            }
            let mut best_partner: Option<(usize, u32)> = None;
            for (j, &is_matched) in matched.iter().enumerate().skip(i + 1) {
                if is_matched || self.entries[j].format == QueueFormat::CommanderPod4p {
                    continue;
                }
                match self.check_pair_compatibility(&self.entries[i], &self.entries[j]) {
                    Ok(()) => {
                        let gap = self.entries[i].rating.abs_diff(self.entries[j].rating);
                        if best_partner.is_none_or(|(_, best_gap)| gap < best_gap) {
                            best_partner = Some((j, gap));
                        }
                    }
                    Err(reason) => {
                        let key = format!("{reason:?}");
                        *rejection_counts.entry(key).or_insert(0) += 1;
                    }
                }
            }

            if let Some((j, _)) = best_partner {
                matched[i] = true;
                matched[j] = true;
                let a = &self.entries[i];
                let b = &self.entries[j];
                let match_id = format!("match-{:06}", self.next_match_seq);
                self.next_match_seq += 1;
                let rating_spread = a
                    .rating
                    .max(b.rating)
                    .saturating_sub(a.rating.min(b.rating));
                formed_matches.push(FormedMatch {
                    match_id,
                    format: a.format,
                    player_ids: vec![a.player_id.clone(), b.player_id.clone()],
                    max_wait_secs: a.wait_secs.max(b.wait_secs),
                    rating_spread,
                    max_ping_ms: a.ping_ms.max(b.ping_ms),
                    party_size_delta: a.party_size.abs_diff(b.party_size),
                    sync_checkpoint_checksum: None,
                });
            }
        }

        let mut newly_recorded: Vec<(String, String)> = Vec::new();
        for m in &formed_matches {
            newly_recorded.push((m.player_ids[0].clone(), m.player_ids[1].clone()));
        }
        for (a, b) in newly_recorded {
            self.record_recent_match(&a, &b);
        }

        let mut kept = Vec::with_capacity(self.entries.len());
        for (idx, entry) in self.entries.drain(..).enumerate() {
            if !matched[idx] {
                kept.push(entry);
            }
        }
        self.entries = kept;

        MatchTickResult {
            formed_matches,
            remaining_count: self.entries.len(),
            rejection_counts,
        }
    }

    /// Assembles 4-player Commander pods and validates authoritative session sync initialization
    /// via `ef-net-session-sync`.
    pub fn tick_match_commander_pod(&mut self) -> Result<MatchTickResult, RankedOpsError> {
        self.entries.sort_by(|a, b| {
            b.wait_secs
                .cmp(&a.wait_secs)
                .then(a.player_id.cmp(&b.player_id))
        });

        let mut matched = vec![false; self.entries.len()];
        let mut formed_matches = Vec::new();
        let mut rejection_counts: BTreeMap<String, u32> = BTreeMap::new();

        for i in 0..self.entries.len() {
            if matched[i] || self.entries[i].format != QueueFormat::CommanderPod4p {
                continue;
            }
            let mut pod_indices = vec![i];
            for (j, &is_matched) in matched.iter().enumerate().skip(i + 1) {
                if pod_indices.len() == MIN_SYNC_COMMANDER_SEATS {
                    break;
                }
                if is_matched || self.entries[j].format != QueueFormat::CommanderPod4p {
                    continue;
                }
                let mut compatible = true;
                for &existing in &pod_indices {
                    if let Err(reason) =
                        self.check_pair_compatibility(&self.entries[existing], &self.entries[j])
                    {
                        let key = format!("{reason:?}");
                        *rejection_counts.entry(key).or_insert(0) += 1;
                        compatible = false;
                        break;
                    }
                }
                if compatible {
                    pod_indices.push(j);
                }
            }

            if pod_indices.len() == MIN_SYNC_COMMANDER_SEATS {
                for &idx in &pod_indices {
                    matched[idx] = true;
                }
                let pod_entries: Vec<&QueueEntry> =
                    pod_indices.iter().map(|&idx| &self.entries[idx]).collect();
                let match_id = format!("pod-{:06}", self.next_match_seq);
                self.next_match_seq += 1;

                // Validate authoritative sync session initialization for this 4p pod.
                let seats: Vec<SeatZoneState> = pod_entries
                    .iter()
                    .enumerate()
                    .map(|(seat_idx, e)| SeatZoneState::new(seat_idx, e.player_id.clone()))
                    .collect();
                let mut coord = AuthoritativeSyncCoordinator::new(
                    match_id.clone(),
                    seats,
                    DEFAULT_SYNC_SPECTATOR_DELAY_TICKS,
                    2,
                )?;
                let _ = coord.emit_full_checkpoint()?;
                let checksum = coord.authoritative_checksum();

                let min_rating = pod_entries.iter().map(|e| e.rating).min().unwrap_or(0);
                let max_rating = pod_entries.iter().map(|e| e.rating).max().unwrap_or(0);
                let min_party = pod_entries.iter().map(|e| e.party_size).min().unwrap_or(1);
                let max_party = pod_entries.iter().map(|e| e.party_size).max().unwrap_or(1);
                let max_wait_secs = pod_entries.iter().map(|e| e.wait_secs).max().unwrap_or(0);
                let max_ping_ms = pod_entries.iter().map(|e| e.ping_ms).max().unwrap_or(0);

                formed_matches.push(FormedMatch {
                    match_id,
                    format: QueueFormat::CommanderPod4p,
                    player_ids: pod_entries.iter().map(|e| e.player_id.clone()).collect(),
                    max_wait_secs,
                    rating_spread: max_rating.saturating_sub(min_rating),
                    max_ping_ms,
                    party_size_delta: max_party - min_party,
                    sync_checkpoint_checksum: Some(checksum),
                });
            }
        }

        for m in &formed_matches {
            for a_idx in 0..m.player_ids.len() {
                for b_idx in (a_idx + 1)..m.player_ids.len() {
                    self.record_recent_match(&m.player_ids[a_idx], &m.player_ids[b_idx]);
                }
            }
        }

        let mut kept = Vec::with_capacity(self.entries.len());
        for (idx, entry) in self.entries.drain(..).enumerate() {
            if !matched[idx] {
                kept.push(entry);
            }
        }
        self.entries = kept;

        Ok(MatchTickResult {
            formed_matches,
            remaining_count: self.entries.len(),
            rejection_counts,
        })
    }
}

fn ordered_pair_key(a: &str, b: &str) -> (String, String) {
    if a <= b {
        (a.to_owned(), b.to_owned())
    } else {
        (b.to_owned(), a.to_owned())
    }
}
