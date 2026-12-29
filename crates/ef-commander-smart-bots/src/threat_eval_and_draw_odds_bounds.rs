//! Pure-integer 4-player Commander threat evaluation and bounded hypergeometric
//! draw-odds scoring for smart bots.
//!
//! Zero floats, zero `HashMap`/`HashSet`/`std::time`/`rand`, zero-Bevy, `wasm32`-clean,
//! and strictly deterministic. Reuses [`MAX_BPS`] and [`hypergeom_at_least_one_bps`] from
//! [`crate::privacy_odds_and_persona_policy`] and [`URGENT_COMMANDER_DAMAGE_THRESHOLD`]
//! from [`crate::threat`].

use ef_mtg_rules::PlayerStatus;
use serde::{Deserialize, Serialize};

use crate::privacy_odds_and_persona_policy::{MAX_BPS, hypergeom_at_least_one_bps};
use crate::threat::URGENT_COMMANDER_DAMAGE_THRESHOLD;

/// Standard Commander lethal combat damage threshold from a single commander (CR 903.10a).
pub const COMMANDER_LETHAL_DAMAGE: u32 = 21;

/// Number of seats in a standard Commander pod.
pub const COMMANDER_POD_SIZE: usize = 4;

/// Maximum minimum-hit threshold `k` supported by the fixed-stack hypergeometric DP.
pub const MAX_HYPERGEOM_MIN_HITS: u8 = 4;

/// Maximum number of draws accepted by [`evaluate_draw_odds_checked`].
pub const MAX_HYPERGEOM_DRAWS_EXACT_WINDOW: u8 = 20;

/// Fixed-point denominator used to preserve exact probability mass in integer DP.
const DRAW_ODDS_SCALE: u128 = 1_000_000_000;

/// Maximum basis-point weight for commander damage proximity.
pub const MAX_COMMANDER_DMG_FACTOR_BPS: u32 = 3_500;

/// Maximum basis-point weight for battlefield power and evasion.
pub const MAX_BOARD_POWER_FACTOR_BPS: u32 = 2_500;

/// Maximum basis-point weight for public combo pieces and tutors/engines.
pub const MAX_COMBO_FACTOR_BPS: u32 = 2_500;

/// Maximum basis-point weight for public card advantage (hand size + extra draws).
pub const MAX_CARD_ADV_FACTOR_BPS: u32 = 1_500;

/// Public bonus applied to the seat holding the Monarch crown.
pub const MONARCH_THREAT_BONUS_BPS: u32 = 600;

/// Discount applied to a non-urgent truce partner.
pub const TRUCE_THREAT_DISCOUNT_BPS: u32 = 1_200;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const THREAT_ODDS_KANI_HARNESS_COUNT: usize = 2;

/// Validation error returned by checked 4-player threat and draw-odds evaluators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreatOddsError {
    /// Seat index is outside `0..4`.
    InvalidSeatIndex { seat: u8 },
    /// Viewer seat index is outside `0..4`.
    InvalidViewerSeat { seat: u8 },
    /// Population must be at least 1 for checked hypergeometric queries.
    ZeroPopulation,
    /// Success count exceeds total population.
    SuccessesExceedPopulation { successes: u16, population: u16 },
    /// Requested draw count exceeds the bounded exact window.
    TooManyDrawsForWindow { draws: u8, max: u8 },
    /// Requested `min_hits` exceeds [`MAX_HYPERGEOM_MIN_HITS`].
    MinHitsUnsupported { min_hits: u8, max: u8 },
}

/// Strictly public inputs describing one opponent seat in a 4-player Commander pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpponentThreatInput {
    /// Seat index (`0..4`).
    pub seat_index: u8,
    /// Current seat status (`Active` vs eliminated).
    pub status: PlayerStatus,
    /// Public life total.
    pub life_total: u16,
    /// Highest commander combat damage dealt by this seat to any active opponent.
    pub commander_damage_dealt_max: u32,
    /// Highest commander combat damage dealt by this seat directly to the viewer.
    pub commander_damage_to_viewer: u32,
    /// Whether this seat controls a commander on the battlefield.
    pub commander_on_battlefield: bool,
    /// Total creature power publicly controlled by this seat.
    pub board_power: u32,
    /// Count of publicly visible evasive creatures (flying, unblockable, menace, etc.).
    pub evasive_creature_count: u8,
    /// Count of publicly visible combo-piece permanents/spells.
    pub public_combo_pieces: u8,
    /// Count of publicly visible tutors or repeatable value engines.
    pub public_tutor_or_engine_count: u8,
    /// Public hand size (card count only, never identities).
    pub hand_count: u8,
    /// Extra cards drawn beyond normal draw step in the last turn cycle.
    pub extra_cards_drawn_last_cycle: u8,
    /// Whether this seat currently holds the Monarch crown.
    pub is_monarch: bool,
    /// Whether this seat has an active non-aggression truce with the viewer.
    pub has_active_truce_with_viewer: bool,
}

