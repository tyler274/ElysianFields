//! London Mulligan keep/ship hypergeometric odds coach, Commander opening-hand
//! evaluator, combo/fixing-preserving bottom-card picker, and Rule-0 free-mulligan UX.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, deterministic, and `wasm32`-clean with
//! zero new crate dependencies (reuses `ef-core::digest::fnv1a_64` via `crate::digest`).

use serde::{Deserialize, Serialize};

use crate::digest::fnv1a_64;
use crate::types::{CardRole, ColorMask, HandCard, MulliganVerdict, SeatRole};

/// Count of zero-escape `#[cfg(kani)]` proof harnesses in this module.
pub const COMMANDER_MULLIGAN_KANI_HARNESS_COUNT: usize = 2;

/// Basis-point scale (`10_000 bps = 100.00%`).
pub const MULLIGAN_BPS_SCALE: u16 = 10_000;

/// Competitive vs 4-player Commander Rule-0 mulligan format policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MulliganFormatPolicy {
    /// 4-player multiplayer Commander pod with configurable Rule-0 free mulligans.
    CommanderPod4p {
        /// Standard multiplayer rule: first mulligan draws 7, bottoms 0.
        free_first_mulligan: bool,
        /// Optional Rule-0 extra free mulligans agreed by the table (`0..=3`).
        extra_rule0_free_mulligans: u8,
    },
    /// Competitive Best-of-1 (no free mulligans).
    CompetitiveBo1,
    /// Competitive Best-of-3 (no free mulligans).
    CompetitiveBo3,
}

impl MulliganFormatPolicy {
    /// Canonical default 4-player Commander pod policy (1 free mulligan).
    #[must_use]
    pub const fn commander_default() -> Self {
        Self::CommanderPod4p {
            free_first_mulligan: true,
            extra_rule0_free_mulligans: 0,
        }
    }

    /// Total free mulligans granted before London bottoming begins.
    #[must_use]
    pub const fn total_free_mulligans(self) -> u8 {
        match self {
            Self::CommanderPod4p {
                free_first_mulligan,
                extra_rule0_free_mulligans,
            } => {
                let base = if free_first_mulligan { 1 } else { 0 };
                let extra = if extra_rule0_free_mulligans > 3 {
                    3
                } else {
                    extra_rule0_free_mulligans
                };
                base + extra
            }
            Self::CompetitiveBo1 | Self::CompetitiveBo3 => 0,
        }
    }

    /// Short pure-ASCII UX badge describing the active mulligan rule.
    #[must_use]
    pub const fn rule_badge(self) -> &'static str {
        match self {
            Self::CommanderPod4p {
                free_first_mulligan: true,
                extra_rule0_free_mulligans: 0,
            } => "Commander 4p: 1 Free Mulligan",
            Self::CommanderPod4p {
                free_first_mulligan: false,
                extra_rule0_free_mulligans: 0,
            } => "Commander 4p: Strict London (0 Free)",
            Self::CommanderPod4p { .. } => "Commander 4p: Rule-0 Extra Free Mulligans",
            Self::CompetitiveBo1 => "Competitive Bo1: London (0 Free)",
            Self::CompetitiveBo3 => "Competitive Bo3: London (0 Free)",
        }
    }
}

/// Computes `(kept_count, bottom_count)` under London mulligan rules with free allowance.
#[must_use]
pub const fn rule0_london_bottom_counts(
    hand_len: u8,
    mulligans_taken: u8,
    free_allowed: u8,
) -> (u8, u8) {
    let raw_bottom = mulligans_taken.saturating_sub(free_allowed);
    let bottom = if raw_bottom > hand_len {
        hand_len
    } else {
        raw_bottom
    };
    (hand_len - bottom, bottom)
}

