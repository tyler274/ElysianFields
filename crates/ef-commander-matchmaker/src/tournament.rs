//! Deterministic Bo1/Bo3 Swiss and 4-player Commander pod tournament bracket engine.

use crate::types::{BPS_SCALE, MatchmakerError, fnv1a_64, fnv1a_64_hex};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Swiss match points awarded for a match win or bye.
pub const SWISS_WIN_PTS: u32 = 3;
/// Swiss match points awarded for a match draw.
pub const SWISS_DRAW_PTS: u32 = 1;
/// Swiss match points awarded for a match loss.
pub const SWISS_LOSS_PTS: u32 = 0;

/// Commander tournament points awarded for a pod win.
pub const COMMANDER_WIN_PTS: u32 = 5;
/// Commander tournament points awarded for a pod draw.
pub const COMMANDER_DRAW_PTS: u32 = 1;
/// Commander tournament points awarded for a pod loss.
pub const COMMANDER_LOSS_PTS: u32 = 0;

/// Minimum floored win percentage in basis points (33.33%) used for Swiss tiebreakers.
pub const SWISS_MIN_WIN_PCT_BPS: u32 = 3_333;

/// Supported tournament bracket structures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TournamentFormat {
    /// Two-player Best-of-1 Swiss rounds.
    SwissBo1,
    /// Two-player Best-of-3 Swiss rounds.
    SwissBo3,
    /// Four-player Commander pod rounds (5 pts win / 1 pt draw / 0 loss).
    CommanderPod,
}

impl TournamentFormat {
    /// Number of game wins required to win a match in Swiss formats.
    #[must_use]
    pub const fn game_wins_to_take_match(self) -> u8 {
        match self {
            Self::SwissBo1 | Self::CommanderPod => 1,
            Self::SwissBo3 => 2,
        }
    }
}

/// Player registered in a tournament event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TournamentPlayer {
    /// Unique player identifier.
    pub player_id: String,
    /// Initial seeding rating (used for Round 1 ordering and tie-breaking).
    pub seed_elo: i32,
    /// Whether the player has dropped from future pairings.
    pub dropped: bool,
}

/// Final outcome of a single player in a Swiss pairing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchOutcome {
    /// Player won the match.
    Win,
    /// Player lost the match.
    Loss,
    /// Match ended in a draw.
    Draw,
    /// Player received an odd-count bye (counts as a win without an opponent).
    Bye,
}

/// Game-level result for a Bo1 or Bo3 Swiss pairing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameResult {
    /// Games won by `player_a`.
    pub a_wins: u8,
    /// Games won by `player_b`.
    pub b_wins: u8,
    /// Drawn games.
    pub draws: u8,
}

impl GameResult {
    /// Validates and classifies the match outcome from `player_a`'s perspective.
    pub fn classify(self, format: TournamentFormat) -> Result<MatchOutcome, MatchmakerError> {
        let target = format.game_wins_to_take_match();
        if self.a_wins > target || self.b_wins > target {
            return Err(MatchmakerError::InvalidMatchResult(format!(
                "game wins ({}-{}) exceed target {} for {:?}",
                self.a_wins, self.b_wins, target, format
            )));
        }
        if format == TournamentFormat::SwissBo1
            && self
                .a_wins
                .saturating_add(self.b_wins)
                .saturating_add(self.draws)
                != 1
        {
            return Err(MatchmakerError::InvalidMatchResult(format!(
                "Bo1 result must record exactly 1 game, got {}-{}-{}",
                self.a_wins, self.b_wins, self.draws
            )));
        }
        if self.a_wins == target && self.b_wins == target {
            return Err(MatchmakerError::InvalidMatchResult(
                "both players cannot reach match-winning game count".to_string(),
            ));
        }
        if self.a_wins > self.b_wins {
            Ok(MatchOutcome::Win)
        } else if self.b_wins > self.a_wins {
            Ok(MatchOutcome::Loss)
        } else {
            Ok(MatchOutcome::Draw)
        }
    }
}

/// A single Swiss pairing (or bye when `player_b` is `None`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwissPairing {
    /// Stable match identifier (e.g., `r1-m01`).
    pub match_id: String,
    /// 1-based round number.
    pub round: u32,
    /// First seated player.
    pub player_a: String,
    /// Second seated player, or `None` for an odd-count bye.
    pub player_b: Option<String>,
    /// True if this pairing forced a rematch because no rematch-free matching existed.
    pub is_rematch: bool,
    /// Recorded game result once reported.
    pub result: Option<GameResult>,
    /// True for an automatic bye match.
    pub is_bye: bool,
}