/// Bounded basis-point breakdown of one opponent's Commander threat score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreatComponentBreakdown {
    /// Commander damage proximity component (`0..=3_500`).
    pub commander_damage_bps: u32,
    /// Board power and evasion component (`0..=2_500`).
    pub board_power_bps: u32,
    /// Combo pieces and tutors/engines component (`0..=2_500`).
    pub combo_pieces_bps: u32,
    /// Public card advantage component (`0..=1_500`).
    pub card_advantage_bps: u32,
    /// Monarch crown bonus (`0` or [`MONARCH_THREAT_BONUS_BPS`]).
    pub monarch_bonus_bps: u32,
    /// Truce discount subtracted when not urgent (`0` or [`TRUCE_THREAT_DISCOUNT_BPS`]).
    pub truce_discount_bps: u32,
    /// Clamped total score strictly inside `0..=10_000`.
    pub total_bps: u32,
    /// True when commander damage reaches [`URGENT_COMMANDER_DAMAGE_THRESHOLD`].
    pub urgent_commander_lethal: bool,
}

/// Ranked entry for one opponent seat inside a 4-player pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodSeatThreatEvaluation {
    /// Seat index (`0..4`).
    pub seat_index: u8,
    /// Whether this seat is still active.
    pub active: bool,
    /// Component breakdown and bounded total score.
    pub breakdown: ThreatComponentBreakdown,
}

/// Complete deterministic threat ranking for a 4-player Commander pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodThreatRanking {
    /// Viewing bot seat index (`0..4`).
    pub viewer_seat: u8,
    /// Alive opponents sorted descending by `total_bps`, ties broken by ascending `seat_index`.
    pub ranked_opponents: Vec<PodSeatThreatEvaluation>,
    /// Highest-threat alive opponent, if any.
    pub primary_target: Option<u8>,
    /// Alive opponents whose commander damage triggers the urgent lethal override.
    pub urgent_commander_seats: Vec<u8>,
}

/// Bounded query for hypergeometric draw-odds evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawOddsQuery {
    /// Remaining unseen cards in population (typically library size).
    pub population: u16,
    /// Remaining target cards (outs) inside `population`.
    pub successes: u16,
    /// Cards to draw without replacement.
    pub draws: u8,
    /// Minimum required hits (`0..=4`).
    pub min_hits: u8,
}

/// Bounded integer result of a checked hypergeometric draw-odds query.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawOddsReport {
    /// Probability `P(X >= min_hits)` in basis points (`0..=10_000`).
    pub at_least_k_bps: u32,
    /// Complement `10_000 - at_least_k_bps`.
    pub miss_bps: u32,
    /// Single-draw success density `floor(successes * 10_000 / population)`.
    pub single_draw_rate_bps: u32,
    /// True when the pigeonhole principle guarantees at least `min_hits`.
    pub guaranteed_hit: bool,
    /// True when reaching `min_hits` is mathematically impossible.
    pub impossible_hit: bool,
}