/// Tracks active Rule-0 free mulligan state and London bottom counts for a seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreeMulliganTracker {
    /// Active format/table mulligan policy.
    pub policy: MulliganFormatPolicy,
    /// Number of mulligans taken so far.
    pub mulligans_taken: u8,
    /// Free mulligans still available before bottoming starts.
    pub free_mulligans_remaining: u8,
    /// Cards that must be placed on the bottom after keeping the current hand.
    pub london_bottom_count: u8,
    /// UX prompt displayed on the Mulligan action button.
    pub next_mulligan_label: MulliganActionLabel,
}

/// Pure-ASCII UI label classification for the Mulligan button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MulliganActionLabel {
    /// Next mulligan is free (draw 7, bottom 0).
    FreeDrawSeven,
    /// Next mulligan requires putting `london_bottom_count` cards on the bottom.
    LondonBottom,
}

impl FreeMulliganTracker {
    /// Initializes a tracker before any mulligans are taken.
    #[must_use]
    pub const fn new(policy: MulliganFormatPolicy) -> Self {
        let free = policy.total_free_mulligans();
        let next_mulligan_label = if free > 0 {
            MulliganActionLabel::FreeDrawSeven
        } else {
            MulliganActionLabel::LondonBottom
        };
        Self {
            policy,
            mulligans_taken: 0,
            free_mulligans_remaining: free,
            london_bottom_count: 0,
            next_mulligan_label,
        }
    }

    /// Advances state after taking one mulligan.
    pub fn record_mulligan(&mut self) {
        self.mulligans_taken = self.mulligans_taken.saturating_add(1);
        let total_free = self.policy.total_free_mulligans();
        self.free_mulligans_remaining = total_free.saturating_sub(self.mulligans_taken);
        let (_, bottom) = rule0_london_bottom_counts(7, self.mulligans_taken, total_free);
        self.london_bottom_count = bottom;
        self.next_mulligan_label = if self.free_mulligans_remaining > 0 {
            MulliganActionLabel::FreeDrawSeven
        } else {
            MulliganActionLabel::LondonBottom
        };
    }

    /// Human-readable UX summary line for the mulligan overlay.
    #[must_use]
    pub fn ux_hint(&self) -> String {
        if self.free_mulligans_remaining > 0 {
            format!(
                "{} free mulligan(s) remaining (draw 7, bottom 0).",
                self.free_mulligans_remaining
            )
        } else if self.london_bottom_count == 0 {
            "Next mulligan puts 1 card on the bottom.".to_owned()
        } else {
            format!(
                "Keeping now puts {} card(s) on the bottom.",
                self.london_bottom_count
            )
        }
    }
}

/// Deck-level resource counts used to compute exact hypergeometric draw odds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDeckOddsProfile {
    /// Cards remaining in library (typically `99` for Commander, `60` for constructed).
    pub deck_size: u16,
    /// Total lands in deck.
    pub lands_in_deck: u16,
    /// Total ramp/acceleration sources in deck.
    pub ramp_in_deck: u16,
    /// Total interactive spells in deck.
    pub interaction_in_deck: u16,
    /// Total combo pieces in deck.
    pub combo_pieces_in_deck: u16,
    /// Commander mana value (0 if non-Commander format).
    pub commander_mv: u8,
    /// Required color mask for the commander.
    pub commander_colors: ColorMask,
}

impl Default for CommanderDeckOddsProfile {
    fn default() -> Self {
        Self {
            deck_size: 99,
            lands_in_deck: 37,
            ramp_in_deck: 11,
            interaction_in_deck: 10,
            combo_pieces_in_deck: 4,
            commander_mv: 4,
            commander_colors: ColorMask::from_colors(&[]),
        }
    }
}

/// Maximum supported population size for log-space hypergeometric odds.
const MAX_HYPERGEOM_POP: u16 = 1_000;

