//! Deterministic pure-integer smart mana auto-tapper planner.

use crate::types::{
    FullControlMode, HandDemand, ManaColor, ManaPool, ManaSource, ManaSymbol, PaymentStatus,
    PlannedTap, PlanningRequest, TapPreview, UndoSnapshot, WarningBadge,
};

/// Base penalty for tapping a basic land.
pub const PENALTY_BASIC: i64 = 10;
/// Base penalty for tapping a single-color non-basic source.
pub const PENALTY_NON_BASIC_SINGLE: i64 = 20;
/// Base penalty for tapping a dual or multi-color fixer.
pub const PENALTY_DUAL_MULTI: i64 = 100;
/// Extra penalty per additional color producible beyond the first.
pub const PENALTY_EXTRA_COLOR: i64 = 25;
/// Penalty per matching color pip demanded by remaining spells in hand.
pub const PENALTY_HAND_DEMAND_MATCH: i64 = 80;
/// Heavy penalty if tapping this source removes the last available producer of a demanded color.
pub const PENALTY_HAND_UNIQUE_FIX: i64 = 250;
/// Penalty for tapping a utility land.
pub const PENALTY_UTILITY: i64 = 500;
/// Penalty for tapping a source with a non-mana activated ability.
pub const PENALTY_ACTIVATED_ABILITY: i64 = 300;
/// Penalty for tapping a creature source (mana dork).
pub const PENALTY_CREATURE: i64 = 600;
/// Penalty per point of life cost (pain lands, etc.).
pub const PENALTY_LIFE_PER_POINT: i64 = 1_000;
/// Penalty for sacrificing a source (e.g. Treasure token).
pub const PENALTY_SACRIFICE: i64 = 5_000;
/// Scale applied to `ManaSource::priority_override` (positive = tap sooner).
pub const PRIORITY_OVERRIDE_SCALE: i64 = 1_000;
/// Life cost of paying a Phyrexian mana symbol with life.
pub const PHYREXIAN_LIFE_COST: u32 = 2;
/// Threshold at or below which a low-life warning badge is emitted.
pub const LOW_LIFE_THRESHOLD: u32 = 5;

/// Smart mana auto-tapper planner using pure integer scoring.
#[derive(Debug, Default, Clone, Copy)]
pub struct AutoTapPlanner;

