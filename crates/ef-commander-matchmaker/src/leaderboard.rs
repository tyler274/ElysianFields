//! Integer-math pairwise multiplayer Elo rating engine and season leaderboard.

use crate::types::{BPS_SCALE, MatchmakerError, fnv1a_64, fnv1a_64_hex};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Logistic expected score `1 / (1 + 10^(d / 400))` in basis points for `d = 0..=1200` step 50.
const EXPECTED_SCORE_TABLE_BPS: [i32; 25] = [
    5000, 4285, 3599, 2966, 2403, 1917, 1510, 1177, 909, 698, 532, 405, 307, 232, 175, 132, 99, 74,
    56, 42, 32, 24, 18, 13, 10,
];

/// Seasonal tier badge mapped deterministically from Elo rating.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SeasonTier {
    /// Entry tier (`< 1200`).
    Trailblazer,
    /// Developing competitor (`1200..=1399`).
    Silver,
    /// Solid contender (`1400..=1599`).
    Gold,
    /// Veteran strategist (`1600..=1799`).
    Nameless,
    /// High-ranked specialist (`1800..=1999`).
    Emanator,
    /// Apex rating tier (`>= 2000`).
    Aeon,
}

impl SeasonTier {
    /// Maps an integer Elo rating to its seasonal tier badge.
    #[must_use]
    pub const fn from_elo(elo: i32) -> Self {
        if elo >= 2_000 {
            Self::Aeon
        } else if elo >= 1_800 {
            Self::Emanator
        } else if elo >= 1_600 {
            Self::Nameless
        } else if elo >= 1_400 {
            Self::Gold
        } else if elo >= 1_200 {
            Self::Silver
        } else {
            Self::Trailblazer
        }
    }

    /// Display label for the badge.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Trailblazer => "Trailblazer",
            Self::Silver => "Silver",
            Self::Gold => "Gold",
            Self::Nameless => "Nameless",
            Self::Emanator => "Emanator",
            Self::Aeon => "Aeon",
        }
    }
}

/// Configuration for integer-math Elo updates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EloConfig {
    /// Initial rating assigned to newly registered players.
    pub default_elo: i32,
    /// K-factor for 1v1 matches (equal-rated win yields `+k/2`, `-k/2`).
    pub duel_k_factor: i32,
    /// K-factor for multiplayer pods (`>= 3` players; 48 yields `+24/-8/-8/-8` on equal 4p pod).
    pub multiplayer_k_factor: i32,
    /// Minimum rating floor enforced after decay (match updates preserve strict conservation).
    pub rating_floor: i32,
}

impl Default for EloConfig {
    fn default() -> Self {
        Self {
            default_elo: 1_500,
            duel_k_factor: 32,
            multiplayer_k_factor: 48,
            rating_floor: 800,
        }
    }
}

impl EloConfig {
    /// Validates Elo configuration bounds.
    pub fn validate(&self) -> Result<(), MatchmakerError> {
        if self.duel_k_factor <= 0 || self.multiplayer_k_factor <= 0 {
            return Err(MatchmakerError::InvalidConfig(
                "Elo K-factors must be positive".to_string(),
            ));
        }
        if self.default_elo < self.rating_floor {
            return Err(MatchmakerError::InvalidConfig(
                "default_elo must be >= rating_floor".to_string(),
            ));
        }
        Ok(())
    }
}

/// Parameters controlling end-of-season soft reset and inactivity decay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeasonDecayConfig {
    /// Anchor rating that high/low ratings gently compress toward on season rollover.
    pub soft_reset_anchor: i32,
    /// Percentage (in basis points, e.g., `2500` = 25%) moved toward the anchor.
    pub compression_bps: u32,
    /// Flat Elo penalty applied to players who played zero games in the ending season.
    pub inactivity_decay: i32,
    /// Minimum rating below which inactivity decay will not drop a player.
    pub decay_floor: i32,
}

impl Default for SeasonDecayConfig {
    fn default() -> Self {
        Self {
            soft_reset_anchor: 1_500,
            compression_bps: 2_500,
            inactivity_decay: 25,
            decay_floor: 1_000,
        }
    }
}