/// Exact hypergeometric PMF `P(X = k)` computed in log space (overflow-free for `N <= 1000`).
#[must_use]
pub fn hypergeom_pmf(pop_n: u16, successes_k: u16, draws_n: u16, hits_x: u16) -> f64 {
    if pop_n == 0
        || pop_n > MAX_HYPERGEOM_POP
        || successes_k > pop_n
        || draws_n > pop_n
        || hits_x > draws_n
        || hits_x > successes_k
    {
        return 0.0;
    }
    let fail_avail = pop_n - successes_k;
    let fail_needed = draws_n - hits_x;
    if fail_needed > fail_avail {
        return 0.0;
    }
    let ln_p = ln_binom(successes_k, hits_x) + ln_binom(fail_avail, fail_needed)
        - ln_binom(pop_n, draws_n);
    let p = ln_p.exp();
    if p.is_finite() {
        p.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Exact hypergeometric probability `P(X >= min_hits)` converted to basis points (`0..=10_000`).
#[must_use]
pub fn hypergeom_at_least_bps(pop_n: u16, successes_k: u16, draws_n: u16, min_hits: u16) -> u16 {
    if min_hits == 0 {
        return MULLIGAN_BPS_SCALE;
    }
    let max_hits = successes_k.min(draws_n);
    if min_hits > max_hits
        || pop_n == 0
        || pop_n > MAX_HYPERGEOM_POP
        || draws_n > pop_n
        || successes_k > pop_n
    {
        return 0;
    }
    let fail_avail = pop_n - successes_k;
    let start_hits = min_hits.max(draws_n.saturating_sub(fail_avail));
    if start_hits > max_hits {
        return 0;
    }
    let ln_fact = build_ln_factorial_table(pop_n);
    let denom = ln_binom_cached(&ln_fact, pop_n, draws_n);
    let mut sum = 0.0_f64;
    for x in start_hits..=max_hits {
        let ln_p = ln_binom_cached(&ln_fact, successes_k, x)
            + ln_binom_cached(&ln_fact, fail_avail, draws_n - x)
            - denom;
        let p = ln_p.exp();
        if p.is_finite() {
            sum += p.clamp(0.0, 1.0);
        }
    }
    prob_to_bps(sum)
}

/// Clamps any probability float to integer basis points `0..=10_000` (NaN maps to 0).
#[must_use]
pub fn prob_to_bps(prob: f64) -> u16 {
    if !prob.is_finite() {
        return 0;
    }
    let clamped = prob.clamp(0.0, 1.0);
    (clamped * f64::from(MULLIGAN_BPS_SCALE)).round() as u16
}

fn build_ln_factorial_table(max_n: u16) -> Vec<f64> {
    let mut table = Vec::with_capacity(usize::from(max_n) + 1);
    table.push(0.0);
    let mut acc = 0.0_f64;
    for i in 1..=u32::from(max_n) {
        acc += f64::from(i).ln();
        table.push(acc);
    }
    table
}

fn ln_binom_cached(ln_fact: &[f64], n: u16, k: u16) -> f64 {
    if k > n {
        return f64::NEG_INFINITY;
    }
    ln_fact[usize::from(n)] - ln_fact[usize::from(k)] - ln_fact[usize::from(n - k)]
}

fn ln_factorial(n: u16) -> f64 {
    let mut acc = 0.0_f64;
    for i in 2..=u32::from(n) {
        acc += f64::from(i).ln();
    }
    acc
}

fn ln_binom(n: u16, k: u16) -> f64 {
    if k > n {
        return f64::NEG_INFINITY;
    }
    ln_factorial(n) - ln_factorial(k) - ln_factorial(n - k)
}

/// Bitmask flag: card is a land.
pub const BOTTOM_FLAG_LAND: u8 = 1 << 0;
/// Bitmask flag: card is a protected combo piece.
pub const BOTTOM_FLAG_COMBO_PIECE: u8 = 1 << 1;
/// Bitmask flag: card is the sole color fixer for at least one commander color.
pub const BOTTOM_FLAG_UNIQUE_FIXER: u8 = 1 << 2;
/// Bitmask flag: card provides mana ramp/acceleration.
pub const BOTTOM_FLAG_RAMP: u8 = 1 << 3;
/// Bitmask flag: card provides interaction/removal/protection.
pub const BOTTOM_FLAG_INTERACTION: u8 = 1 << 4;
/// Bitmask flag: remaining lands in hand are at or below the protected floor (`<= 2`).
pub const BOTTOM_FLAG_PROTECT_MIN_LANDS: u8 = 1 << 5;

/// Deterministic retention priority score for London bottom selection (higher = KEEP).
///
/// Combo pieces and minimum land protection always outrank expensive non-combo cards.
#[must_use]
pub const fn compute_bottom_priority_score(mana_value: u8, flags: u8) -> i32 {
    let mut score = 500_i32 - (mana_value as i32) * 35;
    if (flags & BOTTOM_FLAG_COMBO_PIECE) != 0 {
        score += 1_200;
    }
    let is_land = (flags & BOTTOM_FLAG_LAND) != 0;
    if is_land && (flags & BOTTOM_FLAG_PROTECT_MIN_LANDS) != 0 {
        score += 1_000;
    } else if is_land {
        score += 200;
    }
    if (flags & BOTTOM_FLAG_UNIQUE_FIXER) != 0 {
        score += 450;
    }
    let is_ramp = (flags & BOTTOM_FLAG_RAMP) != 0;
    if is_ramp && mana_value <= 2 {
        score += 360;
    } else if is_ramp {
        score += 180;
    }
    if (flags & BOTTOM_FLAG_INTERACTION) != 0 && mana_value <= 2 {
        score += 240;
    }
    score
}

/// Result of selecting London mulligan bottom cards while preserving combo & fixing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderBottomPlan {
    /// Cards placed on the bottom of the library (in bottoming order).
    pub bottom_card_ids: Vec<u32>,
    /// Cards retained in the opening hand.
    pub kept_card_ids: Vec<u32>,
    /// Human-readable rationale per bottomed card.
    pub rationale: Vec<String>,
}

/// Deterministically selects `bottom_count` cards to put on the bottom of the library.
///
/// Preserves combo pieces (`combo_piece_ids`), unique color fixing, cheap ramp,
/// and at least `2` lands whenever available.
#[must_use]
pub fn select_commander_london_bottoms(
    hand: &[HandCard],
    bottom_count: u8,
    commander_colors: ColorMask,
    combo_piece_ids: &[u32],
) -> CommanderBottomPlan {
    let target_bottom = usize::from(bottom_count).min(hand.len());
    if target_bottom == 0 {
        return CommanderBottomPlan {
            bottom_card_ids: Vec::new(),
            kept_card_ids: hand.iter().map(|c| c.id).collect(),
            rationale: Vec::new(),
        };
    }

    // Count how many cards cover each color in commander_colors so unique fixers are protected.
    let mut color_sources = [0u32; 5];
    let mut land_count = 0usize;
    for card in hand {
        if card.role == CardRole::Land {
            land_count += 1;
        }
        for (idx, color) in crate::types::ManaColor::ALL.iter().enumerate() {
            if commander_colors.contains(*color) && card.produces_colors.contains(*color) {
                color_sources[idx] += 1;
            }
        }
    }

    let mut remaining_lands = land_count;
    let mut chosen_bottom = vec![false; hand.len()];
    let mut bottom_card_ids = Vec::with_capacity(target_bottom);
    let mut rationale = Vec::with_capacity(target_bottom);

    for _ in 0..target_bottom {
        let mut best_idx: Option<usize> = None;
        let mut best_key: Option<(i32, i32, u32)> = None;

        for (idx, card) in hand.iter().enumerate() {
            if chosen_bottom[idx] {
                continue;
            }
            let is_land = card.role == CardRole::Land;
            let is_combo = combo_piece_ids.contains(&card.id);
            let is_unique_fixer =
                crate::types::ManaColor::ALL
                    .iter()
                    .enumerate()
                    .any(|(ci, color)| {
                        commander_colors.contains(*color)
                            && card.produces_colors.contains(*color)
                            && color_sources[ci] == 1
                    });
            let protect_lands = remaining_lands <= 2;
            let mut flags = 0u8;
            if is_land {
                flags |= BOTTOM_FLAG_LAND;
            }
            if is_combo {
                flags |= BOTTOM_FLAG_COMBO_PIECE;
            }
            if is_unique_fixer {
                flags |= BOTTOM_FLAG_UNIQUE_FIXER;
            }
            if card.role.is_ramp() {
                flags |= BOTTOM_FLAG_RAMP;
            }
            if card.role.is_interaction() {
                flags |= BOTTOM_FLAG_INTERACTION;
            }
            if protect_lands {
                flags |= BOTTOM_FLAG_PROTECT_MIN_LANDS;
            }
            let keep_score = compute_bottom_priority_score(card.mana_value, flags);
            // Lowest keep_score bottoms first; break ties by highest mana value then lowest id.
            let key = (keep_score, -(i32::from(card.mana_value)), card.id);
            if best_key.is_none_or(|cur| key < cur) {
                best_key = Some(key);
                best_idx = Some(idx);
            }
        }

        if let Some(idx) = best_idx {
            let card = &hand[idx];
            chosen_bottom[idx] = true;
            if card.role == CardRole::Land {
                remaining_lands = remaining_lands.saturating_sub(1);
            }
            for (ci, color) in crate::types::ManaColor::ALL.iter().enumerate() {
                if commander_colors.contains(*color) && card.produces_colors.contains(*color) {
                    color_sources[ci] = color_sources[ci].saturating_sub(1);
                }
            }
            bottom_card_ids.push(card.id);
            let reason = if combo_piece_ids.contains(&card.id) {
                format!(
                    "{}: bottomed combo piece only due to severe constraint",
                    card.name
                )
            } else if card.role == CardRole::Land {
                format!("{}: surplus land beyond protected floor", card.name)
            } else if card.mana_value >= 4 {
                format!(
                    "{}: high mana value ({}) curves out too late",
                    card.name, card.mana_value
                )
            } else {
                format!("{}: lowest opening-hand priority", card.name)
            };
            rationale.push(reason);
        }
    }

    let kept_card_ids = hand
        .iter()
        .enumerate()
        .filter_map(|(idx, c)| (!chosen_bottom[idx]).then_some(c.id))
        .collect();

    CommanderBottomPlan {
        bottom_card_ids,
        kept_card_ids,
        rationale,
    }
}

/// Complete Commander opening-hand evaluation with hypergeometric odds and UX metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderOpeningHandEval {
    /// Verdict (`StrongKeep`, `Keep`, `Borderline`, `Mulligan`).
    pub verdict: MulliganVerdict,
    /// Composite score in `0..=10_000` bps.
    pub score_bps: u16,
    /// Probability (bps) of drawing `>= 3` total lands by Turn 3 if kept.
    pub hit_3_lands_by_t3_bps: u16,
    /// Probability (bps) of having `>= 1` ramp piece by Turn 2 if kept.
    pub hit_ramp_by_t2_bps: u16,
    /// Probability (bps) of hitting enough mana to cast commander on curve.
    pub hit_commander_curve_bps: u16,
    /// Signed advantage of keeping vs shipping for a fresh hand (bps).
    pub keep_vs_ship_delta_bps: i32,
    /// Rule-0 mulligan tracker snapshot.
    pub mulligan_state: FreeMulliganTracker,
    /// Recommended London bottom plan (empty on free mulligan / 0 bottoms).
    pub bottom_plan: CommanderBottomPlan,
    /// Pure-ASCII coaching tip for the player.
    pub coaching_tip: String,
    /// Deterministic FNV-1a 64-bit digest.
    pub digest: u64,
}