impl AutoTapPlanner {
    /// Plans the lowest-penalty deterministic tap sequence to pay `request.cost`.
    #[must_use]
    pub fn plan_payment(request: &PlanningRequest) -> TapPreview {
        let mut previously_untapped: Vec<String> = request
            .sources
            .iter()
            .filter(|s| !s.is_tapped())
            .map(|s| s.id.clone())
            .collect();
        previously_untapped.sort();

        // Eligible sources: untapped, not summoning-sick creature, not excluded, produces >= 1.
        let eligible_indices: Vec<usize> = request
            .sources
            .iter()
            .enumerate()
            .filter(|(_, s)| s.is_eligible() && !request.excluded_sources.contains(&s.id))
            .map(|(idx, _)| idx)
            .collect();

        // Full Control bypasses auto-tapping and prompts manual selection.
        if request.full_control == FullControlMode::Enabled {
            let colors_left_open = compute_colors_left_open(
                &request.sources,
                &eligible_indices,
                &[],
                &request.floating,
            );
            let mut preview = TapPreview {
                status: PaymentStatus::ManualSelectionRequired,
                highlighted_source_ids: Vec::new(),
                planned_taps: Vec::new(),
                floating_spent: ManaPool::empty(),
                floating_remainder: request.floating,
                total_life_cost: 0,
                phyrexian_life_paid: 0,
                colors_left_open,
                warning_badges: vec![WarningBadge::ManualControlRequired],
                manual_prompt: Some(
                    "Full Control enabled: manually select mana sources to pay cost.".to_string(),
                ),
                unpaid_symbols: Vec::new(),
                undo_snapshot: UndoSnapshot {
                    previous_floating: request.floating,
                    previous_life: request.available_life,
                    previously_untapped_source_ids: previously_untapped,
                    tapped_source_ids: Vec::new(),
                },
                total_penalty_score: 0,
                digest_fnv1a64: 0,
            };
            let _ = preview.seal_digest();
            return preview;
        }

        let mut remaining_floating = request.floating;
        let mut floating_spent = ManaPool::empty();
        let mut used = vec![false; request.sources.len()];
        let mut planned_taps: Vec<PlannedTap> = Vec::new();
        let mut total_life_cost: u32 = 0;
        let mut phyrexian_life_paid: u32 = 0;
        let mut warning_badges: Vec<WarningBadge> = Vec::new();
        let mut unpaid_symbols: Vec<ManaSymbol> = Vec::new();

        // Partition symbols by specificity: colorless -> colored -> Phyrexian -> hybrid -> generic+X.
        let mut colorless_needed: u32 = 0;
        let mut colored_needed: Vec<ManaColor> = Vec::new();
        let mut phyrexian_needed: Vec<ManaColor> = Vec::new();
        let mut hybrid_needed: Vec<(ManaColor, ManaColor)> = Vec::new();
        let mut generic_needed: u32 = 0;

        for symbol in &request.cost.symbols {
            match *symbol {
                ManaSymbol::Colorless(n) => colorless_needed = colorless_needed.saturating_add(n),
                ManaSymbol::Colored(ManaColor::C) => {
                    colorless_needed = colorless_needed.saturating_add(1);
                }
                ManaSymbol::Colored(c) => colored_needed.push(c),
                ManaSymbol::Phyrexian(c) => phyrexian_needed.push(c),
                ManaSymbol::Hybrid(a, b) => hybrid_needed.push((a, b)),
                ManaSymbol::Generic(n) => generic_needed = generic_needed.saturating_add(n),
                ManaSymbol::X(count) => {
                    generic_needed =
                        generic_needed.saturating_add(count.saturating_mul(request.x_value));
                }
            }
        }

        // 1. Strict colorless (`C`), bounded against adversarial counts and OOM tails.
        const MAX_PLANNER_UNIT_STEPS: u32 = 4_096;
        const MAX_UNPAID_EXPANDED_SYMBOLS: u32 = 64;

        let mut colorless_remaining = colorless_needed;
        let mut colorless_steps = 0_u32;
        while colorless_remaining > 0 && colorless_steps < MAX_PLANNER_UNIT_STEPS {
            if !pay_single_color(
                ManaColor::C,
                request,
                &eligible_indices,
                &mut used,
                &mut remaining_floating,
                &mut floating_spent,
                &mut planned_taps,
                &mut total_life_cost,
                "strict colorless cost",
            ) {
                break;
            }
            colorless_remaining -= 1;
            colorless_steps += 1;
        }
        if colorless_remaining > 0 {
            if colorless_remaining <= MAX_UNPAID_EXPANDED_SYMBOLS {
                for _ in 0..colorless_remaining {
                    unpaid_symbols.push(ManaSymbol::Colorless(1));
                }
            } else {
                unpaid_symbols.push(ManaSymbol::Colorless(colorless_remaining));
            }
        }

        // 2. Strict colored (`W`, `U`, `B`, `R`, `G`).
        for color in colored_needed {
            if !pay_single_color(
                color,
                request,
                &eligible_indices,
                &mut used,
                &mut remaining_floating,
                &mut floating_spent,
                &mut planned_taps,
                &mut total_life_cost,
                "colored pip requirement",
            ) {
                unpaid_symbols.push(ManaSymbol::Colored(color));
            }
        }

        // 3. Phyrexian mana: prefer mana first, fall back to 2 life if allowed.
        for color in phyrexian_needed {
            if pay_single_color(
                color,
                request,
                &eligible_indices,
                &mut used,
                &mut remaining_floating,
                &mut floating_spent,
                &mut planned_taps,
                &mut total_life_cost,
                "Phyrexian paid with mana",
            ) {
                continue;
            }
            if request.allow_phyrexian_life
                && request.available_life >= total_life_cost.saturating_add(PHYREXIAN_LIFE_COST)
            {
                total_life_cost = total_life_cost.saturating_add(PHYREXIAN_LIFE_COST);
                phyrexian_life_paid = phyrexian_life_paid.saturating_add(PHYREXIAN_LIFE_COST);
                warning_badges.push(WarningBadge::PhyrexianLifePaid {
                    color,
                    life_cost: PHYREXIAN_LIFE_COST,
                });
            } else {
                unpaid_symbols.push(ManaSymbol::Phyrexian(color));
            }
        }

        // 4. Hybrid mana: pick branch preserving the rarest future color in hand.
        for (a, b) in hybrid_needed {
            let (first, second) =
                choose_hybrid_order(a, b, request, &eligible_indices, &used, &remaining_floating);
            if pay_single_color(
                first,
                request,
                &eligible_indices,
                &mut used,
                &mut remaining_floating,
                &mut floating_spent,
                &mut planned_taps,
                &mut total_life_cost,
                "hybrid branch preserving rarer color",
            ) {
                continue;
            }
            if pay_single_color(
                second,
                request,
                &eligible_indices,
                &mut used,
                &mut remaining_floating,
                &mut floating_spent,
                &mut planned_taps,
                &mut total_life_cost,
                "hybrid fallback branch",
            ) {
                continue;
            }
            unpaid_symbols.push(ManaSymbol::Hybrid(a, b));
        }

        // 5. Generic + X mana: spend floating first, then lowest-penalty remaining sources.
        let mut generic_remaining = generic_needed;
        let mut generic_steps = 0_u32;
        while generic_remaining > 0 && generic_steps < MAX_PLANNER_UNIT_STEPS {
            if spend_generic_floating(
                &mut remaining_floating,
                &mut floating_spent,
                &request.hand_color_demand,
            ) {
                generic_remaining -= 1;
                generic_steps += 1;
                continue;
            }
            if let Some((idx, produced, penalty)) =
                pick_best_generic_source(request, &eligible_indices, &used)
            {
                used[idx] = true;
                let source = &request.sources[idx];
                total_life_cost = total_life_cost.saturating_add(source.life_cost);
                planned_taps.push(PlannedTap {
                    source_id: source.id.clone(),
                    source_name: source.name.clone(),
                    produced,
                    life_cost: source.life_cost,
                    penalty_score: penalty,
                    reason: format!("generic payment ({})", describe_source(source)),
                });
                generic_remaining -= 1;
                generic_steps += 1;
            } else {
                break;
            }
        }
        if generic_remaining > 0 {
            if generic_remaining <= MAX_UNPAID_EXPANDED_SYMBOLS {
                for _ in 0..generic_remaining {
                    unpaid_symbols.push(ManaSymbol::Generic(1));
                }
            } else {
                unpaid_symbols.push(ManaSymbol::Generic(generic_remaining));
            }
        }

        // Emit per-source warning badges deterministically in tap order.
        let mut highlighted_source_ids: Vec<String> = Vec::with_capacity(planned_taps.len());
        let mut total_penalty_score: i64 = 0;
        for tap in &planned_taps {
            highlighted_source_ids.push(tap.source_id.clone());
            total_penalty_score = total_penalty_score.saturating_add(tap.penalty_score);
            if let Some(source) = request.sources.iter().find(|s| s.id == tap.source_id) {
                if source.life_cost > 0 {
                    warning_badges.push(WarningBadge::PainLifeCost {
                        source_id: source.id.clone(),
                        life_cost: source.life_cost,
                    });
                }
                if source.requires_sacrifice() {
                    warning_badges.push(WarningBadge::SacrificeRequired {
                        source_id: source.id.clone(),
                    });
                }
                if source.is_utility() {
                    warning_badges.push(WarningBadge::UtilityLandTapped {
                        source_id: source.id.clone(),
                    });
                }
                if source.is_creature() {
                    warning_badges.push(WarningBadge::ManaCreatureTapped {
                        source_id: source.id.clone(),
                    });
                }
            }
        }

        let remaining_life = request.available_life.saturating_sub(total_life_cost);
        if total_life_cost > 0 && remaining_life <= LOW_LIFE_THRESHOLD {
            warning_badges.push(WarningBadge::LowLifeWarning { remaining_life });
        }

        let status = if unpaid_symbols.is_empty() {
            PaymentStatus::AutoPlanned
        } else {
            warning_badges.push(WarningBadge::UnpayableCost);
            PaymentStatus::Unpayable
        };

        let colors_left_open = compute_colors_left_open(
            &request.sources,
            &eligible_indices,
            &used,
            &remaining_floating,
        );

        let mut preview = TapPreview {
            status,
            highlighted_source_ids: highlighted_source_ids.clone(),
            planned_taps,
            floating_spent,
            floating_remainder: remaining_floating,
            total_life_cost,
            phyrexian_life_paid,
            colors_left_open,
            warning_badges,
            manual_prompt: None,
            unpaid_symbols,
            undo_snapshot: UndoSnapshot {
                previous_floating: request.floating,
                previous_life: request.available_life,
                previously_untapped_source_ids: previously_untapped,
                tapped_source_ids: highlighted_source_ids,
            },
            total_penalty_score,
            digest_fnv1a64: 0,
        };
        let _ = preview.seal_digest();
        preview
    }
}