/// Ranked Swiss standing with integer basis-point OMW% / GW% / OGW% tiebreakers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwissStanding {
    /// 1-based rank.
    pub rank: usize,
    /// Player identifier.
    pub player_id: String,
    /// Total match points (3 win/bye, 1 draw, 0 loss).
    pub match_points: u32,
    /// Matches completed (including byes).
    pub matches_played: u32,
    /// Match wins (including byes).
    pub wins: u32,
    /// Match draws.
    pub draws: u32,
    /// Match losses.
    pub losses: u32,
    /// Number of byes received.
    pub byes: u32,
    /// Match win percentage in basis points (floored at 3333).
    pub mw_bps: u32,
    /// Opponent match win percentage in basis points (excluding byes).
    pub omw_bps: u32,
    /// Game win percentage in basis points (floored at 3333).
    pub gw_bps: u32,
    /// Opponent game win percentage in basis points (excluding byes).
    pub ogw_bps: u32,
}

/// Result reported for a 4-player Commander tournament pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommanderPodResult {
    /// Exactly one winner (5 pts); remaining players score 0 pts.
    SingleWinner { winner_id: String },
    /// Draw shared by the entire pod (1 pt each).
    PodDraw,
    /// Explicit per-player point overrides (must only use 5, 1, or 0).
    CustomPoints { points: BTreeMap<String, u32> },
}

/// A scheduled Commander pod table (or bye when `is_bye` is true).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderPodTable {
    /// Stable table identifier (e.g., `r1-t01`).
    pub pod_id: String,
    /// 1-based round number.
    pub round: u32,
    /// Seated player identifiers in deterministic order.
    pub seats: Vec<String>,
    /// True if this represents a bye entry for a single leftover player.
    pub is_bye: bool,
    /// Count of prior opponent pairs shared inside this pod.
    pub repeat_opponents: usize,
    /// Recorded pod outcome once completed.
    pub result: Option<CommanderPodResult>,
}

/// Ranked Commander tournament standing (5 win / 1 draw / 0 loss).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderStanding {
    /// 1-based rank.
    pub rank: usize,
    /// Player identifier.
    pub player_id: String,
    /// Total tournament points.
    pub points: u32,
    /// Pods completed (including byes).
    pub pods_played: u32,
    /// Pod wins.
    pub wins: u32,
    /// Pod draws.
    pub draws: u32,
    /// Pod losses.
    pub losses: u32,
    /// Byes received.
    pub byes: u32,
    /// Average opponents' match point rate in basis points (tiebreaker).
    pub opponent_strength_bps: u32,
}

/// Deterministic tournament engine covering Swiss Bo1, Swiss Bo3, and Commander pods.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TournamentBracketEngine {
    tournament_id: String,
    format: TournamentFormat,
    current_round: u32,
    players: BTreeMap<String, TournamentPlayer>,
    swiss_rounds: Vec<Vec<SwissPairing>>,
    commander_rounds: Vec<Vec<CommanderPodTable>>,
}

impl TournamentBracketEngine {
    /// Creates a new empty tournament bracket.
    pub fn new(tournament_id: impl Into<String>, format: TournamentFormat) -> Self {
        Self {
            tournament_id: tournament_id.into(),
            format,
            current_round: 0,
            players: BTreeMap::new(),
            swiss_rounds: Vec::new(),
            commander_rounds: Vec::new(),
        }
    }

    /// Tournament identifier.
    #[must_use]
    pub fn tournament_id(&self) -> &str {
        &self.tournament_id
    }

    /// Tournament format.
    #[must_use]
    pub const fn format(&self) -> TournamentFormat {
        self.format
    }

    /// Most recently generated 1-based round number (`0` before Round 1).
    #[must_use]
    pub const fn current_round(&self) -> u32 {
        self.current_round
    }

    /// Registers a player before or between rounds.
    pub fn register_player(
        &mut self,
        player_id: impl Into<String>,
        seed_elo: i32,
    ) -> Result<(), MatchmakerError> {
        let player_id = player_id.into().trim().to_string();
        if player_id.is_empty() {
            return Err(MatchmakerError::EmptyPlayerId);
        }
        if self.players.contains_key(&player_id) {
            return Err(MatchmakerError::DuplicatePlayer(player_id));
        }
        self.players.insert(
            player_id.clone(),
            TournamentPlayer {
                player_id,
                seed_elo,
                dropped: false,
            },
        );
        Ok(())
    }