/// Evaluates a Commander opening hand with exact hypergeometric draw-target odds.
#[must_use]
pub fn evaluate_commander_opening_hand(
    hand: &[HandCard],
    profile: &CommanderDeckOddsProfile,
    tracker: &FreeMulliganTracker,
    seat_role: SeatRole,
    combo_piece_ids: &[u32],
) -> CommanderOpeningHandEval {
    let hand_len = u16::try_from(hand.len()).unwrap_or(u16::MAX);
    let hand_lands =
        u16::try_from(hand.iter().filter(|c| c.role == CardRole::Land).count()).unwrap_or(u16::MAX);
    let hand_ramp =
        u16::try_from(hand.iter().filter(|c| c.role.is_ramp()).count()).unwrap_or(u16::MAX);
    let hand_interaction =
        u16::try_from(hand.iter().filter(|c| c.role.is_interaction()).count()).unwrap_or(u16::MAX);
    let hand_combos = u16::try_from(
        hand.iter()
            .filter(|c| combo_piece_ids.contains(&c.id))
            .count(),
    )
    .unwrap_or(u16::MAX);

    let mut produced_colors = ColorMask::NONE;
    for card in hand {
        if card.role == CardRole::Land || card.role.is_ramp() {
            produced_colors = produced_colors.union(card.produces_colors);
        }
    }
    let colors_covered = produced_colors.covers(profile.commander_colors);

    let lib_n = profile.deck_size.saturating_sub(hand_len);
    let rem_lands = profile.lands_in_deck.saturating_sub(hand_lands);
    let rem_ramp = profile.ramp_in_deck.saturating_sub(hand_ramp);
    let draws_t2 = if matches!(seat_role, SeatRole::OnTheDraw) {
        2
    } else {
        1
    };
    let draws_t3 = draws_t2 + 1;

    let needed_lands_t3 = 3u16.saturating_sub(hand_lands);
    let hit_3_lands_by_t3_bps = hypergeom_at_least_bps(lib_n, rem_lands, draws_t3, needed_lands_t3);

    let needed_ramp_t2 = 1u16.saturating_sub(hand_ramp);
    let hit_ramp_by_t2_bps = hypergeom_at_least_bps(lib_n, rem_ramp, draws_t2, needed_ramp_t2);

    let cmd_turn = u16::from(profile.commander_mv.clamp(2, 6));
    let cmd_draws =
        cmd_turn.saturating_sub(1) + u16::from(matches!(seat_role, SeatRole::OnTheDraw));
    let effective_mana = hand_lands.saturating_add(hand_ramp);
    let needed_cmd_mana = u16::from(profile.commander_mv.max(1)).saturating_sub(effective_mana);
    let rem_mana = rem_lands.saturating_add(rem_ramp).min(lib_n);
    let hit_commander_curve_bps =
        hypergeom_at_least_bps(lib_n, rem_mana, cmd_draws, needed_cmd_mana);

    // Weighted composite hand score in 0..=10_000 bps.
    let mut score = (i32::from(hit_3_lands_by_t3_bps) * 40
        + i32::from(hit_commander_curve_bps) * 30
        + i32::from(hit_ramp_by_t2_bps) * 15)
        / 100;
    if colors_covered {
        score += 900;
    }
    if hand_interaction >= 1 {
        score += 450;
    }
    if hand_combos >= 1 {
        score += 350;
    }
    if hand_lands <= 1 {
        score -= 2_200;
    } else if hand_lands >= 6 {
        score -= 2_000;
    }
    let score_bps = score.clamp(0, i32::from(MULLIGAN_BPS_SCALE)) as u16;

    // Fresh 7-card hand baseline expectation (~6,600 bps for balanced 37-land deck).
    let fresh_expected_bps = if tracker.free_mulligans_remaining > 0 {
        6_800_i32
    } else {
        6_200_i32 - i32::from(tracker.london_bottom_count) * 450
    };
    let keep_vs_ship_delta_bps = i32::from(score_bps) - fresh_expected_bps;

    let verdict = if score_bps >= 8_000 && (2..=5).contains(&hand_lands) {
        MulliganVerdict::StrongKeep
    } else if score_bps >= 6_200 && (2..=5).contains(&hand_lands) {
        MulliganVerdict::Keep
    } else if score_bps >= 4_800 && tracker.free_mulligans_remaining == 0 {
        MulliganVerdict::Borderline
    } else {
        MulliganVerdict::Mulligan
    };

    let bottom_plan = select_commander_london_bottoms(
        hand,
        tracker.london_bottom_count,
        profile.commander_colors,
        combo_piece_ids,
    );

    let coaching_tip =
        if tracker.free_mulligans_remaining > 0 && matches!(verdict, MulliganVerdict::Mulligan) {
            format!(
                "Ship hand: {} free mulligan(s) remain, take a fresh 7 at zero card loss.",
                tracker.free_mulligans_remaining
            )
        } else if !colors_covered {
            "Missing at least one commander color; prioritize fixing or ship.".to_owned()
        } else if hand_lands <= 1 {
            format!(
                "Risky land count ({hand_lands}): only {:.1}% to hit 3 lands by Turn 3.",
                f64::from(hit_3_lands_by_t3_bps) / 100.0
            )
        } else {
            format!(
                "Solid curve: {:.1}% for 3 lands by T3, {:.1}% for commander on curve.",
                f64::from(hit_3_lands_by_t3_bps) / 100.0,
                f64::from(hit_commander_curve_bps) / 100.0
            )
        };

    let mut digest_bytes = Vec::with_capacity(64);
    digest_bytes.extend_from_slice(&score_bps.to_le_bytes());
    digest_bytes.extend_from_slice(&hit_3_lands_by_t3_bps.to_le_bytes());
    digest_bytes.extend_from_slice(&hit_ramp_by_t2_bps.to_le_bytes());
    digest_bytes.extend_from_slice(&hit_commander_curve_bps.to_le_bytes());
    digest_bytes.extend_from_slice(&keep_vs_ship_delta_bps.to_le_bytes());
    for id in &bottom_plan.bottom_card_ids {
        digest_bytes.extend_from_slice(&id.to_le_bytes());
    }
    let digest = fnv1a_64(&digest_bytes);

    CommanderOpeningHandEval {
        verdict,
        score_bps,
        hit_3_lands_by_t3_bps,
        hit_ramp_by_t2_bps,
        hit_commander_curve_bps,
        keep_vs_ship_delta_bps,
        mulligan_state: *tracker,
        bottom_plan,
        coaching_tip,
        digest,
    }
}

