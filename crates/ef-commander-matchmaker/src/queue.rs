//! Deterministic Bracket 1-5 Commander pod & format matchmaking queue.

use crate::types::{
    BPS_SCALE, MatchFormat, MatchedPod, MatchmakerError, PodBalanceScore, QueueEntry,
    assess_rule0_compatibility, fnv1a_64, fnv1a_64_hex,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Tuning parameters governing wait-time relaxation and balance weighting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchmakerConfig {
    /// Base maximum Elo spread between highest and lowest player before expansion.
    pub base_max_elo_spread: i32,
    /// Additional allowed Elo spread per queue tick waited by the oldest player.
    pub elo_expand_per_tick: i32,
    /// Hard upper bound on allowed Elo spread even after long waits.
    pub hard_max_elo_spread: i32,
    /// Ticks waited before exact Rule-0 tag equality relaxes to conflict-free overlap.
    pub rule0_expand_ticks: u32,
    /// Ticks waited before opted-in players allow adjacent (`+/- 1`) bracket pods.
    pub bracket_expand_ticks: u32,
    /// Minimum Rule-0 Jaccard overlap (bps) required once tag matching relaxes.
    pub relaxed_min_rule0_overlap_bps: u32,
}

impl Default for MatchmakerConfig {
    fn default() -> Self {
        Self {
            base_max_elo_spread: 250,
            elo_expand_per_tick: 50,
            hard_max_elo_spread: 800,
            rule0_expand_ticks: 3,
            bracket_expand_ticks: 5,
            relaxed_min_rule0_overlap_bps: 0,
        }
    }
}

impl MatchmakerConfig {
    /// Validates configuration invariants.
    pub fn validate(&self) -> Result<(), MatchmakerError> {
        if self.base_max_elo_spread < 0 {
            return Err(MatchmakerError::InvalidConfig(
                "base_max_elo_spread must be non-negative".to_string(),
            ));
        }
        if self.elo_expand_per_tick < 0 {
            return Err(MatchmakerError::InvalidConfig(
                "elo_expand_per_tick must be non-negative".to_string(),
            ));
        }
        if self.hard_max_elo_spread < self.base_max_elo_spread {
            return Err(MatchmakerError::InvalidConfig(
                "hard_max_elo_spread must be >= base_max_elo_spread".to_string(),
            ));
        }
        if self.relaxed_min_rule0_overlap_bps > BPS_SCALE {
            return Err(MatchmakerError::InvalidConfig(
                "relaxed_min_rule0_overlap_bps must be <= 10000".to_string(),
            ));
        }
        Ok(())
    }

    /// Computes effective allowed Elo spread for a candidate pod's oldest wait time.
    #[must_use]
    pub fn allowed_elo_spread(&self, max_wait_ticks: u32) -> i32 {
        let expansion = i64::from(self.elo_expand_per_tick) * i64::from(max_wait_ticks);
        let total = i64::from(self.base_max_elo_spread).saturating_add(expansion);
        total.min(i64::from(self.hard_max_elo_spread)) as i32
    }
}

/// Deterministic matchmaking queue supporting Commander Bracket 1-5 pods and 1v1 formats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchmakerQueue {
    config: MatchmakerConfig,
    entries: BTreeMap<String, QueueEntry>,
    next_pod_seq: u64,
}

impl Default for MatchmakerQueue {
    fn default() -> Self {
        Self::new(MatchmakerConfig::default()).expect("default config is valid")
    }
}

impl MatchmakerQueue {
    /// Creates an empty queue with the given validated configuration.
    pub fn new(config: MatchmakerConfig) -> Result<Self, MatchmakerError> {
        config.validate()?;
        Ok(Self {
            config,
            entries: BTreeMap::new(),
            next_pod_seq: 1,
        })
    }

    /// Returns the active matchmaking configuration.
    #[must_use]
    pub const fn config(&self) -> &MatchmakerConfig {
        &self.config
    }

    /// Number of players currently waiting in the queue.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the queue has no waiting players.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Read-only view of queued players ordered deterministically by `player_id`.
    #[must_use]
    pub fn entries(&self) -> Vec<&QueueEntry> {
        self.entries.values().collect()
    }