    /// Drops an active player from future rounds while retaining past history.
    pub fn drop_player(&mut self, player_id: &str) -> Result<(), MatchmakerError> {
        let player = self
            .players
            .get_mut(player_id)
            .ok_or_else(|| MatchmakerError::UnknownPlayer(player_id.to_string()))?;
        player.dropped = true;
        Ok(())
    }

    /// Generates the next deterministic Swiss round (Bo1 or Bo3) avoiding rematches.
    pub fn pair_next_swiss_round(&mut self) -> Result<Vec<SwissPairing>, MatchmakerError> {
        if self.format == TournamentFormat::CommanderPod {
            return Err(MatchmakerError::InvalidRoundState(
                "cannot call pair_next_swiss_round on a CommanderPod tournament".to_string(),
            ));
        }
        self.ensure_current_round_complete()?;

        let active = self.ordered_active_swiss_players();
        if active.len() < 2 {
            return Err(MatchmakerError::InsufficientPlayers {
                required: 2,
                actual: active.len(),
            });
        }

        let next_round = self.current_round + 1;
        let past_opponents = self.swiss_opponent_history();
        let bye_counts = self.swiss_bye_counts();

        let mut remaining = active;
        let mut pairings = Vec::new();
        let mut bye_player: Option<String> = None;

        if remaining.len() % 2 == 1 {
            // Lowest-ranked player with the fewest prior byes gets the bye.
            let mut best_idx = remaining.len() - 1;
            let mut best_byes = u32::MAX;
            for (idx, pid) in remaining.iter().enumerate().rev() {
                let count = bye_counts.get(pid).copied().unwrap_or(0);
                if count < best_byes {
                    best_byes = count;
                    best_idx = idx;
                }
            }
            bye_player = Some(remaining.remove(best_idx));
        }

        let matched = find_swiss_matching(&remaining, &past_opponents);
        for (idx, (player_a, player_b, is_rematch)) in matched.into_iter().enumerate() {
            pairings.push(SwissPairing {
                match_id: format!("r{next_round}-m{:02}", idx + 1),
                round: next_round,
                player_a,
                player_b: Some(player_b),
                is_rematch,
                result: None,
                is_bye: false,
            });
        }

        if let Some(pid) = bye_player {
            let bye_result = match self.format {
                TournamentFormat::SwissBo3 => GameResult {
                    a_wins: 2,
                    b_wins: 0,
                    draws: 0,
                },
                TournamentFormat::SwissBo1 | TournamentFormat::CommanderPod => GameResult {
                    a_wins: 1,
                    b_wins: 0,
                    draws: 0,
                },
            };
            pairings.push(SwissPairing {
                match_id: format!("r{next_round}-bye"),
                round: next_round,
                player_a: pid,
                player_b: None,
                is_rematch: false,
                result: Some(bye_result),
                is_bye: true,
            });
        }

        self.current_round = next_round;
        self.swiss_rounds.push(pairings.clone());
        Ok(pairings)
    }

    /// Records the game result for a Swiss pairing.
    pub fn report_swiss_result(
        &mut self,
        match_id: &str,
        result: GameResult,
    ) -> Result<MatchOutcome, MatchmakerError> {
        let outcome = result.classify(self.format)?;
        for round in &mut self.swiss_rounds {
            if let Some(pairing) = round.iter_mut().find(|p| p.match_id == match_id) {
                if pairing.is_bye {
                    return Err(MatchmakerError::InvalidMatchResult(
                        "cannot overwrite an automatic bye".to_string(),
                    ));
                }
                if pairing.result.is_some() {
                    return Err(MatchmakerError::InvalidMatchResult(format!(
                        "match '{match_id}' already has a recorded result"
                    )));
                }
                pairing.result = Some(result);
                return Ok(outcome);
            }
        }
        Err(MatchmakerError::UnknownMatch(match_id.to_string()))
    }