/// Checks Kani invariant 1: London bottom/kept counts always conserve hand length.
#[must_use]
pub const fn check_bottom_count_conservation(
    hand_len: u8,
    mulligans: u8,
    free_allowed: u8,
) -> bool {
    let (kept, bottom) = rule0_london_bottom_counts(hand_len, mulligans, free_allowed);
    let (_, strict_bottom) = rule0_london_bottom_counts(hand_len, mulligans, 0);
    bottom <= hand_len
        && (kept as u16) + (bottom as u16) == (hand_len as u16)
        && bottom <= strict_bottom
}

/// Checks Kani invariant 2: odds conversion bounded and combo protection strictly dominates.
#[must_use]
pub const fn check_odds_and_combo_protection(num: u16, den: u16, mv: u8) -> bool {
    let bps = if den == 0 {
        0
    } else {
        let clamped = if num > den { den } else { num };
        (((clamped as u32) * (MULLIGAN_BPS_SCALE as u32)) / (den as u32)) as u16
    };
    let combo_score = compute_bottom_priority_score(mv, BOTTOM_FLAG_COMBO_PIECE);
    let plain_score = compute_bottom_priority_score(mv, 0);
    bps <= MULLIGAN_BPS_SCALE && combo_score > plain_score
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn proof_free_mulligan_and_bottom_count_conservation() {
        let hand_len: u8 = kani::any();
        let mulligans: u8 = kani::any();
        let free_allowed: u8 = kani::any();
        assert!(check_bottom_count_conservation(
            hand_len,
            mulligans,
            free_allowed
        ));
    }

    #[kani::proof]
    fn proof_odds_bps_bounded_and_combo_protection_flag() {
        let num: u16 = kani::any();
        let den: u16 = kani::any();
        let mv: u8 = kani::any();
        assert!(check_odds_and_combo_protection(num, den, mv));
    }
}