    /// Enqueues a player after checking non-empty ID and uniqueness.
    pub fn enqueue(&mut self, entry: QueueEntry) -> Result<(), MatchmakerError> {
        if entry.player_id.trim().is_empty() {
            return Err(MatchmakerError::EmptyPlayerId);
        }
        if self.entries.contains_key(&entry.player_id) {
            return Err(MatchmakerError::DuplicatePlayer(entry.player_id));
        }
        self.entries.insert(entry.player_id.clone(), entry);
        Ok(())
    }

    /// Removes and returns a queued player by identifier.
    pub fn dequeue(&mut self, player_id: &str) -> Result<QueueEntry, MatchmakerError> {
        self.entries
            .remove(player_id)
            .ok_or_else(|| MatchmakerError::UnknownPlayer(player_id.to_string()))
    }

    /// Advances `wait_ticks` for every waiting player by `ticks`.
    pub fn advance_ticks(&mut self, ticks: u32) {
        for entry in self.entries.values_mut() {
            entry.wait_ticks = entry.wait_ticks.saturating_add(ticks);
        }
    }

    /// Forms all currently eligible fair pods across every queued format.
    ///
    /// Pass 1 strictly prefers identical bracket, exact Rule-0 tag match, and base Elo window.
    /// Pass 2 allows conflict-free relaxed Rule-0 overlap for pods that waited long enough.
    /// Pass 3 allows adjacent (`+/- 1`) bracket pods when every member opted in and waited long enough.
    pub fn match_pods(&mut self) -> Vec<MatchedPod> {
        let mut formed = Vec::new();
        let formats: BTreeSet<MatchFormat> = self.entries.values().map(|e| e.format).collect();

        for format in formats {
            let pod_size = format.pod_size();
            for phase in [
                MatchPhase::Strict,
                MatchPhase::RelaxedRule0,
                MatchPhase::AdjacentBracket,
            ] {
                while let Some(pod) = self.extract_best_pod(format, pod_size, phase) {
                    formed.push(pod);
                }
            }
        }
        formed
    }

    /// Forms pods only for the specified format and leaves all other formats untouched.
    pub fn match_format_pods(&mut self, format: MatchFormat) -> Vec<MatchedPod> {
        let mut formed = Vec::new();
        let pod_size = format.pod_size();
        for phase in [
            MatchPhase::Strict,
            MatchPhase::RelaxedRule0,
            MatchPhase::AdjacentBracket,
        ] {
            while let Some(pod) = self.extract_best_pod(format, pod_size, phase) {
                formed.push(pod);
            }
        }
        formed
    }

    /// Lossless JSON snapshot of the queue state.
    pub fn to_json(&self) -> Result<String, MatchmakerError> {
        serde_json::to_string_pretty(self)
            .map_err(|err| MatchmakerError::JsonError(err.to_string()))
    }

    /// Restores a queue from its JSON snapshot and re-validates config invariants.
    pub fn from_json(json: &str) -> Result<Self, MatchmakerError> {
        let queue: Self = serde_json::from_str(json)
            .map_err(|err| MatchmakerError::JsonError(err.to_string()))?;
        queue.config.validate()?;
        Ok(queue)
    }

    /// Deterministic 64-bit FNV-1a digest of the canonical queue snapshot.
    #[must_use]
    pub fn digest_fnv1a64(&self) -> u64 {
        let json = serde_json::to_string(self).unwrap_or_default();
        fnv1a_64(json.as_bytes())
    }