/// Per-player rating record tracked by [`SeasonLeaderboard`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerRating {
    /// Unique player identifier.
    pub player_id: String,
    /// Current integer Elo rating.
    pub elo: i32,
    /// Highest rating reached in the active season.
    pub peak_elo: i32,
    /// Current seasonal tier badge.
    pub tier: SeasonTier,
    /// Games played during the active season.
    pub season_games: u32,
    /// Wins recorded during the active season.
    pub season_wins: u32,
    /// Draws recorded during the active season.
    pub season_draws: u32,
    /// Losses recorded during the active season.
    pub season_losses: u32,
}

impl PlayerRating {
    /// Creates a baseline rating entry.
    #[must_use]
    pub fn new(player_id: impl Into<String>, elo: i32) -> Self {
        Self {
            player_id: player_id.into(),
            elo,
            peak_elo: elo,
            tier: SeasonTier::from_elo(elo),
            season_games: 0,
            season_wins: 0,
            season_draws: 0,
            season_losses: 0,
        }
    }
}

/// Delta produced for one player after a single match or pod Elo update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EloUpdate {
    /// Player identifier.
    pub player_id: String,
    /// Rating prior to the match.
    pub old_elo: i32,
    /// Rating after the match.
    pub new_elo: i32,
    /// Signed rating delta (`new_elo - old_elo`).
    pub delta: i32,
    /// Tier before the match.
    pub old_tier: SeasonTier,
    /// Tier after the match.
    pub new_tier: SeasonTier,
}

/// Ranked row returned by [`SeasonLeaderboard::top_n`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaderboardRow {
    /// 1-based rank.
    pub rank: usize,
    /// Player identifier.
    pub player_id: String,
    /// Current Elo rating.
    pub elo: i32,
    /// Current tier badge.
    pub tier: SeasonTier,
    /// Season games played.
    pub season_games: u32,
    /// Season wins.
    pub season_wins: u32,
    /// Season draws.
    pub season_draws: u32,
    /// Season losses.
    pub season_losses: u32,
}

/// Summary emitted when transitioning to a new competitive season.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeasonTransitionSummary {
    /// Season label that just ended.
    pub ended_season: String,
    /// New active season label.
    pub started_season: String,
    /// Total players processed.
    pub players_processed: usize,
    /// Players whose tier increased relative to their prior rating.
    pub promoted: Vec<String>,
    /// Players whose tier decreased due to soft reset or inactivity decay.
    pub demoted: Vec<String>,
    /// Players whose rating fell solely due to zero-game inactivity decay.
    pub decayed: Vec<String>,
    /// Total Elo points removed across inactive players.
    pub total_decay_points: i64,
}

/// Zero-float multiplayer Elo engine and ranked season leaderboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeasonLeaderboard {
    season_number: u32,
    season_name: String,
    config: EloConfig,
    players: BTreeMap<String, PlayerRating>,
}

impl Default for SeasonLeaderboard {
    fn default() -> Self {
        Self::new("Season 1", EloConfig::default()).expect("default Elo config is valid")
    }
}

impl SeasonLeaderboard {
    /// Creates a new empty leaderboard for the named season.
    pub fn new(season_name: impl Into<String>, config: EloConfig) -> Result<Self, MatchmakerError> {
        config.validate()?;
        Ok(Self {
            season_number: 1,
            season_name: season_name.into(),
            config,
            players: BTreeMap::new(),
        })
    }

    /// Current 1-based season number.
    #[must_use]
    pub const fn season_number(&self) -> u32 {
        self.season_number
    }

    /// Current season display label.
    #[must_use]
    pub fn season_name(&self) -> &str {
        &self.season_name
    }

    /// Active Elo configuration.
    #[must_use]
    pub const fn config(&self) -> &EloConfig {
        &self.config
    }

    /// Registers a player with an explicit initial rating (defaults to `config.default_elo`).
    pub fn register_player(
        &mut self,
        player_id: impl Into<String>,
        initial_elo: Option<i32>,
    ) -> Result<(), MatchmakerError> {
        let player_id = player_id.into().trim().to_string();
        if player_id.is_empty() {
            return Err(MatchmakerError::EmptyPlayerId);
        }
        if self.players.contains_key(&player_id) {
            return Err(MatchmakerError::DuplicatePlayer(player_id));
        }
        let elo = initial_elo.unwrap_or(self.config.default_elo);
        self.players
            .insert(player_id.clone(), PlayerRating::new(player_id, elo));
        Ok(())
    }

