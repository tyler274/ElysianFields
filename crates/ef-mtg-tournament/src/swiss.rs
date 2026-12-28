//! Deterministic Best-of-3 Swiss and 4-player pod Swiss pairing & OMW% standings engine.
//!
//! Supports:
//! - 2-player Bo3 Swiss: [`TournamentFormat::ConstructedBo3`], [`TournamentFormat::DuelCommander1v1`]
//! - 4-player pod Swiss: [`TournamentFormat::CompetitiveEdh4p`], [`TournamentFormat::Commander4p`]
//!
//! Enforces rematch avoidance, accurate Opponent Match Win Percentage (OMW%) with the standard
//! `0.33` minimum floor, real [`ef_mtg_rules::GameEngine`] match execution, and full invariant
//! verification.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_corpus::fnv1a_64;
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::TournamentError;
use crate::corpus_runner::SplitMixNextUsizeExt;
use crate::corpus_runner::{
    DEFAULT_MAX_TURNS_PER_GAME, GameOutcomeKind, SplitMix64, simulate_bo3_with_scores,
    simulate_single_game,
};
use crate::formats::TournamentFormat;

/// Standard minimum floor for Match Win Percentage when computing OMW%.
pub const MIN_MWP_FLOOR: f32 = 0.33;

/// Maximum players accepted by [`run_swiss_tournament`].
pub const MAX_SWISS_PLAYERS: usize = 256;

/// Maximum rounds accepted by [`run_swiss_tournament`].
pub const MAX_SWISS_ROUNDS: usize = 64;

/// Maximum recursive nodes explored by repeat-free Swiss backtracking.
const MAX_SWISS_BACKTRACK_NODES: usize = 4_096;

/// Configuration for [`run_swiss_tournament`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwissTournamentConfig {
    /// Total number of registered players (must be a multiple of 2 or 4 per format).
    pub player_count: usize,
    /// Number of Swiss rounds to run.
    pub rounds: usize,
    /// Tournament format (`ConstructedBo3`, `DuelCommander1v1`, `CompetitiveEdh4p`, `Commander4p`).
    pub format: TournamentFormat,
    /// Root deterministic seed for seating shuffles and match simulations.
    pub seed: u64,
}

/// Completed match record emitted for each Swiss table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwissMatchResult {
    /// 1-based Swiss round number.
    pub round: usize,
    /// 0-based table index within the round.
    pub table_index: usize,
    /// Seated players at this table.
    pub players: Vec<PlayerId>,
    /// Winning player, if decisive.
    pub winner: Option<PlayerId>,
    /// `true` when the match ended in a draw.
    pub is_draw: bool,
    /// Per-player game score (games won in Bo3; `1`/`0` in single-game pods).
    pub game_scores: Vec<(PlayerId, u32)>,
}

/// Final standings row for a single tournament competitor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerStanding {
    /// Competitor identifier.
    pub player_id: PlayerId,
    /// Total match points (`3 * wins + draws`).
    pub match_points: u32,
    /// Decisive match wins.
    pub wins: u32,
    /// Match losses.
    pub losses: u32,
    /// Match draws.
    pub draws: u32,
    /// Opponent Match Win Percentage (floored per opponent at `0.33`).
    pub omw_pct: f32,
}

/// Complete report emitted by [`run_swiss_tournament`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwissTournamentReport {
    /// Executed format.
    pub format: TournamentFormat,
    /// Number of Swiss rounds completed.
    pub rounds_completed: usize,
    /// Total matches played across all rounds.
    pub total_matches: usize,
    /// Chronological list of all match results.
    pub matches: Vec<SwissMatchResult>,
    /// Final sorted standings (rank 1 at index `0`).
    pub standings: Vec<PlayerStanding>,
    /// Top-ranked champion player ID.
    pub champion_id: Option<PlayerId>,
    /// Any pairing, scoring, or simulation invariant violations detected.
    pub invariant_violations: Vec<String>,
    /// `true` when zero invariant violations occurred.
    pub passed: bool,
    /// Deterministic 64-bit FNV-1a digest of the tournament results and standings.
    pub tournament_hash: u64,
}