/// Computes the deterministic integer penalty for tapping `source`.
/// Lower score means the planner prefers tapping this source earlier.
#[must_use]
pub fn score_source_penalty(
    source: &ManaSource,
    hand_demand: &HandDemand,
    all_sources: &[ManaSource],
    eligible_indices: &[usize],
    used: &[bool],
) -> i64 {
    let mut penalty = if source.is_basic() && !source.is_dual_or_multi() {
        PENALTY_BASIC
    } else if source.is_dual_or_multi() {
        PENALTY_DUAL_MULTI
    } else {
        PENALTY_NON_BASIC_SINGLE
    };

    if source.produces.len() > 1 {
        let extra = (source.produces.len() - 1) as i64;
        penalty = penalty.saturating_add(extra.saturating_mul(PENALTY_EXTRA_COLOR));
    }

    // Penalize tapping sources that match colors demanded by remaining spells in hand.
    for &color in &source.produces {
        let demand = hand_demand.get(color);
        if demand > 0 {
            penalty =
                penalty.saturating_add(i64::from(demand).saturating_mul(PENALTY_HAND_DEMAND_MATCH));
            // Check if this is the last untapped eligible source for that demanded color.
            let remaining_producers = eligible_indices
                .iter()
                .filter(|&&idx| !used[idx] && all_sources[idx].can_produce(color))
                .count();
            if remaining_producers <= 1 {
                penalty = penalty.saturating_add(PENALTY_HAND_UNIQUE_FIX);
            }
        }
    }

    if source.is_utility() {
        penalty = penalty.saturating_add(PENALTY_UTILITY);
    }
    if source.has_activated_ability() {
        penalty = penalty.saturating_add(PENALTY_ACTIVATED_ABILITY);
    }
    if source.is_creature() {
        penalty = penalty.saturating_add(PENALTY_CREATURE);
    }
    if source.life_cost > 0 {
        penalty = penalty
            .saturating_add(i64::from(source.life_cost).saturating_mul(PENALTY_LIFE_PER_POINT));
    }
    if source.requires_sacrifice() {
        penalty = penalty.saturating_add(PENALTY_SACRIFICE);
    }

    // Positive priority_override encourages tapping sooner (lowers penalty).
    penalty
        .saturating_sub(i64::from(source.priority_override).saturating_mul(PRIORITY_OVERRIDE_SCALE))
}