    /// Computes ranked Swiss standings with OMW% / GW% / OGW% in integer basis points.
    #[must_use]
    pub fn swiss_standings(&self) -> Vec<SwissStanding> {
        let mut records: BTreeMap<String, SwissAccum> = self
            .players
            .keys()
            .map(|id| (id.clone(), SwissAccum::default()))
            .collect();

        for round in &self.swiss_rounds {
            for pairing in round {
                let Some(result) = pairing.result else {
                    continue;
                };
                if pairing.is_bye {
                    if let Some(acc) = records.get_mut(&pairing.player_a) {
                        acc.matches_played += 1;
                        acc.wins += 1;
                        acc.byes += 1;
                        acc.match_points += SWISS_WIN_PTS;
                        acc.games_played += u32::from(result.a_wins);
                        acc.game_points += u32::from(result.a_wins) * 3;
                    }
                    continue;
                }
                let Some(player_b) = &pairing.player_b else {
                    continue;
                };
                let Ok(outcome_a) = result.classify(self.format) else {
                    continue;
                };
                let total_games =
                    u32::from(result.a_wins) + u32::from(result.b_wins) + u32::from(result.draws);
                let a_game_pts = u32::from(result.a_wins) * 3 + u32::from(result.draws);
                let b_game_pts = u32::from(result.b_wins) * 3 + u32::from(result.draws);

                if let Some(acc_a) = records.get_mut(&pairing.player_a) {
                    acc_a.matches_played += 1;
                    acc_a.games_played += total_games;
                    acc_a.game_points += a_game_pts;
                    acc_a.opponents.push(player_b.clone());
                    match outcome_a {
                        MatchOutcome::Win | MatchOutcome::Bye => {
                            acc_a.wins += 1;
                            acc_a.match_points += SWISS_WIN_PTS;
                        }
                        MatchOutcome::Draw => {
                            acc_a.draws += 1;
                            acc_a.match_points += SWISS_DRAW_PTS;
                        }
                        MatchOutcome::Loss => {
                            acc_a.losses += 1;
                            acc_a.match_points += SWISS_LOSS_PTS;
                        }
                    }
                }
                if let Some(acc_b) = records.get_mut(player_b) {
                    acc_b.matches_played += 1;
                    acc_b.games_played += total_games;
                    acc_b.game_points += b_game_pts;
                    acc_b.opponents.push(pairing.player_a.clone());
                    match outcome_a {
                        MatchOutcome::Win | MatchOutcome::Bye => {
                            acc_b.losses += 1;
                            acc_b.match_points += SWISS_LOSS_PTS;
                        }
                        MatchOutcome::Draw => {
                            acc_b.draws += 1;
                            acc_b.match_points += SWISS_DRAW_PTS;
                        }
                        MatchOutcome::Loss => {
                            acc_b.wins += 1;
                            acc_b.match_points += SWISS_WIN_PTS;
                        }
                    }
                }
            }
        }

        // First pass: calculate each player's floored MW% and GW%.
        let mut mw_map = BTreeMap::new();
        let mut gw_map = BTreeMap::new();
        for (pid, acc) in &records {
            let mw = floored_pct_bps(acc.match_points, acc.matches_played.saturating_mul(3));
            let gw = floored_pct_bps(acc.game_points, acc.games_played.saturating_mul(3));
            mw_map.insert(pid.clone(), mw);
            gw_map.insert(pid.clone(), gw);
        }

        // Second pass: average opponents' floored MW% and GW% (excluding byes).
        let mut standings: Vec<SwissStanding> = records
            .into_iter()
            .map(|(pid, acc)| {
                let omw_bps = average_bps(
                    acc.opponents
                        .iter()
                        .filter_map(|opp| mw_map.get(opp).copied()),
                );
                let ogw_bps = average_bps(
                    acc.opponents
                        .iter()
                        .filter_map(|opp| gw_map.get(opp).copied()),
                );
                SwissStanding {
                    rank: 0,
                    mw_bps: mw_map.get(&pid).copied().unwrap_or(SWISS_MIN_WIN_PCT_BPS),
                    gw_bps: gw_map.get(&pid).copied().unwrap_or(SWISS_MIN_WIN_PCT_BPS),
                    omw_bps,
                    ogw_bps,
                    player_id: pid,
                    match_points: acc.match_points,
                    matches_played: acc.matches_played,
                    wins: acc.wins,
                    draws: acc.draws,
                    losses: acc.losses,
                    byes: acc.byes,
                }
            })
            .collect();

        standings.sort_by(|a, b| {
            b.match_points
                .cmp(&a.match_points)
                .then_with(|| b.omw_bps.cmp(&a.omw_bps))
                .then_with(|| b.gw_bps.cmp(&a.gw_bps))
                .then_with(|| b.ogw_bps.cmp(&a.ogw_bps))
                .then_with(|| a.player_id.cmp(&b.player_id))
        });
        for (idx, row) in standings.iter_mut().enumerate() {
            row.rank = idx + 1;
        }
        standings
    }