/// Scores commander damage proximity in `0..=MAX_COMMANDER_DMG_FACTOR_BPS`.
#[must_use]
pub const fn score_commander_damage_bps(max_dmg: u32, dmg_to_viewer: u32, on_board: bool) -> u32 {
    let clamped_max = if max_dmg > COMMANDER_LETHAL_DAMAGE {
        COMMANDER_LETHAL_DAMAGE
    } else {
        max_dmg
    };
    let clamped_viewer = if dmg_to_viewer > COMMANDER_LETHAL_DAMAGE {
        COMMANDER_LETHAL_DAMAGE
    } else {
        dmg_to_viewer
    };

    let base = clamped_max.saturating_mul(90); // up to 1_890
    let viewer_focus = clamped_viewer.saturating_mul(50); // up to 1_050
    let board_bonus = if on_board { 300 } else { 0 };
    let urgent_bonus = if clamped_max >= URGENT_COMMANDER_DAMAGE_THRESHOLD {
        260
    } else {
        0
    };
    let sum = base
        .saturating_add(viewer_focus)
        .saturating_add(board_bonus)
        .saturating_add(urgent_bonus);
    if sum > MAX_COMMANDER_DMG_FACTOR_BPS {
        MAX_COMMANDER_DMG_FACTOR_BPS
    } else {
        sum
    }
}

/// Scores battlefield power and evasive creature count in `0..=MAX_BOARD_POWER_FACTOR_BPS`.
#[must_use]
pub const fn score_board_power_bps(board_power: u32, evasive_count: u8) -> u32 {
    let capped_power = if board_power > 40 { 40 } else { board_power };
    let capped_evasive = if evasive_count > 10 {
        10
    } else {
        evasive_count
    };
    let sum = capped_power
        .saturating_mul(45) // up to 1_800
        .saturating_add((capped_evasive as u32).saturating_mul(70)); // up to 700
    if sum > MAX_BOARD_POWER_FACTOR_BPS {
        MAX_BOARD_POWER_FACTOR_BPS
    } else {
        sum
    }
}

/// Scores public combo pieces and tutors/value engines in `0..=MAX_COMBO_FACTOR_BPS`.
#[must_use]
pub const fn score_combo_pieces_bps(combo_pieces: u8, tutors_or_engines: u8) -> u32 {
    let capped_combo = if combo_pieces > 4 { 4 } else { combo_pieces };
    let capped_tutors = if tutors_or_engines > 5 {
        5
    } else {
        tutors_or_engines
    };
    let combo_pts: u32 = match capped_combo {
        0 => 0,
        1 => 450,
        2 => 1_150,
        3 => 1_750,
        _ => 2_000,
    };
    let tutor_pts = (capped_tutors as u32).saturating_mul(100); // up to 500
    let sum = combo_pts.saturating_add(tutor_pts);
    if sum > MAX_COMBO_FACTOR_BPS {
        MAX_COMBO_FACTOR_BPS
    } else {
        sum
    }
}

/// Scores public card advantage (hand size + extra draws) in `0..=MAX_CARD_ADV_FACTOR_BPS`.
#[must_use]
pub const fn score_card_advantage_bps(hand_count: u8, extra_draws: u8) -> u32 {
    let capped_hand = if hand_count > 12 { 12 } else { hand_count };
    let capped_draws = if extra_draws > 6 { 6 } else { extra_draws };
    let sum = (capped_hand as u32)
        .saturating_mul(75) // up to 900
        .saturating_add((capped_draws as u32).saturating_mul(100)); // up to 600
    if sum > MAX_CARD_ADV_FACTOR_BPS {
        MAX_CARD_ADV_FACTOR_BPS
    } else {
        sum
    }
}

