//! MTG Arena-style floating-point hypergeometric draw-odds and land-curve engine.
//!
//! Complements the exact basis-point integer combinatorics in [`crate::probability`] with
//! overflow-safe `f64` PMF, CDF, survival (`P(X >= k)`), and expected-value functions,
//! multi-draw category/outs snapshots, Turn 1..=7 land-curve odds, and mulligan/cantrip/tutor
//! bot-scoring integration helpers.
//!
//! All routines are pure, deterministic, `#![forbid(unsafe_code)]`, `wasm32`-clean, and never
//! emit `NaN` or `Inf` or panic on degenerate inputs (`N = 0`, `K = 0`, `K > N`, `n > N`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::archetypes::{DeckArchetype, archetype_profile};

/// Default multi-draw horizons reported in [`DrawOddsReport`].
pub const DEFAULT_DRAW_HORIZONS: [u32; 5] = [1, 2, 3, 5, 7];

/// Default opening hand size in standard constructed and Commander games.
pub const DEFAULT_OPENING_HAND_SIZE: u32 = 7;

/// Functional card category used by [`DrawOddsQuery`] and [`LibraryOddsSnapshot`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawOddsCategory {
    /// Mana-producing land card.
    Land,
    /// Creature permanent card.
    Creature,
    /// Single-target removal spell or permanent.
    Removal,
    /// Mana acceleration (rocks, dorks, land tutors).
    Ramp,
    /// Mass sweeper or board wipe.
    BoardWipe,
    /// Stack counterspell or stack-based negation.
    Counterspell,
    /// Primary combo enabler or payoff piece.
    ComboPiece,
    /// Named single card (matched case-insensitively by card ID or card name).
    SpecificCard(String),
}

impl DrawOddsCategory {
    /// The seven standard non-specific categories in display order.
    pub const STANDARD_CATEGORIES: [Self; 7] = [
        Self::Land,
        Self::Creature,
        Self::Removal,
        Self::Ramp,
        Self::BoardWipe,
        Self::Counterspell,
        Self::ComboPiece,
    ];

    /// Pure-ASCII display label suitable for Arena-style overlays and logs.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Land => "Land".to_owned(),
            Self::Creature => "Creature".to_owned(),
            Self::Removal => "Removal".to_owned(),
            Self::Ramp => "Ramp".to_owned(),
            Self::BoardWipe => "Board Wipe".to_owned(),
            Self::Counterspell => "Counterspell".to_owned(),
            Self::ComboPiece => "Combo Piece".to_owned(),
            Self::SpecificCard(name) => format!("Card: {name}"),
        }
    }
}

/// One player-known card group remaining in the library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryCardEntry {
    /// Canonical card identifier.
    pub card_id: String,
    /// Pure-ASCII display name.
    pub card_name: String,
    /// Remaining copies of this card in the player's library.
    pub copies_remaining: u32,
    /// Functional categories assigned to this card.
    pub categories: Vec<DrawOddsCategory>,
}

/// Snapshot of a player's known remaining library for draw-odds evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryOddsSnapshot {
    /// Total cards currently remaining in the player's library.
    pub remaining_library: u32,
    /// Known card entries remaining in the player's library.
    pub cards: Vec<LibraryCardEntry>,
    /// Whether the player is on the play (`true`) or on the draw (`false`).
    pub on_play: bool,
    /// Opening hand size used for pre-game Turn 1..=7 land-curve modeling.
    pub opening_hand_size: u32,
}

impl LibraryOddsSnapshot {
    /// Constructs a [`LibraryOddsSnapshot`] with [`DEFAULT_OPENING_HAND_SIZE`].
    #[must_use]
    pub fn new(remaining_library: u32, cards: Vec<LibraryCardEntry>, on_play: bool) -> Self {
        Self {
            remaining_library,
            cards,
            on_play,
            opening_hand_size: DEFAULT_OPENING_HAND_SIZE,
        }
    }

    /// Total copies summed across all entries in [`Self::cards`].
    #[must_use]
    pub fn total_tracked_cards(&self) -> u32 {
        self.cards
            .iter()
            .map(|c| c.copies_remaining)
            .fold(0u32, u32::saturating_add)
    }

