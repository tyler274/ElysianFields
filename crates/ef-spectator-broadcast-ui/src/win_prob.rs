//! Deterministic pure-integer multi-player win-probability estimation and trendline tracking.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

/// Exact basis-point sum enforced for every non-empty [`WinProbSample`].
pub const TOTAL_WIN_PROB_BPS: u16 = 10_000;

/// Lethal single-commander damage threshold in Commander format.
pub const LETHAL_COMMANDER_DAMAGE: i32 = 21;

/// Per-seat public inputs fed into [`compute_win_probability_bps`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WinProbInput {
    /// Player seat identifier.
    pub player_id: PlayerId,
    /// Current life total (values `<= 0` mark the seat eliminated).
    pub life: i32,
    /// Number of cards in hand.
    pub hand_count: usize,
    /// Abstracted board threat value (non-negative integer).
    pub board_threat: u32,
    /// Highest commander damage taken from any single opposing commander (`>= 21` eliminates).
    pub commander_damage_taken: i32,
}

impl WinProbInput {
    /// Returns `true` if this seat is eliminated by zero life or lethal commander damage.
    #[must_use]
    pub const fn is_eliminated(&self) -> bool {
        self.life <= 0 || self.commander_damage_taken >= LETHAL_COMMANDER_DAMAGE
    }
}

/// Snapshot of deterministic win-probability shares across all seats at a single tick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WinProbSample {
    /// Simulation tick corresponding to this sample.
    pub tick: u64,
    /// Sorted `(player_id, bps)` entries summing to [`TOTAL_WIN_PROB_BPS`] when non-empty.
    pub seat_probs_bps: Vec<(PlayerId, u16)>,
}

impl WinProbSample {
    /// Returns the basis-point probability assigned to `player_id`, if present.
    #[must_use]
    pub fn prob_for(&self, player_id: PlayerId) -> Option<u16> {
        self.seat_probs_bps
            .iter()
            .find(|(id, _)| *id == player_id)
            .map(|(_, bps)| *bps)
    }

    /// Returns the sum of all basis-point entries inside this sample.
    #[must_use]
    pub fn total_bps(&self) -> u32 {
        self.seat_probs_bps
            .iter()
            .map(|(_, bps)| u32::from(*bps))
            .sum()
    }
}

/// Largest consecutive win-probability swing detected inside a [`WinProbHistory`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WinProbSwing {
    /// Player experiencing the swing.
    pub player_id: PlayerId,
    /// Earlier sample tick.
    pub from_tick: u64,
    /// Later sample tick.
    pub to_tick: u64,
    /// Earlier probability share in basis points.
    pub from_bps: u16,
    /// Later probability share in basis points.
    pub to_bps: u16,
    /// Signed change (`to_bps - from_bps`).
    pub delta_bps: i32,
}

fn seat_strength_score(seat: &WinProbInput) -> u128 {
    if seat.is_eliminated() {
        return 0;
    }
    let life_pts = u128::from(seat.life.clamp(0, 120).unsigned_abs()) * 100;
    let hand_pts = u128::from(seat.hand_count.min(20) as u64) * 350;
    let threat_pts = u128::from(seat.board_threat.min(200)) * 180;
    let cmdr_taken = seat.commander_damage_taken.max(0);
    let remaining_buffer = u128::from((LETHAL_COMMANDER_DAMAGE - cmdr_taken + 1).unsigned_abs());
    let divisor = u128::from((LETHAL_COMMANDER_DAMAGE + 1).unsigned_abs());

    let weighted = (life_pts + hand_pts + threat_pts) * remaining_buffer / divisor;
    weighted.max(1)
}

/// Computes deterministic multi-player win probabilities in basis points using pure integer math.
///
/// Uses life total, hand size, board threat, and commander-damage pressure with largest-remainder
/// apportionment so non-empty outputs ALWAYS sum to exactly [`TOTAL_WIN_PROB_BPS`] (`10_000`).
/// Ties are broken deterministically by lowest [`PlayerId`].
#[must_use]
pub fn compute_win_probability_bps(seats: &[WinProbInput]) -> Vec<(PlayerId, u16)> {
    if seats.is_empty() {
        return Vec::new();
    }

    let mut ordered: Vec<&WinProbInput> = seats.iter().collect();
    ordered.sort_by_key(|seat| seat.player_id);

    let mut scores: Vec<u128> = ordered
        .iter()
        .map(|seat| seat_strength_score(seat))
        .collect();
    let mut total_score: u128 = scores.iter().copied().sum();

    if total_score == 0 {
        // All seats eliminated simultaneously: split evenly with deterministic tie-break.
        scores.fill(1);
        total_score = scores.len() as u128;
    }

    let total_bps = u128::from(TOTAL_WIN_PROB_BPS);
    let mut allocations: Vec<(PlayerId, u16)> = Vec::with_capacity(ordered.len());
    let mut remainders: Vec<(u128, PlayerId, usize)> = Vec::with_capacity(ordered.len());
    let mut assigned_sum: u32 = 0;

    for (idx, (seat, score)) in ordered.iter().zip(scores.iter()).enumerate() {
        let numerator = score * total_bps;
        let floor_bps = (numerator / total_score) as u16;
        let rem = numerator % total_score;
        assigned_sum += u32::from(floor_bps);
        allocations.push((seat.player_id, floor_bps));
        remainders.push((rem, seat.player_id, idx));
    }

    let leftover =
        usize::try_from(u32::from(TOTAL_WIN_PROB_BPS).saturating_sub(assigned_sum)).unwrap_or(0);
    remainders.sort_by_key(|(rem, player_id, _)| (Reverse(*rem), *player_id));
    for (_, _, idx) in remainders.into_iter().take(leftover) {
        allocations[idx].1 += 1;
    }

    allocations
}