#[derive(Debug, Clone, Default)]
struct MutableRecord {
    wins: u32,
    losses: u32,
    draws: u32,
    opponents: Vec<PlayerId>,
    faced_counts: BTreeMap<PlayerId, usize>,
}

impl MutableRecord {
    const fn match_points(&self) -> u32 {
        self.wins.saturating_mul(3).saturating_add(self.draws)
    }

    const fn matches_played(&self) -> u32 {
        self.wins
            .saturating_add(self.losses)
            .saturating_add(self.draws)
    }

    fn match_win_pct(&self) -> f32 {
        let played = self.matches_played();
        if played == 0 {
            return MIN_MWP_FLOOR;
        }
        let raw = self.match_points() as f32 / (3.0 * played as f32);
        raw.max(MIN_MWP_FLOOR)
    }

    fn prior_meetings(&self, other: PlayerId) -> usize {
        self.faced_counts.get(&other).copied().unwrap_or(0)
    }
}

/// Runs a deterministic Swiss tournament with rematch avoidance and OMW% tiebreakers.
pub fn run_swiss_tournament(
    cfg: &SwissTournamentConfig,
) -> Result<SwissTournamentReport, TournamentError> {
    let table_size = match cfg.format {
        TournamentFormat::ConstructedBo3 | TournamentFormat::DuelCommander1v1 => 2,
        TournamentFormat::CompetitiveEdh4p | TournamentFormat::Commander4p => 4,
        other => return Err(TournamentError::UnsupportedSwissFormat(other)),
    };

    if cfg.rounds == 0 || cfg.rounds > MAX_SWISS_ROUNDS {
        return Err(TournamentError::InvalidRoundCount(cfg.rounds));
    }
    if cfg.player_count < table_size
        || cfg.player_count > MAX_SWISS_PLAYERS
        || !cfg.player_count.is_multiple_of(table_size)
    {
        return Err(TournamentError::InvalidPlayerCount {
            format: cfg.format,
            player_count: cfg.player_count,
            required_multiple: table_size,
        });
    }

    let mut players: Vec<PlayerId> = (1..=u32::try_from(cfg.player_count).unwrap_or(8))
        .map(PlayerId)
        .collect();
    let mut records: BTreeMap<PlayerId, MutableRecord> = players
        .iter()
        .copied()
        .map(|pid| (pid, MutableRecord::default()))
        .collect();

    // Deterministic Round 1 shuffle.
    let mut rng = SplitMix64::new(cfg.seed);
    for i in (1..players.len()).rev() {
        let j = rng.next_usize(i + 1);
        players.swap(i, j);
    }

    let mut matches = Vec::new();
    let mut invariant_violations = Vec::new();

    for round in 1..=cfg.rounds {
        let ordered = if round == 1 {
            players.clone()
        } else {
            rank_players(&players, &records)
        };

        let tables = if table_size == 2 {
            pair_two_player_tables(&ordered, &records)
        } else {
            pair_four_player_pods(&ordered, &records)
        };

        // Verify per-round seating coverage and uniqueness.
        let mut seated_this_round = BTreeSet::new();
        for table in &tables {
            for &pid in table {
                if !seated_this_round.insert(pid) {
                    invariant_violations.push(format!(
                        "round {round}: duplicate player {pid} paired twice"
                    ));
                }
            }
        }
        if seated_this_round.len() != cfg.player_count {
            invariant_violations.push(format!(
                "round {round}: expected {} seated players, got {}",
                cfg.player_count,
                seated_this_round.len()
            ));
        }

        for (table_index, table) in tables.into_iter().enumerate() {
            let match_seed = cfg
                .seed
                .wrapping_add((round as u64).wrapping_mul(0x517C_C1B7_2722_0A95))
                ^ (table_index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);

            let result = if table_size == 2 {
                let pair = [table[0], table[1]];
                let (winner, s0, s1, sim_violations) = simulate_bo3_with_scores(
                    cfg.format,
                    &pair,
                    match_seed,
                    DEFAULT_MAX_TURNS_PER_GAME,
                );
                for v in sim_violations {
                    invariant_violations.push(format!("round {round} table {table_index}: {v}"));
                }
                SwissMatchResult {
                    round,
                    table_index,
                    players: table.clone(),
                    winner,
                    is_draw: winner.is_none(),
                    game_scores: vec![(pair[0], s0), (pair[1], s1)],
                }
            } else {
                let game = simulate_single_game(
                    cfg.format,
                    &table,
                    match_seed,
                    DEFAULT_MAX_TURNS_PER_GAME,
                );
                for v in game.invariant_violations {
                    invariant_violations.push(format!("round {round} table {table_index}: {v}"));
                }
                let winner = match game.outcome {
                    GameOutcomeKind::Winner(w) | GameOutcomeKind::StarPairWin(w) => Some(w),
                    _ => None,
                };
                let scores = table
                    .iter()
                    .copied()
                    .map(|pid| (pid, u32::from(winner == Some(pid))))
                    .collect();
                SwissMatchResult {
                    round,
                    table_index,
                    players: table.clone(),
                    winner,
                    is_draw: winner.is_none(),
                    game_scores: scores,
                }
            };

            // Update win/loss/draw records and opponent history.
            for &pid in &result.players {
                if let Some(rec) = records.get_mut(&pid) {
                    if result.is_draw {
                        rec.draws = rec.draws.saturating_add(1);
                    } else if result.winner == Some(pid) {
                        rec.wins = rec.wins.saturating_add(1);
                    } else {
                        rec.losses = rec.losses.saturating_add(1);
                    }
                    for &opp in &result.players {
                        if opp != pid {
                            rec.opponents.push(opp);
                            let count = rec.faced_counts.entry(opp).or_insert(0);
                            *count = count.saturating_add(1);
                        }
                    }
                }
            }

            matches.push(result);
        }
    }

    let standings = build_standings(&players, &records);

    // Verify final standing invariants.
    for row in &standings {
        let total = row
            .wins
            .saturating_add(row.losses)
            .saturating_add(row.draws);
        if total as usize != cfg.rounds {
            invariant_violations.push(format!(
                "player {}: played {total} matches, expected {}",
                row.player_id, cfg.rounds
            ));
        }
        let expected_pts = row.wins.saturating_mul(3).saturating_add(row.draws);
        if row.match_points != expected_pts {
            invariant_violations.push(format!(
                "player {}: points {} != expected {expected_pts}",
                row.player_id, row.match_points
            ));
        }
        if !(MIN_MWP_FLOOR - 1e-5..=1.0 + 1e-5).contains(&row.omw_pct) {
            invariant_violations.push(format!(
                "player {}: OMW% {} out of bounds [{MIN_MWP_FLOOR}, 1.0]",
                row.player_id, row.omw_pct
            ));
        }
    }

    let champion_id = standings.first().map(|s| s.player_id);

    let mut digest = String::new();
    digest.push_str(&format!(
        "{}|{}|{}|{}\n",
        cfg.format.as_str(),
        cfg.player_count,
        cfg.rounds,
        cfg.seed
    ));
    for m in &matches {
        digest.push_str(&format!(
            "r{}t{}|{:?}|{:?}|{}\n",
            m.round, m.table_index, m.players, m.winner, m.is_draw
        ));
    }
    for s in &standings {
        digest.push_str(&format!(
            "{}|{}|{}|{}|{}|{:.5}\n",
            s.player_id, s.match_points, s.wins, s.losses, s.draws, s.omw_pct
        ));
    }
    let tournament_hash = fnv1a_64(digest.as_bytes());
    let passed = invariant_violations.is_empty();

    Ok(SwissTournamentReport {
        format: cfg.format,
        rounds_completed: cfg.rounds,
        total_matches: matches.len(),
        matches,
        standings,
        champion_id,
        invariant_violations,
        passed,
        tournament_hash,
    })
}