    /// Returns remaining copies matching `category`, clamped to `remaining_library`.
    ///
    /// Duplicate category tags on the same card entry are counted only once.
    /// [`DrawOddsCategory::SpecificCard`] matches `card_id` or `card_name` case-insensitively.
    #[must_use]
    pub fn count_matching(&self, category: &DrawOddsCategory) -> u32 {
        let mut total = 0u32;
        for entry in &self.cards {
            if entry.copies_remaining == 0 {
                continue;
            }
            let matches = match category {
                DrawOddsCategory::SpecificCard(query) => {
                    let q = query.trim();
                    !q.is_empty()
                        && (entry.card_id.eq_ignore_ascii_case(q)
                            || entry.card_name.eq_ignore_ascii_case(q))
                }
                _ => entry.categories.iter().any(|c| c == category),
            };
            if matches {
                total = total.saturating_add(entry.copies_remaining);
            }
        }
        total.min(self.remaining_library)
    }

    /// Returns remaining land copies clamped to `remaining_library`.
    #[must_use]
    pub fn land_count(&self) -> u32 {
        self.count_matching(&DrawOddsCategory::Land)
    }

    /// Returns remaining copies matching any card ID in `card_ids` (deduplicated per entry),
    /// clamped strictly to `remaining_library`.
    #[must_use]
    pub fn count_outs_by_id(&self, card_ids: &[String]) -> u32 {
        let wanted: BTreeSet<String> = card_ids
            .iter()
            .map(|id| id.trim().to_ascii_lowercase())
            .filter(|id| !id.is_empty())
            .collect();
        if wanted.is_empty() {
            return 0;
        }
        let mut total = 0u32;
        for entry in &self.cards {
            let id_key = entry.card_id.trim().to_ascii_lowercase();
            let name_key = entry.card_name.trim().to_ascii_lowercase();
            if wanted.contains(&id_key) || wanted.contains(&name_key) {
                total = total.saturating_add(entry.copies_remaining);
            }
        }
        total.min(self.remaining_library)
    }

    /// Returns `true` when tracked card entries do not exceed `remaining_library`.
    #[must_use]
    pub fn is_consistent(&self) -> bool {
        self.total_tracked_cards() <= self.remaining_library
    }
}

/// Multi-horizon draw probabilities for a single category or outs bucket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrawHorizonOdds {
    /// Number of cards drawn without replacement.
    pub draws: u32,
    /// `P(X >= 1)` in `[0.0, 1.0]`.
    pub at_least_one: f64,
    /// `P(X >= 2)` in `[0.0, 1.0]`.
    pub at_least_two: f64,
    /// `P(X == 0)` in `[0.0, 1.0]`.
    pub exact_zero: f64,
    /// `E[X]` expected number of matching cards drawn.
    pub expected_hits: f64,
}

/// Probability of hitting land drops on curve for one turn (`1..=7`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TurnLandCurveOdds {
    /// Turn number (`1..=7`).
    pub turn: u32,
    /// Total cards seen by this turn (or additional draws remaining mid-game).
    pub cards_seen: u32,
    /// Land drops required to stay on curve by `turn`.
    pub land_target: u32,
    /// Probability of achieving at least `land_target` lands on curve.
    pub probability_hit_on_curve: f64,
    /// Probability of drawing at least one land across the turn's card sees.
    pub probability_at_least_one_more: f64,
}

/// Query configuration for [`DrawOddsReport::compute`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawOddsQuery {
    /// Categories to evaluate; defaults to [`DrawOddsCategory::STANDARD_CATEGORIES`] when empty.
    pub categories: Vec<DrawOddsCategory>,
    /// Draw counts to evaluate; defaults to [`DEFAULT_DRAW_HORIZONS`] when empty.
    pub draw_horizons: Vec<u32>,
    /// Whether the querying player is on the play (`true`) or on the draw (`false`).
    pub on_play: bool,
    /// Lands already secured in hand or on the battlefield (0 for pre-game Turn 1..=7 modeling).
    pub current_lands_secured: u32,
    /// Target minimum hits for summary probability evaluation.
    pub min_target_hits: u32,
    /// Explicit card IDs (or names) treated as remaining outs for this board state.
    pub remaining_outs_card_ids: Vec<String>,
}