#[allow(clippy::too_many_arguments)]
fn pay_single_color(
    color: ManaColor,
    request: &PlanningRequest,
    eligible_indices: &[usize],
    used: &mut [bool],
    remaining_floating: &mut ManaPool,
    floating_spent: &mut ManaPool,
    planned_taps: &mut Vec<PlannedTap>,
    total_life_cost: &mut u32,
    reason_tag: &str,
) -> bool {
    if remaining_floating.try_spend(color, 1) {
        floating_spent.add(color, 1);
        return true;
    }

    let mut best: Option<(i64, &str, usize)> = None;
    for &idx in eligible_indices {
        if used[idx] {
            continue;
        }
        let source = &request.sources[idx];
        if !source.can_produce(color) {
            continue;
        }
        let penalty = score_source_penalty(
            source,
            &request.hand_color_demand,
            &request.sources,
            eligible_indices,
            used,
        );
        let candidate = (penalty, source.id.as_str(), idx);
        if best.is_none_or(|b| candidate.0 < b.0 || (candidate.0 == b.0 && candidate.1 < b.1)) {
            best = Some(candidate);
        }
    }

    if let Some((penalty, _, idx)) = best {
        used[idx] = true;
        let source = &request.sources[idx];
        *total_life_cost = total_life_cost.saturating_add(source.life_cost);
        planned_taps.push(PlannedTap {
            source_id: source.id.clone(),
            source_name: source.name.clone(),
            produced: color,
            life_cost: source.life_cost,
            penalty_score: penalty,
            reason: format!("{reason_tag} ({})", describe_source(source)),
        });
        true
    } else {
        false
    }
}