fn compute_omw(pid: PlayerId, records: &BTreeMap<PlayerId, MutableRecord>) -> f32 {
    let Some(rec) = records.get(&pid) else {
        return MIN_MWP_FLOOR;
    };
    if rec.opponents.is_empty() {
        return MIN_MWP_FLOOR;
    }
    let sum: f32 = rec
        .opponents
        .iter()
        .map(|opp| {
            records
                .get(opp)
                .map_or(MIN_MWP_FLOOR, MutableRecord::match_win_pct)
        })
        .sum();
    (sum / rec.opponents.len() as f32).max(MIN_MWP_FLOOR)
}

fn rank_players(
    players: &[PlayerId],
    records: &BTreeMap<PlayerId, MutableRecord>,
) -> Vec<PlayerId> {
    let mut ranked = players.to_vec();
    ranked.sort_by(|&a, &b| {
        let ra = &records[&a];
        let rb = &records[&b];
        rb.match_points()
            .cmp(&ra.match_points())
            .then_with(|| compute_omw(b, records).total_cmp(&compute_omw(a, records)))
            .then_with(|| rb.wins.cmp(&ra.wins))
            .then_with(|| a.cmp(&b))
    });
    ranked
}

fn build_standings(
    players: &[PlayerId],
    records: &BTreeMap<PlayerId, MutableRecord>,
) -> Vec<PlayerStanding> {
    let ordered = rank_players(players, records);
    ordered
        .into_iter()
        .map(|pid| {
            let rec = &records[&pid];
            PlayerStanding {
                player_id: pid,
                match_points: rec.match_points(),
                wins: rec.wins,
                losses: rec.losses,
                draws: rec.draws,
                omw_pct: compute_omw(pid, records),
            }
        })
        .collect()
}