impl Default for DrawOddsQuery {
    fn default() -> Self {
        Self {
            categories: DrawOddsCategory::STANDARD_CATEGORIES.to_vec(),
            draw_horizons: DEFAULT_DRAW_HORIZONS.to_vec(),
            on_play: true,
            current_lands_secured: 0,
            min_target_hits: 1,
            remaining_outs_card_ids: Vec::new(),
        }
    }
}

/// Draw-odds report row for a single [`DrawOddsCategory`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CategoryDrawReport {
    /// Queried category.
    pub category: DrawOddsCategory,
    /// Matching copies remaining in the player-known library.
    pub remaining_copies: u32,
    /// Fraction of remaining library (`remaining_copies / remaining_library`).
    pub remaining_share: f64,
    /// Per-horizon exact hypergeometric statistics.
    pub horizons: Vec<DrawHorizonOdds>,
}

/// Remaining-outs summary strictly tied to player-known library counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemainingOutsReport {
    /// Total remaining copies matching the requested outs list.
    pub matching_outs_remaining: u32,
    /// Per-horizon exact odds of drawing at least one/two outs.
    pub horizons: Vec<DrawHorizonOdds>,
    /// Deduplicated normalized outs identifiers echoed back for display.
    pub outs_card_ids: Vec<String>,
}

/// Full Arena-style hypergeometric draw-odds overlay report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrawOddsReport {
    /// Remaining player-known library size used for every calculation.
    pub remaining_library: u32,
    /// Play/draw posture used for curve calculations.
    pub on_play: bool,
    /// Category-level odds table.
    pub categories: Vec<CategoryDrawReport>,
    /// Land-curve probabilities for Turns `1..=7`.
    pub land_curve_turns_1_to_7: Vec<TurnLandCurveOdds>,
    /// Explicit remaining-outs summary.
    pub remaining_outs: RemainingOutsReport,
}

impl DrawOddsReport {
    /// Computes a complete [`DrawOddsReport`] strictly from player-known library state.
    #[must_use]
    pub fn compute(snapshot: &LibraryOddsSnapshot, query: &DrawOddsQuery) -> Self {
        let pop_n = snapshot.remaining_library;
        let categories = if query.categories.is_empty() {
            DrawOddsCategory::STANDARD_CATEGORIES.to_vec()
        } else {
            query.categories.clone()
        };

        let mut horizons: Vec<u32> = if query.draw_horizons.is_empty() {
            DEFAULT_DRAW_HORIZONS.to_vec()
        } else {
            query.draw_horizons.clone()
        };
        horizons.sort_unstable();
        horizons.dedup();

        let category_reports = categories
            .into_iter()
            .map(|category| {
                let remaining_copies = snapshot.count_matching(&category);
                let remaining_share = if pop_n == 0 {
                    0.0
                } else {
                    clamp_unit(f64::from(remaining_copies) / f64::from(pop_n))
                };
                let horizon_rows = horizons
                    .iter()
                    .map(|&d| build_horizon_odds(pop_n, remaining_copies, d))
                    .collect();
                CategoryDrawReport {
                    category,
                    remaining_copies,
                    remaining_share,
                    horizons: horizon_rows,
                }
            })
            .collect();

        let lands_in_lib = snapshot.land_count();
        let land_curve_turns_1_to_7 = if query.current_lands_secured == 0 {
            compute_land_curve_odds(
                pop_n,
                lands_in_lib,
                snapshot.opening_hand_size,
                query.on_play,
            )
        } else {
            compute_remaining_land_curve_odds(
                pop_n,
                lands_in_lib,
                query.current_lands_secured,
                query.on_play,
            )
        };

        let mut dedup_outs: BTreeMap<String, String> = BTreeMap::new();
        for raw in &query.remaining_outs_card_ids {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                dedup_outs
                    .entry(trimmed.to_ascii_lowercase())
                    .or_insert_with(|| trimmed.to_owned());
            }
        }
        let outs_card_ids: Vec<String> = dedup_outs.into_values().collect();
        let matching_outs_remaining = snapshot.count_outs_by_id(&outs_card_ids);
        let outs_horizons = horizons
            .iter()
            .map(|&d| build_horizon_odds(pop_n, matching_outs_remaining, d))
            .collect();