fn spend_generic_floating(
    remaining_floating: &mut ManaPool,
    floating_spent: &mut ManaPool,
    hand_demand: &HandDemand,
) -> bool {
    // Prefer spending colorless first, then colors with lowest hand demand.
    let mut best: Option<(i64, ManaColor)> = None;
    for color in ManaColor::ALL {
        if remaining_floating.get(color) == 0 {
            continue;
        }
        let priority = if color == ManaColor::C {
            -1_000_i64
        } else {
            i64::from(hand_demand.get(color))
        };
        if best.is_none_or(|b| priority < b.0) {
            best = Some((priority, color));
        }
    }

    if let Some((_, color)) = best {
        let _ = remaining_floating.try_spend(color, 1);
        floating_spent.add(color, 1);
        true
    } else {
        false
    }
}

fn pick_best_generic_source(
    request: &PlanningRequest,
    eligible_indices: &[usize],
    used: &[bool],
) -> Option<(usize, ManaColor, i64)> {
    let mut best: Option<(i64, &str, usize, ManaColor)> = None;
    for &idx in eligible_indices {
        if used[idx] {
            continue;
        }
        let source = &request.sources[idx];
        let penalty = score_source_penalty(
            source,
            &request.hand_color_demand,
            &request.sources,
            eligible_indices,
            used,
        );
        // For generic mana, pick the produced color with lowest hand demand (preferring C).
        let produced = source.produces.iter().copied().min_by_key(|&c| {
            let demand = if c == ManaColor::C {
                0
            } else {
                request.hand_color_demand.get(c).saturating_add(1)
            };
            (demand, c)
        })?;
        let candidate = (penalty, source.id.as_str(), idx, produced);
        if best.is_none_or(|b| candidate.0 < b.0 || (candidate.0 == b.0 && candidate.1 < b.1)) {
            best = Some(candidate);
        }
    }

    best.map(|(penalty, _, idx, produced)| (idx, produced, penalty))
}

fn choose_hybrid_order(
    a: ManaColor,
    b: ManaColor,
    request: &PlanningRequest,
    eligible_indices: &[usize],
    used: &[bool],
    remaining_floating: &ManaPool,
) -> (ManaColor, ManaColor) {
    // Surplus = remaining supply (floating + untapped producers) - hand demand.
    // Spend the color with HIGHER surplus first to preserve the rarer future color in hand.
    let surplus = |c: ManaColor| -> i64 {
        let producers = eligible_indices
            .iter()
            .filter(|&&idx| !used[idx] && request.sources[idx].can_produce(c))
            .count() as i64;
        let floating = i64::from(remaining_floating.get(c));
        let demand = i64::from(request.hand_color_demand.get(c));
        floating + producers - demand
    };

    let sa = surplus(a);
    let sb = surplus(b);
    if sa >= sb { (a, b) } else { (b, a) }
}

fn compute_colors_left_open(
    sources: &[ManaSource],
    eligible_indices: &[usize],
    used: &[bool],
    remaining_floating: &ManaPool,
) -> Vec<ManaColor> {
    let mut open = [false; 6];
    for color in ManaColor::ALL {
        if remaining_floating.get(color) > 0 {
            open[color.index()] = true;
        }
    }
    for &idx in eligible_indices {
        if used.get(idx).copied().unwrap_or(false) {
            continue;
        }
        for &color in &sources[idx].produces {
            open[color.index()] = true;
        }
    }
    ManaColor::ALL
        .into_iter()
        .filter(|&c| open[c.index()])
        .collect()
}

fn describe_source(source: &ManaSource) -> String {
    if source.requires_sacrifice() {
        "sacrifice source".to_string()
    } else if source.life_cost > 0 {
        format!("pain land -{} life", source.life_cost)
    } else if source.is_creature() {
        "mana creature".to_string()
    } else if source.is_utility() {
        "utility land".to_string()
    } else if source.is_basic() && !source.is_dual_or_multi() {
        "basic land".to_string()
    } else if source.is_dual_or_multi() {
        "multi-color source".to_string()
    } else {
        "mana source".to_string()
    }
}