    /// Looks up a player's rating record.
    #[must_use]
    pub fn get(&self, player_id: &str) -> Option<&PlayerRating> {
        self.players.get(player_id)
    }

    /// Number of tracked players.
    #[must_use]
    pub fn len(&self) -> usize {
        self.players.len()
    }

    /// True if no players are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.players.is_empty()
    }

    /// Sum of all players' current Elo ratings (useful for conservation checks).
    #[must_use]
    pub fn total_elo_pool(&self) -> i64 {
        self.players.values().map(|p| i64::from(p.elo)).sum()
    }

    /// Records a 1v1 match result with exact integer Elo conservation.
    pub fn record_duel(
        &mut self,
        player_a: &str,
        player_b: &str,
        a_outcome: MatchOutcomeScore,
    ) -> Result<Vec<EloUpdate>, MatchmakerError> {
        let scores = match a_outcome {
            MatchOutcomeScore::Win => {
                vec![(player_a.to_string(), 2u32), (player_b.to_string(), 1u32)]
            }
            MatchOutcomeScore::Loss => {
                vec![(player_a.to_string(), 1u32), (player_b.to_string(), 2u32)]
            }
            MatchOutcomeScore::Draw => {
                vec![(player_a.to_string(), 1u32), (player_b.to_string(), 1u32)]
            }
        };
        self.record_multiplayer_scores(&scores)
    }

    /// Records a 4-player (or N-player) pod with a single winner; all others tie for loss.
    pub fn record_pod_winner(
        &mut self,
        participants: &[&str],
        winner_id: &str,
    ) -> Result<Vec<EloUpdate>, MatchmakerError> {
        if !participants.contains(&winner_id) {
            return Err(MatchmakerError::UnknownPlayer(winner_id.to_string()));
        }
        let scores: Vec<(String, u32)> = participants
            .iter()
            .map(|pid| ((*pid).to_string(), if *pid == winner_id { 10 } else { 0 }))
            .collect();
        self.record_multiplayer_scores(&scores)
    }

    /// Applies an exact, zero-sum integer-math pairwise multiplayer Elo update.
    ///
    /// Each entry in `scores` is `(player_id, placement_score)` where higher scores beat
    /// lower scores and equal scores count as draws. Any sub-unit truncation remainder is
    /// distributed deterministically so `sum(new_elo) == sum(old_elo)` always holds.
    pub fn record_multiplayer_scores(
        &mut self,
        scores: &[(String, u32)],
    ) -> Result<Vec<EloUpdate>, MatchmakerError> {
        let n = scores.len();
        if n < 2 {
            return Err(MatchmakerError::InsufficientPlayers {
                required: 2,
                actual: n,
            });
        }

        let mut seen = std::collections::BTreeSet::new();
        let mut sorted_scores: Vec<(String, u32, i32)> = Vec::with_capacity(n);
        for (pid, score) in scores {
            if !seen.insert(pid.as_str()) {
                return Err(MatchmakerError::DuplicatePlayer(pid.clone()));
            }
            let rating = self
                .players
                .get(pid)
                .ok_or_else(|| MatchmakerError::UnknownPlayer(pid.clone()))?;
            sorted_scores.push((pid.clone(), *score, rating.elo));
        }
        // Canonical ordering keeps rounding remainder allocation 100% deterministic.
        sorted_scores.sort_by(|a, b| a.0.cmp(&b.0));

        let k = if n == 2 {
            i64::from(self.config.duel_k_factor)
        } else {
            i64::from(self.config.multiplayer_k_factor)
        };
        let denom = i64::from(BPS_SCALE) * ((n - 1) as i64);

        let mut raw_numerators = vec![0i64; n];
        for i in 0..n {
            for j in (i + 1)..n {
                let s_ij = match sorted_scores[i].1.cmp(&sorted_scores[j].1) {
                    std::cmp::Ordering::Greater => i64::from(BPS_SCALE),
                    std::cmp::Ordering::Equal => i64::from(BPS_SCALE / 2),
                    std::cmp::Ordering::Less => 0,
                };
                let e_ij = i64::from(expected_score_bps(
                    sorted_scores[j].2.saturating_sub(sorted_scores[i].2),
                ));
                let pair_delta = k * (s_ij - e_ij);
                raw_numerators[i] += pair_delta;
                raw_numerators[j] -= pair_delta;
            }
        }

        // Convert to integer deltas via truncation toward zero, tracking remainders for exact sum=0.
        let mut deltas: Vec<i32> = Vec::with_capacity(n);
        let mut rems: Vec<i64> = Vec::with_capacity(n);
        for num in &raw_numerators {
            deltas.push((num / denom) as i32);
            rems.push(num % denom);
        }

        let mut sum_delta: i64 = deltas.iter().fold(0_i64, |acc, &d| acc + i64::from(d));
        if sum_delta < 0 {
            let mut order: Vec<usize> = (0..n).collect();
            order.sort_by(|a, b| rems[*b].cmp(&rems[*a]).then_with(|| a.cmp(b)));
            let mut cursor = 0usize;
            while sum_delta < 0 {
                let idx = order[cursor % n];
                deltas[idx] = deltas[idx].saturating_add(1);
                sum_delta += 1;
                cursor += 1;
            }
        } else if sum_delta > 0 {
            let mut order: Vec<usize> = (0..n).collect();
            order.sort_by(|a, b| rems[*a].cmp(&rems[*b]).then_with(|| a.cmp(b)));
            let mut cursor = 0usize;
            while sum_delta > 0 {
                let idx = order[cursor % n];
                deltas[idx] = deltas[idx].saturating_sub(1);
                sum_delta -= 1;
                cursor += 1;
            }
        }

        let max_score = sorted_scores.iter().map(|s| s.1).max().unwrap_or(0);
        let min_score = sorted_scores.iter().map(|s| s.1).min().unwrap_or(0);
        let all_equal = max_score == min_score;
        let max_count = sorted_scores.iter().filter(|s| s.1 == max_score).count();

        let mut updates = Vec::with_capacity(n);
        for (i, (pid, score, old_elo)) in sorted_scores.into_iter().enumerate() {
            let delta = deltas[i];
            let new_elo = old_elo.saturating_add(delta);
            let old_tier = SeasonTier::from_elo(old_elo);
            let new_tier = SeasonTier::from_elo(new_elo);

            if let Some(entry) = self.players.get_mut(&pid) {
                entry.elo = new_elo;
                if new_elo > entry.peak_elo {
                    entry.peak_elo = new_elo;
                }
                entry.tier = new_tier;
                entry.season_games = entry.season_games.saturating_add(1);
                if all_equal || (score == max_score && max_count > 1) {
                    entry.season_draws = entry.season_draws.saturating_add(1);
                } else if score == max_score {
                    entry.season_wins = entry.season_wins.saturating_add(1);
                } else {
                    entry.season_losses = entry.season_losses.saturating_add(1);
                }
            }

            updates.push(EloUpdate {
                player_id: pid,
                old_elo,
                new_elo,
                delta,
                old_tier,
                new_tier,
            });
        }

        Ok(updates)
    }

    /// Returns the sorted top-`n` leaderboard rows (`elo` desc, `season_wins` desc, `player_id` asc).
    #[must_use]
    pub fn top_n(&self, limit: usize) -> Vec<LeaderboardRow> {
        let mut rows: Vec<&PlayerRating> = self.players.values().collect();
        rows.sort_by(|a, b| {
            b.elo
                .cmp(&a.elo)
                .then_with(|| b.season_wins.cmp(&a.season_wins))
                .then_with(|| a.player_id.cmp(&b.player_id))
        });
        rows.into_iter()
            .take(limit)
            .enumerate()
            .map(|(idx, p)| LeaderboardRow {
                rank: idx + 1,
                player_id: p.player_id.clone(),
                elo: p.elo,
                tier: p.tier,
                season_games: p.season_games,
                season_wins: p.season_wins,
                season_draws: p.season_draws,
                season_losses: p.season_losses,
            })
            .collect()
    }

    /// Ends the current season, applies deterministic soft reset & inactivity decay,
    /// resets per-season W/D/L counters, and returns a promotion/demotion/decay summary.
    pub fn advance_season(
        &mut self,
        next_season_name: impl Into<String>,
        decay: &SeasonDecayConfig,
    ) -> SeasonTransitionSummary {
        let ended_season = self.season_name.clone();
        let started_season = next_season_name.into();
        let mut promoted = Vec::new();
        let mut demoted = Vec::new();
        let mut decayed = Vec::new();
        let mut total_decay_points = 0i64;

        for player in self.players.values_mut() {
            let old_tier = player.tier;
            let old_elo = player.elo;

            // Soft reset compresses ratings toward anchor using integer basis points.
            let diff = i64::from(decay.soft_reset_anchor) - i64::from(player.elo);
            let compression =
                (diff * i64::from(decay.compression_bps.min(BPS_SCALE))) / i64::from(BPS_SCALE);
            let mut next_elo = old_elo.saturating_add(compression as i32);

            if player.season_games == 0
                && decay.inactivity_decay > 0
                && next_elo > decay.decay_floor
            {
                let before_decay = next_elo;
                next_elo = next_elo
                    .saturating_sub(decay.inactivity_decay)
                    .max(decay.decay_floor);
                let lost = before_decay.saturating_sub(next_elo);
                if lost > 0 {
                    decayed.push(player.player_id.clone());
                    total_decay_points += i64::from(lost);
                }
            }

            let new_tier = SeasonTier::from_elo(next_elo);
            if new_tier > old_tier {
                promoted.push(player.player_id.clone());
            } else if new_tier < old_tier {
                demoted.push(player.player_id.clone());
            }

            player.elo = next_elo;
            player.peak_elo = next_elo;
            player.tier = new_tier;
            player.season_games = 0;
            player.season_wins = 0;
            player.season_draws = 0;
            player.season_losses = 0;
        }

        self.season_number = self.season_number.saturating_add(1);
        self.season_name.clone_from(&started_season);

        SeasonTransitionSummary {
            ended_season,
            started_season,
            players_processed: self.players.len(),
            promoted,
            demoted,
            decayed,
            total_decay_points,
        }
    }

    /// Lossless JSON snapshot of the leaderboard.
    pub fn to_json(&self) -> Result<String, MatchmakerError> {
        serde_json::to_string_pretty(self)
            .map_err(|err| MatchmakerError::JsonError(err.to_string()))
    }

    /// Restores a leaderboard from its JSON snapshot.
    pub fn from_json(json: &str) -> Result<Self, MatchmakerError> {
        let board: Self = serde_json::from_str(json)
            .map_err(|err| MatchmakerError::JsonError(err.to_string()))?;
        board.config.validate()?;
        Ok(board)
    }

    /// Deterministic 64-bit FNV-1a digest of the leaderboard snapshot.
    #[must_use]
    pub fn digest_fnv1a64(&self) -> u64 {
        let json = serde_json::to_string(self).unwrap_or_default();
        fnv1a_64(json.as_bytes())
    }

    /// Hex-encoded 64-bit FNV-1a digest of the leaderboard snapshot.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        let json = serde_json::to_string(self).unwrap_or_default();
        fnv1a_64_hex(json.as_bytes())
    }
}