    /// Generates the next deterministic round of 4-player Commander tournament pods.
    ///
    /// Players are grouped by standing while greedily minimizing repeat opponents.
    /// Remainders of 3 (or 2 when total active < 3 is impossible) form a smaller pod;
    /// a leftover single player receives a bye worth 5 points.
    pub fn pair_next_commander_round(&mut self) -> Result<Vec<CommanderPodTable>, MatchmakerError> {
        if self.format != TournamentFormat::CommanderPod {
            return Err(MatchmakerError::InvalidRoundState(
                "cannot call pair_next_commander_round on a Swiss tournament".to_string(),
            ));
        }
        self.ensure_current_round_complete()?;

        let mut remaining = self.ordered_active_commander_players();
        if remaining.len() < 3 {
            return Err(MatchmakerError::InsufficientPlayers {
                required: 3,
                actual: remaining.len(),
            });
        }

        let next_round = self.current_round + 1;
        let opp_counts = self.commander_opponent_counts();
        let bye_counts = self.commander_bye_counts();

        let mut bye_player: Option<String> = None;
        if remaining.len() % 4 == 1 {
            // Lowest-ranked player with fewest prior byes receives the bye.
            let mut best_idx = remaining.len() - 1;
            let mut best_byes = u32::MAX;
            for (idx, pid) in remaining.iter().enumerate().rev() {
                let count = bye_counts.get(pid).copied().unwrap_or(0);
                if count < best_byes {
                    best_byes = count;
                    best_idx = idx;
                }
            }
            bye_player = Some(remaining.remove(best_idx));
        }

        let mut tables = Vec::new();
        let mut table_num = 1usize;

        while !remaining.is_empty() {
            let pod_size = if remaining.len() >= 4 {
                4
            } else {
                remaining.len()
            };
            let anchor = remaining.remove(0);
            let mut seats = vec![anchor];

            while seats.len() < pod_size && !remaining.is_empty() {
                // Choose candidate minimizing repeat opponent count against current seats,
                // then closest standing position (earliest index in `remaining`).
                let mut best_idx = 0usize;
                let mut best_repeats = usize::MAX;
                for (idx, candidate) in remaining.iter().enumerate() {
                    let repeats: usize = seats
                        .iter()
                        .map(|seat| {
                            let key = ordered_pair(seat, candidate);
                            opp_counts.get(&key).copied().unwrap_or(0)
                        })
                        .sum();
                    if repeats < best_repeats {
                        best_repeats = repeats;
                        best_idx = idx;
                    }
                }
                seats.push(remaining.remove(best_idx));
            }

            let mut repeat_opponents = 0usize;
            for i in 0..seats.len() {
                for j in (i + 1)..seats.len() {
                    repeat_opponents += opp_counts
                        .get(&ordered_pair(&seats[i], &seats[j]))
                        .copied()
                        .unwrap_or(0);
                }
            }
            seats.sort();

            tables.push(CommanderPodTable {
                pod_id: format!("r{next_round}-t{table_num:02}"),
                round: next_round,
                seats,
                is_bye: false,
                repeat_opponents,
                result: None,
            });
            table_num += 1;
        }

        if let Some(pid) = bye_player {
            tables.push(CommanderPodTable {
                pod_id: format!("r{next_round}-bye"),
                round: next_round,
                seats: vec![pid.clone()],
                is_bye: true,
                repeat_opponents: 0,
                result: Some(CommanderPodResult::SingleWinner { winner_id: pid }),
            });
        }

        self.current_round = next_round;
        self.commander_rounds.push(tables.clone());
        Ok(tables)
    }

    /// Records the result for a Commander tournament pod (5 win / 1 draw / 0 loss).
    pub fn report_commander_result(
        &mut self,
        pod_id: &str,
        result: CommanderPodResult,
    ) -> Result<(), MatchmakerError> {
        for round in &mut self.commander_rounds {
            if let Some(table) = round.iter_mut().find(|t| t.pod_id == pod_id) {
                if table.is_bye {
                    return Err(MatchmakerError::InvalidMatchResult(
                        "cannot overwrite an automatic bye".to_string(),
                    ));
                }
                if table.result.is_some() {
                    return Err(MatchmakerError::InvalidMatchResult(format!(
                        "pod '{pod_id}' already has a recorded result"
                    )));
                }
                validate_commander_result(&table.seats, &result)?;
                table.result = Some(result);
                return Ok(());
            }
        }
        Err(MatchmakerError::UnknownMatch(pod_id.to_string()))
    }