        Self {
            remaining_library: pop_n,
            on_play: query.on_play,
            categories: category_reports,
            land_curve_turns_1_to_7,
            remaining_outs: RemainingOutsReport {
                matching_outs_remaining,
                horizons: outs_horizons,
                outs_card_ids,
            },
        }
    }

    /// Looks up the computed report row for `category`.
    #[must_use]
    pub fn category(&self, category: &DrawOddsCategory) -> Option<&CategoryDrawReport> {
        self.categories.iter().find(|c| &c.category == category)
    }
}

/// Convenience wrapper for [`DrawOddsReport::compute`].
#[must_use]
pub fn compute_draw_odds_report(
    snapshot: &LibraryOddsSnapshot,
    query: &DrawOddsQuery,
) -> DrawOddsReport {
    DrawOddsReport::compute(snapshot, query)
}

/// Computes pre-game Turn `1..=7` curve-hitting land probabilities on play or draw.
///
/// On the play, a player sees `opening_hand_size + (turn - 1)` cards by `turn`.
/// On the draw, a player sees `opening_hand_size + turn` cards by `turn`.
#[must_use]
pub fn compute_land_curve_odds(
    total_deck_size: u32,
    total_lands: u32,
    opening_hand_size: u32,
    on_play: bool,
) -> Vec<TurnLandCurveOdds> {
    let valid_lands = total_lands.min(total_deck_size);
    (1u32..=7u32)
        .map(|turn| {
            let extra_draws = if on_play { turn - 1 } else { turn };
            let cards_seen = opening_hand_size
                .saturating_add(extra_draws)
                .min(total_deck_size);
            let prob_curve = if total_deck_size == 0 {
                0.0
            } else {
                hypergeom_survival(total_deck_size, valid_lands, cards_seen, turn)
            };
            let prob_one = if total_deck_size == 0 {
                0.0
            } else {
                hypergeom_survival(total_deck_size, valid_lands, cards_seen, 1)
            };
            TurnLandCurveOdds {
                turn,
                cards_seen,
                land_target: turn,
                probability_hit_on_curve: prob_curve,
                probability_at_least_one_more: prob_one,
            }
        })
        .collect()
}

/// Computes mid-game Turn `1..=7` land-curve probabilities given `lands_secured` already in hand
/// or play and the remaining unseen library.
#[must_use]
pub fn compute_remaining_land_curve_odds(
    remaining_library: u32,
    lands_in_library: u32,
    lands_secured: u32,
    on_play: bool,
) -> Vec<TurnLandCurveOdds> {
    let valid_lands = lands_in_library.min(remaining_library);
    (1u32..=7u32)
        .map(|turn| {
            let draws_ahead = if on_play { turn - 1 } else { turn };
            let effective_draws = draws_ahead.min(remaining_library);
            let lands_needed = turn.saturating_sub(lands_secured);
            let prob_curve = if lands_needed == 0 {
                1.0
            } else if remaining_library == 0 {
                0.0
            } else {
                hypergeom_survival(
                    remaining_library,
                    valid_lands,
                    effective_draws,
                    lands_needed,
                )
            };
            let prob_one = if remaining_library == 0 || effective_draws == 0 {
                0.0
            } else {
                hypergeom_survival(remaining_library, valid_lands, effective_draws, 1)
            };
            TurnLandCurveOdds {
                turn,
                cards_seen: effective_draws,
                land_target: turn,
                probability_hit_on_curve: prob_curve,
                probability_at_least_one_more: prob_one,
            }
        })
        .collect()
}

/// Bot decision kind weighted by [`score_draw_plan_with_odds`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawPlanKind {
    /// Keep the current opening hand.
    MulliganKeep,
    /// Ship (mulligan) the current opening hand for a fresh draw.
    MulliganShip,
    /// Search the library for a specific out or key card.
    TutorTarget,
    /// Cast a cantrip or card-selection spell to dig toward hits.
    CantripSelect,
}