/// Ordered time-series history of [`WinProbSample`] entries for broadcast trendlines.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WinProbHistory {
    samples: Vec<WinProbSample>,
}

impl WinProbHistory {
    /// Creates an empty win-probability history.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Computes and records a sample at `tick`, replacing any existing sample with the same tick.
    pub fn record(&mut self, tick: u64, seats: &[WinProbInput]) -> WinProbSample {
        let sample = WinProbSample {
            tick,
            seat_probs_bps: compute_win_probability_bps(seats),
        };
        if let Some(existing) = self.samples.iter_mut().find(|s| s.tick == tick) {
            *existing = sample.clone();
        } else {
            self.samples.push(sample.clone());
            self.samples.sort_by_key(|s| s.tick);
        }
        sample
    }

    /// Chronologically ordered samples recorded in this history.
    #[must_use]
    pub fn samples(&self) -> &[WinProbSample] {
        &self.samples
    }

    /// Most recent recorded sample, if any.
    #[must_use]
    pub fn latest(&self) -> Option<&WinProbSample> {
        self.samples.last()
    }

    /// Number of recorded samples.
    #[must_use]
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    /// Returns `true` when no samples have been recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// Returns `(tick, bps)` trendline points for `player_id` in chronological order.
    #[must_use]
    pub fn trendline_for(&self, player_id: PlayerId) -> Vec<(u64, u16)> {
        self.samples
            .iter()
            .filter_map(|sample| sample.prob_for(player_id).map(|bps| (sample.tick, bps)))
            .collect()
    }

    /// Returns the leading `(player_id, bps)` at `tick`, breaking ties by lowest [`PlayerId`].
    #[must_use]
    pub fn leader_at(&self, tick: u64) -> Option<(PlayerId, u16)> {
        let sample = self.samples.iter().find(|s| s.tick == tick)?;
        sample
            .seat_probs_bps
            .iter()
            .copied()
            .max_by_key(|(id, bps)| (*bps, Reverse(*id)))
    }

    /// Returns the largest consecutive absolute swing across all seats, if at least two samples exist.
    #[must_use]
    pub fn largest_swing(&self) -> Option<WinProbSwing> {
        let mut best: Option<WinProbSwing> = None;
        for pair in self.samples.windows(2) {
            let prev = &pair[0];
            let next = &pair[1];
            let prev_map: BTreeMap<PlayerId, u16> = prev.seat_probs_bps.iter().copied().collect();
            for &(player_id, to_bps) in &next.seat_probs_bps {
                let Some(&from_bps) = prev_map.get(&player_id) else {
                    continue;
                };
                let delta_bps = i32::from(to_bps) - i32::from(from_bps);
                let candidate = WinProbSwing {
                    player_id,
                    from_tick: prev.tick,
                    to_tick: next.tick,
                    from_bps,
                    to_bps,
                    delta_bps,
                };
                let replace = match best {
                    None => true,
                    Some(current) => {
                        let cand_mag = candidate.delta_bps.unsigned_abs();
                        let curr_mag = current.delta_bps.unsigned_abs();
                        (
                            cand_mag,
                            Reverse(candidate.to_tick),
                            Reverse(candidate.player_id),
                        ) > (
                            curr_mag,
                            Reverse(current.to_tick),
                            Reverse(current.player_id),
                        )
                    }
                };
                if replace {
                    best = Some(candidate);
                }
            }
        }
        best
    }

    /// Returns the largest consecutive absolute swing for a specific seat.
    #[must_use]
    pub fn largest_swing_for(&self, player_id: PlayerId) -> Option<WinProbSwing> {
        let mut best: Option<WinProbSwing> = None;
        for pair in self.samples.windows(2) {
            let (Some(from_bps), Some(to_bps)) =
                (pair[0].prob_for(player_id), pair[1].prob_for(player_id))
            else {
                continue;
            };
            let delta_bps = i32::from(to_bps) - i32::from(from_bps);
            let candidate = WinProbSwing {
                player_id,
                from_tick: pair[0].tick,
                to_tick: pair[1].tick,
                from_bps,
                to_bps,
                delta_bps,
            };
            let replace = match best {
                None => true,
                Some(current) => {
                    candidate.delta_bps.unsigned_abs() > current.delta_bps.unsigned_abs()
                }
            };
            if replace {
                best = Some(candidate);
            }
        }
        best
    }

    /// Returns `true` when every non-empty sample sums to exactly [`TOTAL_WIN_PROB_BPS`].
    #[must_use]
    pub fn is_balanced(&self) -> bool {
        self.samples.iter().all(|sample| {
            sample.seat_probs_bps.is_empty() || sample.total_bps() == u32::from(TOTAL_WIN_PROB_BPS)
        })
    }
}
