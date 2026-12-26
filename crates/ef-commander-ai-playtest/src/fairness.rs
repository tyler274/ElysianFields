//! Seat-order bias, basis-point win-rate conservation, and playtest fairness reporting.

use ef_match_controller::fnv1a_64;
use serde::{Deserialize, Serialize};

use crate::pod_runner::{PlaytestError, PodOutcomeKind, PodPlaytestConfig, run_audited_pods};

/// Total basis points representing 100.00% win-rate share.
pub const TOTAL_BASIS_POINTS: u32 = 10_000;

/// Per-seat win count and integer basis-point win-rate share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatWinStats {
    /// Zero-based seat index (`0..4`).
    pub seat: usize,
    /// Total decisive pod wins recorded for this seat.
    pub wins: usize,
    /// Integer basis points (`0..=10_000`); sums to exactly `10_000` when winners exist.
    pub win_rate_bps: u32,
}

/// Aggregated fairness, determinism, loop-guard, and hidden-zone audit report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaytestFairnessReport {
    /// Total 4-player pods executed.
    pub pods_played: usize,
    /// Number of pods terminating with [`PodOutcomeKind::WinnerDecided`].
    pub winners_decided: usize,
    /// Number of pods terminating with [`PodOutcomeKind::LoopGuardDraw`].
    pub loop_draws: usize,
    /// Per-seat win distribution for seats `0..4`.
    pub seat_stats: [SeatWinStats; 4],
    /// Spread between the highest and lowest seat win rates in basis points.
    pub max_seat_skew_bps: u32,
    /// `true` when every pod reproduced an identical replay digest on independent re-run.
    pub replay_determinism_ok: bool,
    /// Total hidden-zone redaction leaks detected across player and spectator views.
    pub hidden_info_leaks: usize,
    /// `true` when replay parity, zero leaks, and win-rate conservation checks all succeeded.
    pub all_checks_passed: bool,
    /// Deterministic FNV-1a 64-bit digest covering the complete report payload.
    pub report_digest: u64,
}

/// Executes a seeded batch of 4-player Commander AI pods and emits a [`PlaytestFairnessReport`].
pub fn run_commander_ai_playtest(
    config: &PodPlaytestConfig,
) -> Result<PlaytestFairnessReport, PlaytestError> {
    let audited = run_audited_pods(config)?;
    let pods_played = audited.len();
    let mut winners_decided = 0_usize;
    let mut loop_draws = 0_usize;
    let mut seat_wins = [0_usize; 4];
    let mut replay_determinism_ok = true;
    let mut hidden_info_leaks = 0_usize;
    let mut digest_buf = format!("seed={}|pods={pods_played}\n", config.seed);

    for entry in &audited {
        replay_determinism_ok &= entry.replay_ok;
        hidden_info_leaks = hidden_info_leaks.saturating_add(entry.hidden_info_leaks);

        match entry.record.outcome {
            PodOutcomeKind::WinnerDecided => {
                winners_decided = winners_decided.saturating_add(1);
                if let Some(seat) = entry.record.winner_seat
                    && let Some(slot) = seat_wins.get_mut(seat)
                {
                    *slot = slot.saturating_add(1);
                }
            }
            PodOutcomeKind::LoopGuardDraw => {
                loop_draws = loop_draws.saturating_add(1);
            }
            PodOutcomeKind::TurnCapReached => {}
        }

        digest_buf.push_str(&format!(
            "pod={}|seed={}|dig={:#018x}|out={:?}|w={:?}|t={}|a={}\n",
            entry.record.pod_index,
            entry.record.seed,
            entry.record.replay_digest,
            entry.record.outcome,
            entry.record.winner_seat,
            entry.record.turns_played,
            entry.record.actions_taken,
        ));
    }

    let win_rates_bps = allocate_basis_points(seat_wins, winners_decided);
    let seat_stats = [
        SeatWinStats {
            seat: 0,
            wins: seat_wins[0],
            win_rate_bps: win_rates_bps[0],
        },
        SeatWinStats {
            seat: 1,
            wins: seat_wins[1],
            win_rate_bps: win_rates_bps[1],
        },
        SeatWinStats {
            seat: 2,
            wins: seat_wins[2],
            win_rate_bps: win_rates_bps[2],
        },
        SeatWinStats {
            seat: 3,
            wins: seat_wins[3],
            win_rate_bps: win_rates_bps[3],
        },
    ];

    let max_bps = win_rates_bps.iter().copied().max().unwrap_or(0);
    let min_bps = win_rates_bps.iter().copied().min().unwrap_or(0);
    let max_seat_skew_bps = max_bps.saturating_sub(min_bps);
    let bps_sum: u32 = win_rates_bps.iter().copied().sum();
    let bps_conserved = if winners_decided > 0 {
        bps_sum == TOTAL_BASIS_POINTS
    } else {
        bps_sum == 0
    };

    let all_checks_passed = pods_played == config.pods_count
        && replay_determinism_ok
        && hidden_info_leaks == 0
        && bps_conserved;

    for stat in &seat_stats {
        digest_buf.push_str(&format!(
            "seat={}|wins={}|bps={}\n",
            stat.seat, stat.wins, stat.win_rate_bps
        ));
    }
    digest_buf.push_str(&format!(
        "skew={max_seat_skew_bps}|det={replay_determinism_ok}|leaks={hidden_info_leaks}|ok={all_checks_passed}\n"
    ));
    let report_digest = fnv1a_64(digest_buf.as_bytes());

    Ok(PlaytestFairnessReport {
        pods_played,
        winners_decided,
        loop_draws,
        seat_stats,
        max_seat_skew_bps,
        replay_determinism_ok,
        hidden_info_leaks,
        all_checks_passed,
        report_digest,
    })
}