/// Candidate mulligan, tutoring, or cantrip plan to be scored against exact draw odds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrawPlanCandidate {
    /// Stable identifier for this candidate plan.
    pub plan_id: String,
    /// Category of draw/selection action.
    pub kind: DrawPlanKind,
    /// Non-odds baseline heuristic score produced by the caller.
    pub base_heuristic_score: f64,
    /// Card category or specific card sought by this plan.
    pub desired_category: DrawOddsCategory,
    /// Cards seen/drawn by executing the plan.
    pub draws_granted: u32,
    /// Minimum matching hits desired for success.
    pub min_hits_needed: u32,
    /// Lands already secured in hand or battlefield (used for curve weighting).
    pub lands_already_secured: u32,
    /// Target land turn (`1..=7`), or `0` to skip land-curve scoring.
    pub target_land_turn: u32,
    /// Tempo/mana expenditure penalty subtracted from the final score.
    pub mana_cost_penalty: f64,
}

/// Output score and transparent breakdown returned by [`score_draw_plan_with_odds`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoredDrawPlan {
    /// Echoed plan identifier.
    pub plan_id: String,
    /// Echoed plan kind.
    pub kind: DrawPlanKind,
    /// Finite clamped baseline heuristic score.
    pub base_score: f64,
    /// Exact hypergeometric probability of achieving `min_hits_needed`.
    pub hit_probability: f64,
    /// Exact probability of hitting `target_land_turn` land drop on curve.
    pub land_curve_probability: f64,
    /// Expected number of matching hits across `draws_granted`.
    pub expected_hits: f64,
    /// Delta added to `base_score` by exact odds weighting and mana penalty.
    pub odds_adjustment: f64,
    /// Final combined heuristic score.
    pub total_score: f64,
    /// Pure-ASCII rationale summary for debug traces and AI explainability.
    pub rationale: String,
}

/// Scores a mulligan, tutoring, or cantrip candidate using exact hypergeometric odds and
/// archetype priorities.
#[must_use]
pub fn score_draw_plan_with_odds(
    snapshot: &LibraryOddsSnapshot,
    candidate: &DrawPlanCandidate,
    archetype: DeckArchetype,
) -> ScoredDrawPlan {
    let profile = archetype_profile(archetype);
    let pop_n = snapshot.remaining_library;
    let matches = snapshot.count_matching(&candidate.desired_category);
    let effective_draws = candidate.draws_granted.min(pop_n);
    let base_score = sanitize_finite(candidate.base_heuristic_score);
    let mana_penalty = sanitize_finite(candidate.mana_cost_penalty).max(0.0);

    let hit_probability = if candidate.min_hits_needed == 0 {
        1.0
    } else if pop_n == 0 || effective_draws == 0 {
        0.0
    } else {
        hypergeom_survival(pop_n, matches, effective_draws, candidate.min_hits_needed)
    };
    let expected_hits = if pop_n == 0 || effective_draws == 0 {
        0.0
    } else {
        hypergeom_expected_value(pop_n, matches, effective_draws)
    };

    let target_turn = candidate.target_land_turn.min(7);
    let land_curve_probability = if target_turn == 0 {
        hit_probability
    } else {
        let lands_in_lib = snapshot.land_count();
        let needed = target_turn.saturating_sub(candidate.lands_already_secured);
        if needed == 0 {
            1.0
        } else if pop_n == 0 {
            0.0
        } else {
            let draws_by_turn = if snapshot.on_play {
                target_turn - 1
            } else {
                target_turn
            }
            .min(pop_n);
            hypergeom_survival(pop_n, lands_in_lib, draws_by_turn, needed)
        }
    };

    let combo_weight = 1.0 + f64::from(profile.combo_focus) * 0.4;
    let interaction_weight = 1.0 + f64::from(profile.interaction_hold) * 0.35;
    let odds_adjustment = match candidate.kind {
        DrawPlanKind::MulliganKeep => {
            // Reward strong land-curve stability and playable hit odds; penalize mana-screw risk.
            let curve_term = (land_curve_probability - 0.5) * 32.0;
            let action_term = (hit_probability - 0.35) * 18.0 * interaction_weight;
            curve_term + action_term - mana_penalty
        }
        DrawPlanKind::MulliganShip => {
            // Shipping gains value when current hand's curve/hit odds are poor.
            let miss_curve_term = (0.5 - land_curve_probability) * 28.0;
            let miss_hit_term = (0.4 - hit_probability) * 14.0;
            // Fixed card-disadvantage tax for mulliganing.
            miss_curve_term + miss_hit_term - 4.0 - mana_penalty
        }
        DrawPlanKind::TutorTarget => {
            // Tutoring shines most when natural draw odds are low and copies exist.
            if matches == 0 {
                -25.0 - mana_penalty
            } else {
                let scarcity_bonus = (1.0 - hit_probability) * 18.0 * combo_weight;
                let curve_support = land_curve_probability * 8.0;
                14.0 + scarcity_bonus + curve_support - mana_penalty
            }
        }
        DrawPlanKind::CantripSelect => {
            // Cantrips scale directly with exact hit probability and expected hits.
            let hit_term = hit_probability * 22.0 * interaction_weight;
            let ev_term = expected_hits * 6.0 * combo_weight;
            hit_term + ev_term - mana_penalty
        }
    };

    let odds_adjustment = sanitize_finite(odds_adjustment);
    let total_score = sanitize_finite(base_score + odds_adjustment);
    let rationale = format!(
        "plan={:?} category={} hit_p={:.4} curve_p={:.4} ev={:.3} adj={:+.2}",
        candidate.kind,
        candidate.desired_category.label(),
        hit_probability,
        land_curve_probability,
        expected_hits,
        odds_adjustment
    );

    ScoredDrawPlan {
        plan_id: candidate.plan_id.clone(),
        kind: candidate.kind,
        base_score,
        hit_probability,
        land_curve_probability,
        expected_hits,
        odds_adjustment,
        total_score,
        rationale,
    }
}