/// Deterministic point-sorted 2-player pairing with backtracking to avoid rematches.
fn pair_two_player_tables(
    ordered: &[PlayerId],
    records: &BTreeMap<PlayerId, MutableRecord>,
) -> Vec<Vec<PlayerId>> {
    let mut result = Vec::with_capacity(ordered.len() / 2);
    let mut budget = MAX_SWISS_BACKTRACK_NODES;
    if backtrack_pairs(ordered, records, true, &mut budget, &mut result) {
        return result;
    }
    // Fallback when rounds exceed unique opponent count: allow rematches while keeping order.
    result.clear();
    let mut fallback_budget = MAX_SWISS_BACKTRACK_NODES;
    let _ = backtrack_pairs(ordered, records, false, &mut fallback_budget, &mut result);
    result
}

fn backtrack_pairs(
    remaining: &[PlayerId],
    records: &BTreeMap<PlayerId, MutableRecord>,
    forbid_rematches: bool,
    remaining_nodes: &mut usize,
    out: &mut Vec<Vec<PlayerId>>,
) -> bool {
    if remaining.is_empty() {
        return true;
    }
    if *remaining_nodes == 0 {
        return false;
    }
    *remaining_nodes -= 1;
    let first = remaining[0];
    let first_rec = &records[&first];
    for idx in 1..remaining.len() {
        let candidate = remaining[idx];
        if forbid_rematches && first_rec.prior_meetings(candidate) > 0 {
            continue;
        }
        let next_remaining: Vec<PlayerId> = remaining
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(pos, p)| (pos != 0 && pos != idx).then_some(p))
            .collect();
        out.push(vec![first, candidate]);
        if backtrack_pairs(
            &next_remaining,
            records,
            forbid_rematches,
            remaining_nodes,
            out,
        ) {
            return true;
        }
        let _ = out.pop();
    }
    false
}

/// Deterministic point-sorted 4-player pod pairing minimizing repeat tablemates.
fn pair_four_player_pods(
    ordered: &[PlayerId],
    records: &BTreeMap<PlayerId, MutableRecord>,
) -> Vec<Vec<PlayerId>> {
    let mut remaining = ordered.to_vec();
    let mut pods = Vec::with_capacity(ordered.len() / 4);

    while remaining.len() >= 4 {
        let mut pod = vec![remaining.remove(0)];
        while pod.len() < 4 {
            let mut best_idx = 0usize;
            let mut best_meetings = usize::MAX;
            for (idx, &candidate) in remaining.iter().enumerate() {
                let meetings: usize = pod
                    .iter()
                    .map(|&member| records[&member].prior_meetings(candidate))
                    .sum();
                if meetings < best_meetings {
                    best_meetings = meetings;
                    best_idx = idx;
                }
            }
            pod.push(remaining.remove(best_idx));
        }
        pods.push(pod);
    }

    pods
}