/// Runs the canonical deterministic 24-pod Commander AI fairness showcase.
#[must_use]
pub fn run_commander_ai_playtest_showcase() -> PlaytestFairnessReport {
    let config = PodPlaytestConfig::default();
    match run_commander_ai_playtest(&config) {
        Ok(report) => report,
        Err(err) => {
            let digest = fnv1a_64(err.to_string().as_bytes());
            PlaytestFairnessReport {
                pods_played: 0,
                winners_decided: 0,
                loop_draws: 0,
                seat_stats: [
                    SeatWinStats {
                        seat: 0,
                        wins: 0,
                        win_rate_bps: 0,
                    },
                    SeatWinStats {
                        seat: 1,
                        wins: 0,
                        win_rate_bps: 0,
                    },
                    SeatWinStats {
                        seat: 2,
                        wins: 0,
                        win_rate_bps: 0,
                    },
                    SeatWinStats {
                        seat: 3,
                        wins: 0,
                        win_rate_bps: 0,
                    },
                ],
                max_seat_skew_bps: 0,
                replay_determinism_ok: false,
                hidden_info_leaks: 0,
                all_checks_passed: false,
                report_digest: digest,
            }
        }
    }
}

/// Apportions `10_000` integer basis points across 4 seats via largest remainder.
fn allocate_basis_points(wins: [usize; 4], total_winners: usize) -> [u32; 4] {
    if total_winners == 0 {
        return [0; 4];
    }

    let total_u128 = total_winners as u128;
    let total_bps_u128 = u128::from(TOTAL_BASIS_POINTS);
    let mut allocations = [0_u32; 4];
    let mut remainders = [(0_u128, 0_usize); 4];
    let mut assigned = 0_u32;

    for seat in 0..4 {
        let numerator = (wins[seat] as u128) * total_bps_u128;
        let floor_bps = u32::try_from(numerator / total_u128).unwrap_or(0);
        let rem = numerator % total_u128;
        allocations[seat] = floor_bps;
        remainders[seat] = (rem, seat);
        assigned = assigned.saturating_add(floor_bps);
    }

    let mut leftover = TOTAL_BASIS_POINTS.saturating_sub(assigned);
    remainders.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut idx = 0_usize;
    while leftover > 0 {
        let seat = remainders[idx % 4].1;
        allocations[seat] = allocations[seat].saturating_add(1);
        leftover = leftover.saturating_sub(1);
        idx += 1;
    }

    allocations
}