/// Exact overflow-safe floating-point hypergeometric probability mass function `P(X = hits_x)`.
///
/// Uses log-binomial evaluation backed by Lanczos log-gamma (with a direct multiplicative
/// fast path for small binomial indices for near-machine-epsilon accuracy). Returns `0.0` on
/// invalid or impossible domains (`successes_k > pop_n`, `draws_n > pop_n`, out-of-range
/// `hits_x`) and `1.0` when `pop_n == 0 && draws_n == 0 && hits_x == 0`.
#[must_use]
pub fn hypergeom_pmf(pop_n: u32, successes_k: u32, draws_n: u32, hits_x: u32) -> f64 {
    if successes_k > pop_n || draws_n > pop_n {
        return 0.0;
    }
    if hits_x > draws_n || hits_x > successes_k {
        return 0.0;
    }
    let failures_avail = pop_n - successes_k;
    let failures_needed = draws_n - hits_x;
    if failures_needed > failures_avail {
        return 0.0;
    }
    if draws_n == 0 || pop_n == 0 || successes_k == 0 || successes_k == pop_n || draws_n == pop_n {
        return 1.0;
    }

    let log_p = ln_binom(successes_k, hits_x) + ln_binom(failures_avail, failures_needed)
        - ln_binom(pop_n, draws_n);
    if !log_p.is_finite() {
        return 0.0;
    }
    if log_p >= 0.0 {
        return 1.0;
    }
    clamp_unit(log_p.exp())
}

/// Overflow-safe floating-point hypergeometric cumulative distribution function
/// `P(X <= max_hits)`.
///
/// Returns `0.0` when `successes_k > pop_n` or `draws_n > pop_n`, and sums the shorter tail
/// for maximum floating-point precision.
#[must_use]
pub fn hypergeom_cdf(pop_n: u32, successes_k: u32, draws_n: u32, max_hits: u32) -> f64 {
    if successes_k > pop_n || draws_n > pop_n {
        return 0.0;
    }
    let failures_avail = pop_n - successes_k;
    let min_possible = draws_n.saturating_sub(failures_avail);
    let max_possible = draws_n.min(successes_k);

    if max_hits < min_possible {
        return 0.0;
    }
    if max_hits >= max_possible {
        return 1.0;
    }

    let left_terms = (max_hits - min_possible).saturating_add(1);
    let right_terms = max_possible - max_hits;
    if left_terms <= right_terms {
        let mut sum = 0.0;
        for x in min_possible..=max_hits {
            sum += hypergeom_pmf(pop_n, successes_k, draws_n, x);
        }
        clamp_unit(sum)
    } else {
        let mut upper = 0.0;
        for x in (max_hits + 1)..=max_possible {
            upper += hypergeom_pmf(pop_n, successes_k, draws_n, x);
        }
        clamp_unit(1.0 - upper)
    }
}