/// Pure-integer evaluation of a single opponent seat strictly from public information.
#[must_use]
pub const fn evaluate_opponent_threat_pure(input: OpponentThreatInput) -> ThreatComponentBreakdown {
    if !matches!(input.status, PlayerStatus::Active) {
        return ThreatComponentBreakdown {
            commander_damage_bps: 0,
            board_power_bps: 0,
            combo_pieces_bps: 0,
            card_advantage_bps: 0,
            monarch_bonus_bps: 0,
            truce_discount_bps: 0,
            total_bps: 0,
            urgent_commander_lethal: false,
        };
    }

    let commander_damage_bps = score_commander_damage_bps(
        input.commander_damage_dealt_max,
        input.commander_damage_to_viewer,
        input.commander_on_battlefield,
    );
    let board_power_bps = score_board_power_bps(input.board_power, input.evasive_creature_count);
    let combo_pieces_bps = score_combo_pieces_bps(
        input.public_combo_pieces,
        input.public_tutor_or_engine_count,
    );
    let card_advantage_bps =
        score_card_advantage_bps(input.hand_count, input.extra_cards_drawn_last_cycle);

    let urgent_commander_lethal = input.commander_damage_dealt_max
        >= URGENT_COMMANDER_DAMAGE_THRESHOLD
        || input.commander_damage_to_viewer >= URGENT_COMMANDER_DAMAGE_THRESHOLD;

    let monarch_bonus_bps = if input.is_monarch {
        MONARCH_THREAT_BONUS_BPS
    } else {
        0
    };
    let truce_discount_bps = if input.has_active_truce_with_viewer && !urgent_commander_lethal {
        TRUCE_THREAT_DISCOUNT_BPS
    } else {
        0
    };

    let raw_sum = commander_damage_bps
        .saturating_add(board_power_bps)
        .saturating_add(combo_pieces_bps)
        .saturating_add(card_advantage_bps)
        .saturating_add(monarch_bonus_bps);
    let discounted = raw_sum.saturating_sub(truce_discount_bps);
    let total_bps = if discounted > MAX_BPS {
        MAX_BPS
    } else {
        discounted
    };

    ThreatComponentBreakdown {
        commander_damage_bps,
        board_power_bps,
        combo_pieces_bps,
        card_advantage_bps,
        monarch_bonus_bps,
        truce_discount_bps,
        total_bps,
        urgent_commander_lethal,
    }
}

/// Validates and ranks all alive opponents in a 4-player Commander pod.
pub fn evaluate_four_player_pod_threats(
    viewer_seat: u8,
    seats: &[OpponentThreatInput; COMMANDER_POD_SIZE],
) -> Result<PodThreatRanking, ThreatOddsError> {
    if usize::from(viewer_seat) >= COMMANDER_POD_SIZE {
        return Err(ThreatOddsError::InvalidViewerSeat { seat: viewer_seat });
    }
    let mut ranked = Vec::with_capacity(COMMANDER_POD_SIZE - 1);
    for seat in seats {
        if usize::from(seat.seat_index) >= COMMANDER_POD_SIZE {
            return Err(ThreatOddsError::InvalidSeatIndex {
                seat: seat.seat_index,
            });
        }
        if seat.seat_index == viewer_seat || seat.status != PlayerStatus::Active {
            continue;
        }
        let breakdown = evaluate_opponent_threat_pure(*seat);
        ranked.push(PodSeatThreatEvaluation {
            seat_index: seat.seat_index,
            active: true,
            breakdown,
        });
    }

    ranked.sort_by_key(|entry| {
        (
            std::cmp::Reverse(entry.breakdown.total_bps),
            entry.seat_index,
        )
    });
    let primary_target = ranked.first().map(|entry| entry.seat_index);
    let urgent_commander_seats = ranked
        .iter()
        .filter(|entry| entry.breakdown.urgent_commander_lethal)
        .map(|entry| entry.seat_index)
        .collect();

    Ok(PodThreatRanking {
        viewer_seat,
        ranked_opponents: ranked,
        primary_target,
        urgent_commander_seats,
    })
}