/// Simple outcome helper for 1v1 duels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchOutcomeScore {
    /// First player won.
    Win,
    /// First player lost.
    Loss,
    /// Match ended in a draw.
    Draw,
}

/// Deterministic integer approximation of Elo expected score `1 / (1 + 10^(diff/400))`
/// in basis points (`0..=10_000`), where `diff = opponent_elo - player_elo`.
///
/// Guarantees exact symmetry: `expected_score_bps(d) + expected_score_bps(-d) == 10_000`.
#[must_use]
pub fn expected_score_bps(diff: i32) -> i32 {
    if diff == 0 {
        return 5_000;
    }
    let abs_diff = diff.unsigned_abs().min(1_200);
    let idx = (abs_diff / 50) as usize;
    let rem = (abs_diff % 50) as i32;
    let low = if idx >= EXPECTED_SCORE_TABLE_BPS.len() - 1 {
        EXPECTED_SCORE_TABLE_BPS[EXPECTED_SCORE_TABLE_BPS.len() - 1]
    } else {
        let a = EXPECTED_SCORE_TABLE_BPS[idx];
        let b = EXPECTED_SCORE_TABLE_BPS[idx + 1];
        a + ((b - a) * rem) / 50
    };
    if diff > 0 { low } else { 10_000 - low }
}