    /// Computes ranked Commander tournament standings (5 win / 1 draw / 0 loss).
    #[must_use]
    pub fn commander_standings(&self) -> Vec<CommanderStanding> {
        let mut records: BTreeMap<String, CommanderAccum> = self
            .players
            .keys()
            .map(|id| (id.clone(), CommanderAccum::default()))
            .collect();

        for round in &self.commander_rounds {
            for table in round {
                let Some(result) = &table.result else {
                    continue;
                };
                if table.is_bye {
                    if let Some(pid) = table.seats.first()
                        && let Some(acc) = records.get_mut(pid)
                    {
                        acc.pods_played += 1;
                        acc.wins += 1;
                        acc.byes += 1;
                        acc.points += COMMANDER_WIN_PTS;
                    }
                    continue;
                }

                for seat in &table.seats {
                    let pts = commander_points_for_seat(result, seat);
                    if let Some(acc) = records.get_mut(seat) {
                        acc.pods_played += 1;
                        acc.points += pts;
                        if pts == COMMANDER_WIN_PTS {
                            acc.wins += 1;
                        } else if pts == COMMANDER_DRAW_PTS {
                            acc.draws += 1;
                        } else {
                            acc.losses += 1;
                        }
                        for other in &table.seats {
                            if other != seat {
                                acc.opponents.push(other.clone());
                            }
                        }
                    }
                }
            }
        }

        let mut pct_map = BTreeMap::new();
        for (pid, acc) in &records {
            let pct = raw_pct_bps(
                acc.points,
                acc.pods_played.saturating_mul(COMMANDER_WIN_PTS),
            );
            pct_map.insert(pid.clone(), pct);
        }

        let mut standings: Vec<CommanderStanding> = records
            .into_iter()
            .map(|(pid, acc)| {
                let opponent_strength_bps = average_bps_zero_default(
                    acc.opponents
                        .iter()
                        .filter_map(|opp| pct_map.get(opp).copied()),
                );
                CommanderStanding {
                    rank: 0,
                    player_id: pid,
                    points: acc.points,
                    pods_played: acc.pods_played,
                    wins: acc.wins,
                    draws: acc.draws,
                    losses: acc.losses,
                    byes: acc.byes,
                    opponent_strength_bps,
                }
            })
            .collect();

        standings.sort_by(|a, b| {
            b.points
                .cmp(&a.points)
                .then_with(|| b.wins.cmp(&a.wins))
                .then_with(|| b.opponent_strength_bps.cmp(&a.opponent_strength_bps))
                .then_with(|| a.player_id.cmp(&b.player_id))
        });
        for (idx, row) in standings.iter_mut().enumerate() {
            row.rank = idx + 1;
        }
        standings
    }

    /// Returns all generated Swiss rounds.
    #[must_use]
    pub fn swiss_rounds(&self) -> &[Vec<SwissPairing>] {
        &self.swiss_rounds
    }

    /// Returns all generated Commander pod rounds.
    #[must_use]
    pub fn commander_rounds(&self) -> &[Vec<CommanderPodTable>] {
        &self.commander_rounds
    }

    /// Lossless JSON snapshot of the tournament bracket.
    pub fn to_json(&self) -> Result<String, MatchmakerError> {
        serde_json::to_string_pretty(self)
            .map_err(|err| MatchmakerError::JsonError(err.to_string()))
    }

    /// Restores a tournament bracket from JSON.
    pub fn from_json(json: &str) -> Result<Self, MatchmakerError> {
        serde_json::from_str(json).map_err(|err| MatchmakerError::JsonError(err.to_string()))
    }

    /// Deterministic 64-bit FNV-1a digest of the tournament snapshot.
    #[must_use]
    pub fn digest_fnv1a64(&self) -> u64 {
        let json = serde_json::to_string(self).unwrap_or_default();
        fnv1a_64(json.as_bytes())
    }