/// Computes bounded integer hypergeometric probability `P(X >= min_hits)` in `0..=10_000` bps.
///
/// Delegates `min_hits == 1` to [`hypergeom_at_least_one_bps`] and uses a mass-conserving
/// fixed-point DP for `min_hits` in `2..=4`. Inputs outside domain bounds are safely clamped
/// with zero overflow and zero division by zero.
#[must_use]
pub const fn bounded_hypergeom_at_least_k_clamped_bps(
    population: u16,
    successes: u16,
    draws: u8,
    min_hits: u8,
) -> u32 {
    if min_hits == 0 {
        return MAX_BPS;
    }
    if population == 0 || successes == 0 || draws == 0 {
        return 0;
    }
    let clamped_succ = if successes > population {
        population
    } else {
        successes
    };
    let clamped_draws = if (draws as u16) > population {
        population
    } else {
        draws as u16
    };
    let k = if min_hits > MAX_HYPERGEOM_MIN_HITS {
        MAX_HYPERGEOM_MIN_HITS as usize
    } else {
        min_hits as usize
    };
    if (k as u16) > clamped_draws || (k as u16) > clamped_succ {
        return 0;
    }
    let misses = population - clamped_succ;
    if clamped_draws > misses && clamped_draws - misses >= (k as u16) {
        return MAX_BPS;
    }
    if k == 1 {
        let d_u8 = if clamped_draws > u8::MAX as u16 {
            u8::MAX
        } else {
            clamped_draws as u8
        };
        return hypergeom_at_least_one_bps(population, clamped_succ, d_u8);
    }

    // Mass-conserving DP: dp[j] tracks scaled P(hits == j) for j < k; absorb tracks P(hits >= k).
    let mut dp: [u128; MAX_HYPERGEOM_MIN_HITS as usize] = [0; MAX_HYPERGEOM_MIN_HITS as usize];
    dp[0] = DRAW_ODDS_SCALE;
    let mut absorb: u128 = 0;
    let n = population as u128;
    let succ_total = clamped_succ as u128;
    let d_total = clamped_draws as u128;

    let mut i: u128 = 0;
    while i < d_total {
        let rem = n - i;
        if rem == 0 {
            break;
        }
        let mut j = k;
        while j > 0 {
            j -= 1;
            let mass = dp[j];
            if mass == 0 {
                continue;
            }
            let succ_left = succ_total.saturating_sub(j as u128);
            let hit_num = if succ_left > rem { rem } else { succ_left };
            let to_next = (mass * hit_num) / rem;
            dp[j] = mass - to_next;
            if j + 1 == k {
                absorb += to_next;
            } else {
                dp[j + 1] += to_next;
            }
        }
        i += 1;
    }

    let bps = (absorb * (MAX_BPS as u128)) / DRAW_ODDS_SCALE;
    if bps > MAX_BPS as u128 {
        MAX_BPS
    } else {
        bps as u32
    }
}

/// Validates and evaluates a bounded hypergeometric draw-odds query.
pub fn evaluate_draw_odds_checked(query: DrawOddsQuery) -> Result<DrawOddsReport, ThreatOddsError> {
    if query.population == 0 {
        return Err(ThreatOddsError::ZeroPopulation);
    }
    if query.successes > query.population {
        return Err(ThreatOddsError::SuccessesExceedPopulation {
            successes: query.successes,
            population: query.population,
        });
    }
    if query.draws > MAX_HYPERGEOM_DRAWS_EXACT_WINDOW {
        return Err(ThreatOddsError::TooManyDrawsForWindow {
            draws: query.draws,
            max: MAX_HYPERGEOM_DRAWS_EXACT_WINDOW,
        });
    }
    if query.min_hits > MAX_HYPERGEOM_MIN_HITS {
        return Err(ThreatOddsError::MinHitsUnsupported {
            min_hits: query.min_hits,
            max: MAX_HYPERGEOM_MIN_HITS,
        });
    }

    let misses = query.population - query.successes;
    let impossible_hit = query.min_hits > 0
        && (u16::from(query.min_hits) > u16::from(query.draws)
            || u16::from(query.min_hits) > query.successes);
    let guaranteed_hit = query.min_hits == 0
        || (u16::from(query.draws) > misses
            && u16::from(query.draws) - misses >= u16::from(query.min_hits));

    let at_least_k_bps = bounded_hypergeom_at_least_k_clamped_bps(
        query.population,
        query.successes,
        query.draws,
        query.min_hits,
    );
    let miss_bps = MAX_BPS.saturating_sub(at_least_k_bps);
    let single_draw_rate_bps =
        ((u32::from(query.successes)).saturating_mul(MAX_BPS)) / u32::from(query.population);

    Ok(DrawOddsReport {
        at_least_k_bps,
        miss_bps,
        single_draw_rate_bps,
        guaranteed_hit,
        impossible_hit,
    })
}