/// Overflow-safe floating-point hypergeometric survival function `P(X >= min_hits)`.
///
/// Returns `0.0` when `successes_k > pop_n` or `draws_n > pop_n`, and sums the shorter tail
/// for maximum floating-point precision.
#[must_use]
pub fn hypergeom_survival(pop_n: u32, successes_k: u32, draws_n: u32, min_hits: u32) -> f64 {
    if successes_k > pop_n || draws_n > pop_n {
        return 0.0;
    }
    if min_hits == 0 {
        return 1.0;
    }
    let failures_avail = pop_n - successes_k;
    let min_possible = draws_n.saturating_sub(failures_avail);
    let max_possible = draws_n.min(successes_k);

    if min_hits <= min_possible {
        return 1.0;
    }
    if min_hits > max_possible {
        return 0.0;
    }

    let right_terms = (max_possible - min_hits).saturating_add(1);
    let left_terms = min_hits - min_possible;
    if right_terms <= left_terms {
        let mut sum = 0.0;
        for x in min_hits..=max_possible {
            sum += hypergeom_pmf(pop_n, successes_k, draws_n, x);
        }
        clamp_unit(sum)
    } else {
        let mut lower = 0.0;
        for x in min_possible..min_hits {
            lower += hypergeom_pmf(pop_n, successes_k, draws_n, x);
        }
        clamp_unit(1.0 - lower)
    }
}

/// Expected number of successes `E[X] = n * K / N` for a hypergeometric draw.
///
/// Returns `0.0` when `pop_n == 0`, `successes_k > pop_n`, or `draws_n > pop_n`.
#[must_use]
pub fn hypergeom_expected_value(pop_n: u32, successes_k: u32, draws_n: u32) -> f64 {
    if pop_n == 0 || successes_k > pop_n || draws_n > pop_n {
        return 0.0;
    }
    let value = (f64::from(draws_n) * f64::from(successes_k)) / f64::from(pop_n);
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// Computes `ln(C(n, k))` safely without overflow for any `u32` inputs.
#[must_use]
pub fn ln_binom(n: u32, k: u32) -> f64 {
    if k > n {
        return f64::NEG_INFINITY;
    }
    let r = k.min(n - k);
    if r == 0 {
        return 0.0;
    }
    if r == 1 {
        return f64::from(n).ln();
    }
    if r <= 64 {
        let mut acc = 0.0;
        for i in 0..r {
            acc += f64::from(n - i).ln() - f64::from(i + 1).ln();
        }
        return acc;
    }
    ln_gamma_lanczos(f64::from(n) + 1.0)
        - ln_gamma_lanczos(f64::from(r) + 1.0)
        - ln_gamma_lanczos(f64::from(n - r) + 1.0)
}

/// Lanczos approximation (`g = 7`, 9 coefficients) to `ln(Gamma(x))` for positive real `x`.
fn ln_gamma_lanczos(x: f64) -> f64 {
    const COEFFS: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    const G: f64 = 7.0;

    if x <= 0.0 || !x.is_finite() {
        return 0.0;
    }
    let z = x - 1.0;
    let mut acc = COEFFS[0];
    for (idx, &coeff) in COEFFS.iter().enumerate().skip(1) {
        acc += coeff / (z + idx as f64);
    }
    let t = z + G + 0.5;
    0.5 * (2.0 * std::f64::consts::PI).ln() + (z + 0.5) * t.ln() - t + acc.ln()
}

fn build_horizon_odds(pop_n: u32, successes_k: u32, draws: u32) -> DrawHorizonOdds {
    if pop_n == 0 || draws == 0 {
        return DrawHorizonOdds {
            draws,
            at_least_one: 0.0,
            at_least_two: 0.0,
            exact_zero: 1.0,
            expected_hits: 0.0,
        };
    }
    let eff_k = successes_k.min(pop_n);
    let eff_d = draws.min(pop_n);
    DrawHorizonOdds {
        draws,
        at_least_one: hypergeom_survival(pop_n, eff_k, eff_d, 1),
        at_least_two: hypergeom_survival(pop_n, eff_k, eff_d, 2),
        exact_zero: hypergeom_pmf(pop_n, eff_k, eff_d, 0),
        expected_hits: hypergeom_expected_value(pop_n, eff_k, eff_d),
    }
}

fn clamp_unit(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn sanitize_finite(value: f64) -> f64 {
    if value.is_finite() { value } else { 0.0 }
}