    /// Hex-encoded 64-bit FNV-1a digest of the tournament snapshot.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        let json = serde_json::to_string(self).unwrap_or_default();
        fnv1a_64_hex(json.as_bytes())
    }

    fn ensure_current_round_complete(&self) -> Result<(), MatchmakerError> {
        match self.format {
            TournamentFormat::SwissBo1 | TournamentFormat::SwissBo3 => {
                if let Some(last) = self.swiss_rounds.last()
                    && last.iter().any(|p| p.result.is_none())
                {
                    return Err(MatchmakerError::InvalidRoundState(
                        "current Swiss round still has unreported matches".to_string(),
                    ));
                }
            }
            TournamentFormat::CommanderPod => {
                if let Some(last) = self.commander_rounds.last()
                    && last.iter().any(|t| t.result.is_none())
                {
                    return Err(MatchmakerError::InvalidRoundState(
                        "current Commander round still has unreported pods".to_string(),
                    ));
                }
            }
        }
        Ok(())
    }

    fn ordered_active_swiss_players(&self) -> Vec<String> {
        if self.current_round == 0 {
            let mut active: Vec<&TournamentPlayer> =
                self.players.values().filter(|p| !p.dropped).collect();
            active.sort_by(|a, b| {
                b.seed_elo
                    .cmp(&a.seed_elo)
                    .then_with(|| a.player_id.cmp(&b.player_id))
            });
            return active.into_iter().map(|p| p.player_id.clone()).collect();
        }
        self.swiss_standings()
            .into_iter()
            .filter(|row| self.players.get(&row.player_id).is_some_and(|p| !p.dropped))
            .map(|row| row.player_id)
            .collect()
    }

    fn ordered_active_commander_players(&self) -> Vec<String> {
        if self.current_round == 0 {
            let mut active: Vec<&TournamentPlayer> =
                self.players.values().filter(|p| !p.dropped).collect();
            active.sort_by(|a, b| {
                b.seed_elo
                    .cmp(&a.seed_elo)
                    .then_with(|| a.player_id.cmp(&b.player_id))
            });
            return active.into_iter().map(|p| p.player_id.clone()).collect();
        }
        self.commander_standings()
            .into_iter()
            .filter(|row| self.players.get(&row.player_id).is_some_and(|p| !p.dropped))
            .map(|row| row.player_id)
            .collect()
    }

    fn swiss_opponent_history(&self) -> BTreeSet<(String, String)> {
        let mut set = BTreeSet::new();
        for round in &self.swiss_rounds {
            for pairing in round {
                if let Some(b) = &pairing.player_b {
                    set.insert(ordered_pair(&pairing.player_a, b));
                }
            }
        }
        set
    }

    fn swiss_bye_counts(&self) -> BTreeMap<String, u32> {
        let mut map = BTreeMap::new();
        for round in &self.swiss_rounds {
            for pairing in round {
                if pairing.is_bye {
                    *map.entry(pairing.player_a.clone()).or_insert(0) += 1;
                }
            }
        }
        map
    }

    fn commander_opponent_counts(&self) -> BTreeMap<(String, String), usize> {
        let mut map = BTreeMap::new();
        for round in &self.commander_rounds {
            for table in round {
                for i in 0..table.seats.len() {
                    for j in (i + 1)..table.seats.len() {
                        *map.entry(ordered_pair(&table.seats[i], &table.seats[j]))
                            .or_insert(0) += 1;
                    }
                }
            }
        }
        map
    }

    fn commander_bye_counts(&self) -> BTreeMap<String, u32> {
        let mut map = BTreeMap::new();
        for round in &self.commander_rounds {
            for table in round {
                if table.is_bye
                    && let Some(pid) = table.seats.first()
                {
                    *map.entry(pid.clone()).or_insert(0) += 1;
                }
            }
        }
        map
    }
}

#[derive(Default)]
struct SwissAccum {
    match_points: u32,
    matches_played: u32,
    wins: u32,
    draws: u32,
    losses: u32,
    byes: u32,
    games_played: u32,
    game_points: u32,
    opponents: Vec<String>,
}

#[derive(Default)]
struct CommanderAccum {
    points: u32,
    pods_played: u32,
    wins: u32,
    draws: u32,
    losses: u32,
    byes: u32,
    opponents: Vec<String>,
}

fn ordered_pair(a: &str, b: &str) -> (String, String) {
    if a <= b {
        (a.to_string(), b.to_string())
    } else {
        (b.to_string(), a.to_string())
    }
}

fn floored_pct_bps(points: u32, max_points: u32) -> u32 {
    if max_points == 0 {
        return SWISS_MIN_WIN_PCT_BPS;
    }
    let raw = ((u64::from(points) * u64::from(BPS_SCALE) * 2) + u64::from(max_points))
        / (u64::from(max_points) * 2);
    (raw as u32).clamp(SWISS_MIN_WIN_PCT_BPS, BPS_SCALE)
}

fn raw_pct_bps(points: u32, max_points: u32) -> u32 {
    if max_points == 0 {
        return 0;
    }
    let raw = ((u64::from(points) * u64::from(BPS_SCALE) * 2) + u64::from(max_points))
        / (u64::from(max_points) * 2);
    (raw as u32).min(BPS_SCALE)
}