    /// Hex-encoded 64-bit FNV-1a digest of the queue snapshot.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        let json = serde_json::to_string(self).unwrap_or_default();
        fnv1a_64_hex(json.as_bytes())
    }

    fn extract_best_pod(
        &mut self,
        format: MatchFormat,
        pod_size: usize,
        phase: MatchPhase,
    ) -> Option<MatchedPod> {
        let mut candidates: Vec<QueueEntry> = self
            .entries
            .values()
            .filter(|e| e.format == format)
            .cloned()
            .collect();
        if candidates.len() < pod_size {
            return None;
        }

        // Prioritize longest-waiting players first, then deterministic bracket/Elo/id order.
        candidates.sort_by(|a, b| {
            b.wait_ticks
                .cmp(&a.wait_ticks)
                .then_with(|| a.bracket.cmp(&b.bracket))
                .then_with(|| a.elo.cmp(&b.elo))
                .then_with(|| a.player_id.cmp(&b.player_id))
        });

        let mut best: Option<(PodBalanceScore, Vec<QueueEntry>, BTreeSet<String>)> = None;

        for (anchor_idx, anchor) in candidates.iter().enumerate() {
            if phase == MatchPhase::AdjacentBracket && !anchor.allow_adjacent_bracket {
                continue;
            }
            if phase == MatchPhase::AdjacentBracket
                && anchor.wait_ticks < self.config.bracket_expand_ticks
            {
                continue;
            }
            if phase == MatchPhase::RelaxedRule0
                && anchor.wait_ticks < self.config.rule0_expand_ticks
            {
                continue;
            }

            let mut pool: Vec<&QueueEntry> = candidates
                .iter()
                .enumerate()
                .filter(|(idx, entry)| {
                    *idx != anchor_idx && self.pair_eligible(anchor, entry, phase)
                })
                .map(|(_, entry)| entry)
                .collect();

            if pool.len() < pod_size - 1 {
                continue;
            }

            // Rank compatible peers by bracket match, tag overlap, Elo proximity, wait ticks, id.
            pool.sort_by(|a, b| {
                let score_a = peer_rank_key(anchor, a);
                let score_b = peer_rank_key(anchor, b);
                score_b
                    .cmp(&score_a)
                    .then_with(|| a.player_id.cmp(&b.player_id))
            });

            let mut chosen = vec![anchor.clone()];
            for peer in pool {
                if chosen.len() == pod_size {
                    break;
                }
                if self.can_join_pod(&chosen, peer, phase) {
                    chosen.push(peer.clone());
                }
            }
            if chosen.len() != pod_size {
                continue;
            }

            let Some((balance, shared_tags)) = self.evaluate_pod(&chosen, phase) else {
                continue;
            };

            let replace = match &best {
                None => true,
                Some((prev_score, prev_players, _)) => {
                    balance.overall_bps > prev_score.overall_bps
                        || (balance.overall_bps == prev_score.overall_bps
                            && pod_player_ids(&chosen) < pod_player_ids(prev_players))
                }
            };
            if replace {
                best = Some((balance, chosen, shared_tags));
            }
        }

        let (balance, mut players, shared_rule0_tags) = best?;
        players.sort_by(|a, b| a.player_id.cmp(&b.player_id));
        for player in &players {
            let _ = self.entries.remove(&player.player_id);
        }

        let anchor_bracket = players.iter().map(|p| p.bracket).min().unwrap_or(1);
        let pod_id = format!("pod-{:04}", self.next_pod_seq);
        self.next_pod_seq = self.next_pod_seq.saturating_add(1);

        Some(MatchedPod {
            pod_id,
            format,
            anchor_bracket,
            players,
            shared_rule0_tags,
            balance,
        })
    }

    fn pair_eligible(&self, a: &QueueEntry, b: &QueueEntry, phase: MatchPhase) -> bool {
        let bracket_diff = a.bracket.abs_diff(b.bracket);
        match phase {
            MatchPhase::Strict => bracket_diff == 0 && a.rule0_tags == b.rule0_tags,
            MatchPhase::RelaxedRule0 => {
                if bracket_diff != 0 {
                    return false;
                }
                let assessment = assess_rule0_compatibility(&[&a.rule0_tags, &b.rule0_tags]);
                assessment.compatible
                    && assessment.overlap_bps >= self.config.relaxed_min_rule0_overlap_bps
            }
            MatchPhase::AdjacentBracket => {
                if bracket_diff > 1 || !a.allow_adjacent_bracket || !b.allow_adjacent_bracket {
                    return false;
                }
                let assessment = assess_rule0_compatibility(&[&a.rule0_tags, &b.rule0_tags]);
                assessment.compatible
                    && assessment.overlap_bps >= self.config.relaxed_min_rule0_overlap_bps
            }
        }
    }

    fn can_join_pod(&self, pod: &[QueueEntry], candidate: &QueueEntry, phase: MatchPhase) -> bool {
        pod.iter()
            .all(|member| self.pair_eligible(member, candidate, phase))
    }

    fn evaluate_pod(
        &self,
        players: &[QueueEntry],
        phase: MatchPhase,
    ) -> Option<(PodBalanceScore, BTreeSet<String>)> {
        let min_b = players.iter().map(|p| p.bracket).min()?;
        let max_b = players.iter().map(|p| p.bracket).max()?;
        let bracket_spread = max_b.saturating_sub(min_b);

        let min_elo = players.iter().map(|p| p.elo).min()?;
        let max_elo = players.iter().map(|p| p.elo).max()?;
        let elo_spread = max_elo.saturating_sub(min_elo);

        let max_wait = players.iter().map(|p| p.wait_ticks).max().unwrap_or(0);
        let allowed_elo = match phase {
            MatchPhase::Strict => self.config.base_max_elo_spread,
            MatchPhase::RelaxedRule0 | MatchPhase::AdjacentBracket => {
                self.config.allowed_elo_spread(max_wait)
            }
        };
        if elo_spread > allowed_elo {
            return None;
        }

        let tag_refs: Vec<&BTreeSet<String>> = players.iter().map(|p| &p.rule0_tags).collect();
        let assessment = assess_rule0_compatibility(&tag_refs);
        if !assessment.compatible {
            return None;
        }

        match phase {
            MatchPhase::Strict => {
                if bracket_spread != 0 || !assessment.exact_match {
                    return None;
                }
            }
            MatchPhase::RelaxedRule0 => {
                if bracket_spread != 0
                    || max_wait < self.config.rule0_expand_ticks
                    || assessment.overlap_bps < self.config.relaxed_min_rule0_overlap_bps
                {
                    return None;
                }
            }
            MatchPhase::AdjacentBracket => {
                if bracket_spread > 1
                    || max_wait < self.config.bracket_expand_ticks
                    || !players.iter().all(|p| p.allow_adjacent_bracket)
                    || assessment.overlap_bps < self.config.relaxed_min_rule0_overlap_bps
                {
                    return None;
                }
            }
        }

        let bracket_match_bps = match bracket_spread {
            0 => BPS_SCALE,
            1 => 7_500,
            _ => 2_500,
        };

        let hard_elo = self.config.hard_max_elo_spread.max(1) as u64;
        let elo_penalty =
            ((elo_spread as u64) * u64::from(BPS_SCALE) / hard_elo).min(u64::from(BPS_SCALE));
        let elo_balance_bps = BPS_SCALE.saturating_sub(elo_penalty as u32);

        let rule0_overlap_bps = assessment.overlap_bps;
        let wait_fairness_bps = (max_wait.saturating_mul(1_000)).min(BPS_SCALE);

        // Weighted average: bracket 35%, Elo 30%, Rule-0 25%, wait fairness 10%.
        let overall_bps = ((u64::from(bracket_match_bps) * 35
            + u64::from(elo_balance_bps) * 30
            + u64::from(rule0_overlap_bps) * 25
            + u64::from(wait_fairness_bps) * 10)
            / 100) as u32;

        Some((
            PodBalanceScore {
                overall_bps,
                bracket_match_bps,
                elo_balance_bps,
                rule0_overlap_bps,
                wait_fairness_bps,
                bracket_spread,
                elo_spread,
                expanded_bracket: bracket_spread > 0,
                relaxed_rule0: !assessment.exact_match,
            },
            assessment.shared_tags,
        ))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MatchPhase {
    Strict,
    RelaxedRule0,
    AdjacentBracket,
}

fn peer_rank_key(anchor: &QueueEntry, peer: &QueueEntry) -> (u32, u32, i64, u32) {
    let bracket_score = if anchor.bracket == peer.bracket {
        2
    } else if anchor.bracket.abs_diff(peer.bracket) == 1 {
        1
    } else {
        0
    };
    let overlap = assess_rule0_compatibility(&[&anchor.rule0_tags, &peer.rule0_tags]).overlap_bps;
    let elo_closeness = -(i64::from(anchor.elo) - i64::from(peer.elo)).abs();
    (bracket_score, overlap, elo_closeness, peer.wait_ticks)
}

fn pod_player_ids(players: &[QueueEntry]) -> Vec<&str> {
    let mut ids: Vec<&str> = players.iter().map(|p| p.player_id.as_str()).collect();
    ids.sort_unstable();
    ids
}
