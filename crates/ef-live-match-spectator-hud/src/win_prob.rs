//! Heuristic pure-integer win-probability estimation and turn timeline sparkline.

use std::cmp::Reverse;

use serde::{Deserialize, Serialize};

/// Exact basis-point sum guaranteed for every non-empty win-probability distribution.
pub const TOTAL_WIN_PROB_BPS: u16 = 10_000;

/// Single-commander lethal damage threshold.
pub const LETHAL_COMMANDER_DAMAGE: i32 = 21;

/// Lethal poison counter threshold.
pub const LETHAL_POISON_COUNTERS: u32 = 10;

/// Per-seat public board state contributing to heuristic win probability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatWinProbInput {
    /// Stable seat identifier (e.g. `1..=4`).
    pub seat_id: u8,
    /// Display name rendered on the broadcast HUD bar.
    pub display_name: String,
    /// Current life total (`<= 0` marks seat eliminated).
    pub life: i32,
    /// Total creature power controlled on the battlefield.
    pub board_power: u32,
    /// Total creature toughness controlled on the battlefield.
    pub board_toughness: u32,
    /// Number of cards currently in hand (card advantage).
    pub hand_count: u32,
    /// Total untapped mana sources currently available.
    pub open_mana: u32,
    /// Highest commander damage received from any single opposing commander.
    pub commander_damage_taken: i32,
    /// Total poison counters on this player.
    pub poison_counters: u32,
    /// Whether this player currently holds the Monarch crown.
    pub is_monarch: bool,
    /// Whether this player currently holds the Initiative.
    pub has_initiative: bool,
}

impl SeatWinProbInput {
    /// Returns `true` if the seat is eliminated by life, commander damage, or poison.
    #[must_use]
    pub const fn is_eliminated(&self) -> bool {
        self.life <= 0
            || self.commander_damage_taken >= LETHAL_COMMANDER_DAMAGE
            || self.poison_counters >= LETHAL_POISON_COUNTERS
    }
}

/// Output entry for a single seat inside the win-probability bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatWinProb {
    /// Seat identifier.
    pub seat_id: u8,
    /// Share of match win probability in basis points (`0..=10_000`).
    pub win_prob_bps: u16,
    /// Whether this seat is eliminated in the evaluated frame.
    pub eliminated: bool,
}

/// Historical turn-indexed win-probability snapshot used for sparkline rendering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WinProbSparkPoint {
    /// Simulation tick when this sample was captured.
    pub tick: u64,
    /// Match turn number associated with this sample.
    pub turn: u32,
    /// Per-seat probabilities sorted by `seat_id`, summing strictly to [`TOTAL_WIN_PROB_BPS`].
    pub seats: Vec<SeatWinProb>,
}

impl WinProbSparkPoint {
    /// Returns the total basis points summed across all seats in this sample.
    #[must_use]
    pub fn total_bps(&self) -> u32 {
        self.seats.iter().map(|s| u32::from(s.win_prob_bps)).sum()
    }

    /// Looks up the probability share for `seat_id`.
    #[must_use]
    pub fn prob_for(&self, seat_id: u8) -> Option<u16> {
        self.seats
            .iter()
            .find(|s| s.seat_id == seat_id)
            .map(|s| s.win_prob_bps)
    }
}

fn seat_strength_score(seat: &SeatWinProbInput) -> u128 {
    if seat.is_eliminated() {
        return 0;
    }

    // Clamp extreme inputs so arbitrary large numbers cannot saturate or skew integer math.
    let life_score = u128::from(seat.life.clamp(0, 120).unsigned_abs()) * 90;
    let power_score = u128::from(seat.board_power.min(200)) * 220;
    let toughness_score = u128::from(seat.board_toughness.min(200)) * 110;
    let card_adv_score = u128::from(seat.hand_count.min(30)) * 340;
    let mana_score = u128::from(seat.open_mana.min(30)) * 160;
    let crown_score = u128::from(u8::from(seat.is_monarch)) * 650
        + u128::from(u8::from(seat.has_initiative)) * 750;

    let raw =
        life_score + power_score + toughness_score + card_adv_score + mana_score + crown_score;

    // Proximity multipliers: commander damage (21 lethal) and poison (10 lethal).
    let cmdr_taken = seat
        .commander_damage_taken
        .clamp(0, LETHAL_COMMANDER_DAMAGE);
    let cmdr_remaining = u128::from((LETHAL_COMMANDER_DAMAGE - cmdr_taken + 1).unsigned_abs());
    let cmdr_divisor = u128::from((LETHAL_COMMANDER_DAMAGE + 1).unsigned_abs());

    let poison_remaining =
        u128::from(LETHAL_POISON_COUNTERS - seat.poison_counters.min(LETHAL_POISON_COUNTERS) + 1);
    let poison_divisor = u128::from(LETHAL_POISON_COUNTERS + 1);

    let scaled = raw * cmdr_remaining * poison_remaining / (cmdr_divisor * poison_divisor);
    scaled.max(1)
}

/// Computes deterministic pure-integer win probabilities in basis points using largest-remainder
/// apportionment (Hamilton method).
///
/// For any non-empty input slice, the returned `win_prob_bps` values ALWAYS sum strictly to
/// [`TOTAL_WIN_PROB_BPS`] (`10_000`), sorted ascending by `seat_id`.
#[must_use]
pub fn compute_win_prob_bps(seats: &[SeatWinProbInput]) -> Vec<SeatWinProb> {
    if seats.is_empty() {
        return Vec::new();
    }

    let mut ordered: Vec<&SeatWinProbInput> = seats.iter().collect();
    ordered.sort_by_key(|s| s.seat_id);

    let mut scores: Vec<u128> = ordered.iter().map(|s| seat_strength_score(s)).collect();
    let total_score: u128 = scores.iter().copied().sum();

    let all_eliminated = total_score == 0;
    let effective_total = if all_eliminated {
        scores.fill(1);
        ordered.len() as u128
    } else {
        total_score
    };

    let target = u128::from(TOTAL_WIN_PROB_BPS);
    let mut base: Vec<u16> = Vec::with_capacity(ordered.len());
    let mut remainders: Vec<(u128, u8, usize)> = Vec::with_capacity(ordered.len());
    let mut allocated: u32 = 0;

    for (idx, (seat, score)) in ordered.iter().zip(scores.iter()).enumerate() {
        let numerator = (*score) * target;
        let q = (numerator / effective_total) as u16;
        let r = numerator % effective_total;
        base.push(q);
        remainders.push((r, seat.seat_id, idx));
        allocated += u32::from(q);
    }

    let leftover = u32::from(TOTAL_WIN_PROB_BPS).saturating_sub(allocated) as usize;
    // Deterministic tie-breaking: largest remainder, then lowest seat_id.
    remainders.sort_by_key(|&(rem, seat_id, _)| (Reverse(rem), seat_id));
    for &(_, _, idx) in remainders.iter().take(leftover) {
        base[idx] = base[idx].saturating_add(1);
    }

    ordered
        .into_iter()
        .zip(base)
        .map(|(seat, win_prob_bps)| SeatWinProb {
            seat_id: seat.seat_id,
            win_prob_bps,
            eliminated: seat.is_eliminated(),
        })
        .collect()
}

/// Extracts a seat-aligned sparkline map `(seat_id, Vec<(turn, bps)>)` from timeline points.
#[must_use]
pub fn extract_seat_sparkline(history: &[WinProbSparkPoint], seat_id: u8) -> Vec<(u32, u16)> {
    history
        .iter()
        .filter_map(|point| point.prob_for(seat_id).map(|bps| (point.turn, bps)))
        .collect()
}