fn average_bps(values: impl Iterator<Item = u32>) -> u32 {
    let mut sum = 0u64;
    let mut count = 0u64;
    for val in values {
        sum += u64::from(val);
        count += 1;
    }
    if count == 0 {
        return SWISS_MIN_WIN_PCT_BPS;
    }
    (((sum * 2) + count) / (count * 2)) as u32
}

fn average_bps_zero_default(values: impl Iterator<Item = u32>) -> u32 {
    let mut sum = 0u64;
    let mut count = 0u64;
    for val in values {
        sum += u64::from(val);
        count += 1;
    }
    if count == 0 {
        return 0;
    }
    (((sum * 2) + count) / (count * 2)) as u32
}

fn validate_commander_result(
    seats: &[String],
    result: &CommanderPodResult,
) -> Result<(), MatchmakerError> {
    match result {
        CommanderPodResult::SingleWinner { winner_id } => {
            if !seats.iter().any(|s| s == winner_id) {
                return Err(MatchmakerError::UnknownPlayer(winner_id.clone()));
            }
            Ok(())
        }
        CommanderPodResult::PodDraw => Ok(()),
        CommanderPodResult::CustomPoints { points } => {
            for seat in seats {
                let Some(val) = points.get(seat) else {
                    return Err(MatchmakerError::InvalidMatchResult(format!(
                        "missing custom point entry for seated player '{seat}'"
                    )));
                };
                if !matches!(
                    *val,
                    COMMANDER_LOSS_PTS | COMMANDER_DRAW_PTS | COMMANDER_WIN_PTS
                ) {
                    return Err(MatchmakerError::InvalidMatchResult(format!(
                        "invalid Commander point value {val} for '{seat}' (allowed: 0, 1, 5)"
                    )));
                }
            }
            for key in points.keys() {
                if !seats.iter().any(|s| s == key) {
                    return Err(MatchmakerError::UnknownPlayer(key.clone()));
                }
            }
            Ok(())
        }
    }
}

fn commander_points_for_seat(result: &CommanderPodResult, seat: &str) -> u32 {
    match result {
        CommanderPodResult::SingleWinner { winner_id } => {
            if winner_id == seat {
                COMMANDER_WIN_PTS
            } else {
                COMMANDER_LOSS_PTS
            }
        }
        CommanderPodResult::PodDraw => COMMANDER_DRAW_PTS,
        CommanderPodResult::CustomPoints { points } => {
            points.get(seat).copied().unwrap_or(COMMANDER_LOSS_PTS)
        }
    }
}

fn find_swiss_matching(
    players: &[String],
    past_opponents: &BTreeSet<(String, String)>,
) -> Vec<(String, String, bool)> {
    let n = players.len();
    let mut used = vec![false; n];
    let mut out = Vec::with_capacity(n / 2);

    // First attempt exact rematch-free backtracking.
    if backtrack_pairings(players, past_opponents, &mut used, &mut out, false) {
        return out;
    }

    // Fallback: greedy pairing allowing rematches only when necessary.
    used.fill(false);
    out.clear();
    for i in 0..n {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut chosen: Option<(usize, bool)> = None;
        for j in (i + 1)..n {
            if !used[j] && !past_opponents.contains(&ordered_pair(&players[i], &players[j])) {
                chosen = Some((j, false));
                break;
            }
        }
        if chosen.is_none()
            && let Some((j, _)) = used
                .iter()
                .enumerate()
                .skip(i + 1)
                .find(|(_, flag)| !**flag)
        {
            chosen = Some((j, true));
        }
        if let Some((j, is_rematch)) = chosen {
            used[j] = true;
            out.push((players[i].clone(), players[j].clone(), is_rematch));
        }
    }
    out
}

fn backtrack_pairings(
    players: &[String],
    past_opponents: &BTreeSet<(String, String)>,
    used: &mut [bool],
    out: &mut Vec<(String, String, bool)>,
    allow_rematch: bool,
) -> bool {
    let Some(first) = used.iter().position(|u| !*u) else {
        return true;
    };
    used[first] = true;

    for second in (first + 1)..players.len() {
        if used[second] {
            continue;
        }
        let is_rematch = past_opponents.contains(&ordered_pair(&players[first], &players[second]));
        if is_rematch && !allow_rematch {
            continue;
        }
        used[second] = true;
        out.push((players[first].clone(), players[second].clone(), is_rematch));
        if backtrack_pairings(players, past_opponents, used, out, allow_rematch) {
            return true;
        }
        let _ = out.pop();
        used[second] = false;
    }

    used[first] = false;
    false
}