/// Combines a base threat score with a draw-out probability weighted by `out_weight_bps`.
///
/// All arguments are clamped to `0..=MAX_BPS` and the output is strictly bounded in `0..=MAX_BPS`.
#[must_use]
pub const fn combine_threat_with_out_draw_odds_bps(
    base_threat_bps: u32,
    draw_out_bps: u32,
    out_weight_bps: u32,
) -> u32 {
    let base = if base_threat_bps > MAX_BPS {
        MAX_BPS
    } else {
        base_threat_bps
    };
    let odds = if draw_out_bps > MAX_BPS {
        MAX_BPS
    } else {
        draw_out_bps
    };
    let weight = if out_weight_bps > MAX_BPS {
        MAX_BPS
    } else {
        out_weight_bps
    };
    let bonus = ((odds as u64).saturating_mul(weight as u64) / (MAX_BPS as u64)) as u32;
    let sum = base.saturating_add(bonus);
    if sum > MAX_BPS { MAX_BPS } else { sum }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_four_player_threat_components_bounded_and_monotonic() {
        let max_dmg: u32 = kani::any();
        let viewer_dmg_a: u32 = kani::any();
        let delta: u32 = kani::any();
        let on_board: bool = kani::any();
        let board_power: u32 = kani::any();
        let evasive: u8 = kani::any();
        let combo: u8 = kani::any();
        let tutors: u8 = kani::any();
        let hand: u8 = kani::any();
        let draws: u8 = kani::any();
        let is_monarch: bool = kani::any();

        let dmg_score_a = score_commander_damage_bps(max_dmg, viewer_dmg_a, on_board);
        let dmg_score_b =
            score_commander_damage_bps(max_dmg, viewer_dmg_a.saturating_add(delta), on_board);
        assert!(dmg_score_a <= MAX_COMMANDER_DMG_FACTOR_BPS);
        assert!(dmg_score_b <= MAX_COMMANDER_DMG_FACTOR_BPS);
        assert!(dmg_score_b >= dmg_score_a);

        let power_score = score_board_power_bps(board_power, evasive);
        let combo_score = score_combo_pieces_bps(combo, tutors);
        let card_score = score_card_advantage_bps(hand, draws);
        assert!(power_score <= MAX_BOARD_POWER_FACTOR_BPS);
        assert!(combo_score <= MAX_COMBO_FACTOR_BPS);
        assert!(card_score <= MAX_CARD_ADV_FACTOR_BPS);

        let base_input = OpponentThreatInput {
            seat_index: 1,
            status: PlayerStatus::Active,
            life_total: 40,
            commander_damage_dealt_max: max_dmg,
            commander_damage_to_viewer: viewer_dmg_a,
            commander_on_battlefield: on_board,
            board_power,
            evasive_creature_count: evasive,
            public_combo_pieces: combo,
            public_tutor_or_engine_count: tutors,
            hand_count: hand,
            extra_cards_drawn_last_cycle: draws,
            is_monarch,
            has_active_truce_with_viewer: false,
        };
        let truce_input = OpponentThreatInput {
            has_active_truce_with_viewer: true,
            ..base_input
        };
        let no_truce = evaluate_opponent_threat_pure(base_input);
        let with_truce = evaluate_opponent_threat_pure(truce_input);
        assert!(no_truce.total_bps <= MAX_BPS);
        assert!(with_truce.total_bps <= MAX_BPS);
        assert!(with_truce.total_bps <= no_truce.total_bps);
        if with_truce.urgent_commander_lethal {
            assert!(with_truce.truce_discount_bps == 0);
            assert!(with_truce.total_bps == no_truce.total_bps);
        }
    }

    #[kani::proof]
    fn kani_hypergeom_draw_odds_bounded_and_conserved() {
        let raw_pop: u16 = kani::any();
        let raw_succ: u16 = kani::any();
        let raw_draws: u8 = kani::any();
        let raw_k: u8 = kani::any();

        let pop = (raw_pop % 16) + 1;
        let succ = raw_succ % (pop + 1);
        let draws = raw_draws % 6;
        let k = raw_k % 5;

        let p_k = bounded_hypergeom_at_least_k_clamped_bps(pop, succ, draws, k);
        assert!(p_k <= MAX_BPS);
        if k == 0 {
            assert!(p_k == MAX_BPS);
        }
        if k >= 1 && (succ == 0 || draws == 0) {
            assert!(p_k == 0);
        }
        if succ == pop && (draws as u16) >= (k as u16) {
            assert!(p_k == MAX_BPS);
        }
        if k == 2 {
            let p_1 = bounded_hypergeom_at_least_k_clamped_bps(pop, succ, draws, 1);
            assert!(p_k <= p_1);
        }

        let base_t: u32 = kani::any();
        let weight: u32 = kani::any();
        let combined = combine_threat_with_out_draw_odds_bps(base_t, p_k, weight);
        assert!(combined <= MAX_BPS);
    }
}
