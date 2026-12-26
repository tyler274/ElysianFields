//! CR 614 / CR 616 multi-replacement DAG solver.
//!
//! Guarantees:
//! - CR 614.5: each replacement rule applies at most once per event (no infinite loops).
//! - CR 614.15: self-replacement effects run strictly before general replacement effects.
//! - CR 616.1: affected-player ordering lets the player maximize, minimize, or follow
//!   deterministic rule ID order (for example, *Doubling Season* + *Hardened Scales*
//!   producing either `(1 + 1) * 2 = 4` / `(3 + 1) * 2 = 8` or `(1 * 2) + 1 = 3` /
//!   `(3 * 2) + 1 = 7`).

use std::collections::{BTreeSet, HashMap};

use ef_mtg_rules::ObjectId;
use serde::{Deserialize, Serialize};

/// CR 614.15 priority tier for a replacement effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementPriority {
    /// Self-replacement effect modifying the object's own event (runs first).
    SelfReplacement,
    /// General replacement effect modifying external events (runs after self-replacements).
    General,
}

/// Event category matched by a [`ReplacementRule`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementEventKind {
    /// Putting counters onto a permanent.
    AddCounters,
    /// Creating one or more tokens.
    CreateTokens,
    /// Dealing damage to a target.
    DealDamage,
    /// Moving an object to a graveyard.
    MoveToGraveyard,
}

/// Transformation performed by a [`ReplacementRule`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementKind {
    /// Doubles incoming counter quantity (*Doubling Season*).
    DoubleCounters,
    /// Adds one extra counter (*Hardened Scales*).
    PlusOneCounter,
    /// Prevents all damage from a damage event.
    PreventAllDamage,
    /// Redirects a graveyard move to exile (*Rest in Peace*).
    ExileInsteadOfGraveyard,
    /// Redirects a graveyard move to the command zone (CR 903.9a).
    RedirectToCommandZone,
    /// Doubles created token count (*Doubling Season*).
    DoubleTokens,
}

/// Single replacement rule eligible to intercept matching events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacementRule {
    /// Unique identifier enforcing CR 614.5 single-application tracking.
    pub id: u64,
    /// Human-readable rule or permanent name.
    pub name: String,
    /// CR 614.15 priority tier.
    pub priority: ReplacementPriority,
    /// Event category intercepted by this rule.
    pub applies_to: ReplacementEventKind,
    /// Event transformation executed when applied.
    pub kind: ReplacementKind,
}

/// Event state flowing through the CR 614/616 replacement DAG.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementEvent {
    /// Placing `amount` counters.
    AddCounters {
        /// Number of counters to place.
        amount: u32,
    },
    /// Creating `count` tokens.
    CreateTokens {
        /// Number of tokens to create.
        count: u32,
    },
    /// Dealing `amount` damage.
    DealDamage {
        /// Damage quantity to deal.
        amount: u32,
    },
    /// Moving `object_id` to a graveyard.
    MoveToGraveyard {
        /// Object moving zones.
        object_id: ObjectId,
    },
    /// Object was redirected to exile instead of a graveyard.
    MoveToExile {
        /// Object moving zones.
        object_id: ObjectId,
    },
    /// Object was redirected to the command zone instead of a graveyard.
    MoveToCommandZone {
        /// Object moving zones.
        object_id: ObjectId,
    },
}

impl ReplacementEvent {
    /// Returns the matching [`ReplacementEventKind`], or `None` once redirected out of graveyard.
    #[must_use]
    pub const fn event_kind(&self) -> Option<ReplacementEventKind> {
        match self {
            Self::AddCounters { .. } => Some(ReplacementEventKind::AddCounters),
            Self::CreateTokens { .. } => Some(ReplacementEventKind::CreateTokens),
            Self::DealDamage { .. } => Some(ReplacementEventKind::DealDamage),
            Self::MoveToGraveyard { .. } => Some(ReplacementEventKind::MoveToGraveyard),
            Self::MoveToExile { .. } | Self::MoveToCommandZone { .. } => None,
        }
    }

    const fn magnitude(&self) -> u32 {
        match *self {
            Self::AddCounters { amount } | Self::DealDamage { amount } => amount,
            Self::CreateTokens { count } => count,
            Self::MoveToGraveyard { .. }
            | Self::MoveToExile { .. }
            | Self::MoveToCommandZone { .. } => 0,
        }
    }
}

/// Affected-player ordering strategy for simultaneous replacement effects (CR 616.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementChoiceOrder {
    /// Choose ordering that minimizes the resulting event quantity.
    MinimizeFirst,
    /// Choose ordering that maximizes the resulting event quantity.
    MaximizeFirst,
    /// Apply eligible rules strictly in ascending `rule.id` order.
    ByRuleId,
}

/// Final outcome emitted by [`resolve_replacement_chain`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacementOutcome {
    /// Transformed event after all applicable replacements finished.
    pub final_event: ReplacementEvent,
    /// IDs of rules applied in exact execution order.
    pub applied_rule_ids: Vec<u64>,
    /// `true` when CR 614.5 single-use deduplication blocked re-applying a rule ID.
    pub terminated_single_use: bool,
}

/// Resolves all applicable rules against `event` enforcing CR 614.5, CR 614.15, and CR 616.1.
#[must_use]
pub fn resolve_replacement_chain(
    event: ReplacementEvent,
    rules: &[ReplacementRule],
    choice_order: ReplacementChoiceOrder,
) -> ReplacementOutcome {
    let mut current = event;
    let mut used_rule_ids = BTreeSet::new();
    let mut applied_rule_ids = Vec::new();
    let mut terminated_single_use = false;

    loop {
        let mut eligible = Vec::new();
        for rule in rules {
            if !rule_applies_to(rule, current) {
                continue;
            }
            if used_rule_ids.contains(&rule.id) {
                terminated_single_use = true;
                continue;
            }
            eligible.push(rule);
        }

        if eligible.is_empty() {
            break;
        }

        let has_self = eligible
            .iter()
            .any(|rule| rule.priority == ReplacementPriority::SelfReplacement);
        if has_self {
            eligible.retain(|rule| rule.priority == ReplacementPriority::SelfReplacement);
        }

        let chosen = select_next_rule(current, &eligible, choice_order);
        let _ = used_rule_ids.insert(chosen.id);
        current = apply_rule(chosen.kind, current);
        applied_rule_ids.push(chosen.id);
    }

    ReplacementOutcome {
        final_event: current,
        applied_rule_ids,
        terminated_single_use,
    }
}

fn rule_applies_to(rule: &ReplacementRule, event: ReplacementEvent) -> bool {
    let Some(event_kind) = event.event_kind() else {
        return false;
    };
    if rule.applies_to != event_kind {
        return false;
    }

    match (rule.kind, event) {
        (
            ReplacementKind::DoubleCounters | ReplacementKind::PlusOneCounter,
            ReplacementEvent::AddCounters { amount },
        ) => amount > 0,
        (ReplacementKind::DoubleTokens, ReplacementEvent::CreateTokens { count }) => count > 0,
        (ReplacementKind::PreventAllDamage, ReplacementEvent::DealDamage { amount }) => amount > 0,
        (
            ReplacementKind::ExileInsteadOfGraveyard | ReplacementKind::RedirectToCommandZone,
            ReplacementEvent::MoveToGraveyard { .. },
        ) => true,
        _ => false,
    }
}

fn apply_rule(kind: ReplacementKind, event: ReplacementEvent) -> ReplacementEvent {
    match (kind, event) {
        (ReplacementKind::DoubleCounters, ReplacementEvent::AddCounters { amount }) => {
            ReplacementEvent::AddCounters {
                amount: amount.saturating_mul(2),
            }
        }
        (ReplacementKind::PlusOneCounter, ReplacementEvent::AddCounters { amount }) => {
            ReplacementEvent::AddCounters {
                amount: amount.saturating_add(1),
            }
        }
        (ReplacementKind::DoubleTokens, ReplacementEvent::CreateTokens { count }) => {
            ReplacementEvent::CreateTokens {
                count: count.saturating_mul(2),
            }
        }
        (ReplacementKind::PreventAllDamage, ReplacementEvent::DealDamage { .. }) => {
            ReplacementEvent::DealDamage { amount: 0 }
        }
        (
            ReplacementKind::ExileInsteadOfGraveyard,
            ReplacementEvent::MoveToGraveyard { object_id },
        ) => ReplacementEvent::MoveToExile { object_id },
        (
            ReplacementKind::RedirectToCommandZone,
            ReplacementEvent::MoveToGraveyard { object_id },
        ) => ReplacementEvent::MoveToCommandZone { object_id },
        _ => event,
    }
}

/// Maximum simultaneous applicable rules solved via exact bounded memoized search.
///
/// Above this threshold, selection falls back deterministically to single-step lookahead
/// so pathological rule stacks remain bounded in time and memory.
const EXACT_SEARCH_RULE_LIMIT: usize = 8;

fn select_next_rule<'a>(
    current: ReplacementEvent,
    eligible: &[&'a ReplacementRule],
    choice_order: ReplacementChoiceOrder,
) -> &'a ReplacementRule {
    match choice_order {
        ReplacementChoiceOrder::ByRuleId => eligible
            .iter()
            .min_by_key(|rule| rule.id)
            .expect("eligible is non-empty"),
        ReplacementChoiceOrder::MinimizeFirst | ReplacementChoiceOrder::MaximizeFirst => {
            if eligible.len() <= EXACT_SEARCH_RULE_LIMIT {
                select_exact_optimal_rule(current, eligible, choice_order)
            } else {
                select_greedy_lookahead_rule(current, eligible, choice_order)
            }
        }
    }
}

fn select_exact_optimal_rule<'a>(
    current: ReplacementEvent,
    eligible: &[&'a ReplacementRule],
    choice_order: ReplacementChoiceOrder,
) -> &'a ReplacementRule {
    let maximize = choice_order == ReplacementChoiceOrder::MaximizeFirst;
    let all_mask: u16 = (1u16 << eligible.len()) - 1;
    let mut memo: HashMap<(u16, ReplacementEvent), u32> = HashMap::new();

    let mut best_idx = 0usize;
    let mut best_key = (0u32, u8::MAX, u64::MAX, usize::MAX);
    let mut has_best = false;

    for (idx, rule) in eligible.iter().enumerate() {
        let next_event = apply_rule(rule.kind, current);
        let next_mask = clear_matching_rule_id(all_mask, eligible, rule.id);
        let opt_mag =
            search_optimal_magnitude(next_event, eligible, next_mask, maximize, &mut memo);
        let tie_rank = if maximize {
            maximize_tie_rank(rule.kind)
        } else {
            minimize_tie_rank(rule.kind)
        };
        let key = (opt_mag, tie_rank, rule.id, idx);

        let is_better = if !has_best {
            true
        } else if maximize {
            opt_mag > best_key.0
                || (opt_mag == best_key.0
                    && (tie_rank, rule.id, idx) < (best_key.1, best_key.2, best_key.3))
        } else {
            opt_mag < best_key.0
                || (opt_mag == best_key.0
                    && (tie_rank, rule.id, idx) < (best_key.1, best_key.2, best_key.3))
        };

        if is_better {
            has_best = true;
            best_key = key;
            best_idx = idx;
        }
    }

    eligible[best_idx]
}

fn search_optimal_magnitude(
    current: ReplacementEvent,
    eligible: &[&ReplacementRule],
    remaining_mask: u16,
    maximize: bool,
    memo: &mut HashMap<(u16, ReplacementEvent), u32>,
) -> u32 {
    if remaining_mask == 0 {
        return current.magnitude();
    }
    if let Some(&cached) = memo.get(&(remaining_mask, current)) {
        return cached;
    }

    let mut best: Option<u32> = None;
    let mut bits = remaining_mask;
    while bits != 0 {
        let idx = bits.trailing_zeros() as usize;
        bits &= bits - 1;

        let rule = eligible[idx];
        if !rule_applies_to(rule, current) {
            continue;
        }

        let next_event = apply_rule(rule.kind, current);
        let next_mask = clear_matching_rule_id(remaining_mask, eligible, rule.id);
        let candidate = search_optimal_magnitude(next_event, eligible, next_mask, maximize, memo);
        best = Some(match best {
            None => candidate,
            Some(prev) if maximize => prev.max(candidate),
            Some(prev) => prev.min(candidate),
        });
    }

    let result = best.unwrap_or_else(|| current.magnitude());
    let _ = memo.insert((remaining_mask, current), result);
    result
}

/// Clears every bit whose rule shares `rule_id`, enforcing CR 614.5 single-use inside search.
fn clear_matching_rule_id(mut mask: u16, eligible: &[&ReplacementRule], rule_id: u64) -> u16 {
    for (idx, rule) in eligible.iter().enumerate() {
        if rule.id == rule_id {
            mask &= !(1u16 << idx);
        }
    }
    mask
}

fn select_greedy_lookahead_rule<'a>(
    current: ReplacementEvent,
    eligible: &[&'a ReplacementRule],
    choice_order: ReplacementChoiceOrder,
) -> &'a ReplacementRule {
    match choice_order {
        ReplacementChoiceOrder::ByRuleId => eligible
            .iter()
            .min_by_key(|rule| rule.id)
            .expect("eligible is non-empty"),
        ReplacementChoiceOrder::MinimizeFirst => eligible
            .iter()
            .min_by_key(|rule| {
                let next_mag = apply_rule(rule.kind, current).magnitude();
                let tie_rank = minimize_tie_rank(rule.kind);
                (next_mag, tie_rank, rule.id)
            })
            .expect("eligible is non-empty"),
        ReplacementChoiceOrder::MaximizeFirst => eligible
            .iter()
            .min_by_key(|rule| {
                let next_mag = apply_rule(rule.kind, current).magnitude();
                let tie_rank = maximize_tie_rank(rule.kind);
                (std::cmp::Reverse(next_mag), tie_rank, rule.id)
            })
            .expect("eligible is non-empty"),
    }
}

/// Prefer multiplicative rules before additive ones when minimizing a chain.
///
/// For `+1` and `*2`, `(a * 2) + 1 = 2a + 1 < (a + 1) * 2 = 2a + 2`.
const fn minimize_tie_rank(kind: ReplacementKind) -> u8 {
    match kind {
        ReplacementKind::PreventAllDamage => 0,
        ReplacementKind::DoubleCounters | ReplacementKind::DoubleTokens => 1,
        ReplacementKind::PlusOneCounter => 2,
        ReplacementKind::RedirectToCommandZone => 3,
        ReplacementKind::ExileInsteadOfGraveyard => 4,
    }
}

/// Prefer additive rules before multiplicative ones when maximizing a chain.
///
/// For `+1` and `*2`, `(a + 1) * 2 = 2a + 2 > (a * 2) + 1 = 2a + 1`.
const fn maximize_tie_rank(kind: ReplacementKind) -> u8 {
    match kind {
        ReplacementKind::PlusOneCounter => 0,
        ReplacementKind::DoubleCounters | ReplacementKind::DoubleTokens => 1,
        ReplacementKind::PreventAllDamage => 2,
        ReplacementKind::ExileInsteadOfGraveyard => 3,
        ReplacementKind::RedirectToCommandZone => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(
        id: u64,
        name: &str,
        priority: ReplacementPriority,
        kind: ReplacementKind,
    ) -> ReplacementRule {
        ReplacementRule {
            id,
            name: name.to_owned(),
            priority,
            applies_to: ReplacementEventKind::AddCounters,
            kind,
        }
    }

    #[test]
    fn exact_solver_finds_global_optima_for_doubling_season_and_hardened_scales() {
        let rules = vec![
            rule(
                1,
                "Doubling Season",
                ReplacementPriority::General,
                ReplacementKind::DoubleCounters,
            ),
            rule(
                2,
                "Hardened Scales",
                ReplacementPriority::General,
                ReplacementKind::PlusOneCounter,
            ),
        ];

        // amount = 3: (3 + 1) * 2 = 8 vs (3 * 2) + 1 = 7
        let max_3 = resolve_replacement_chain(
            ReplacementEvent::AddCounters { amount: 3 },
            &rules,
            ReplacementChoiceOrder::MaximizeFirst,
        );
        assert_eq!(
            max_3.final_event,
            ReplacementEvent::AddCounters { amount: 8 }
        );
        assert_eq!(max_3.applied_rule_ids, vec![2, 1]);

        let min_3 = resolve_replacement_chain(
            ReplacementEvent::AddCounters { amount: 3 },
            &rules,
            ReplacementChoiceOrder::MinimizeFirst,
        );
        assert_eq!(
            min_3.final_event,
            ReplacementEvent::AddCounters { amount: 7 }
        );
        assert_eq!(min_3.applied_rule_ids, vec![1, 2]);

        // amount = 1: (1 + 1) * 2 = 4 vs (1 * 2) + 1 = 3
        let max_1 = resolve_replacement_chain(
            ReplacementEvent::AddCounters { amount: 1 },
            &rules,
            ReplacementChoiceOrder::MaximizeFirst,
        );
        assert_eq!(
            max_1.final_event,
            ReplacementEvent::AddCounters { amount: 4 }
        );
        assert_eq!(max_1.applied_rule_ids, vec![2, 1]);

        let min_1 = resolve_replacement_chain(
            ReplacementEvent::AddCounters { amount: 1 },
            &rules,
            ReplacementChoiceOrder::MinimizeFirst,
        );
        assert_eq!(
            min_1.final_event,
            ReplacementEvent::AddCounters { amount: 3 }
        );
        assert_eq!(min_1.applied_rule_ids, vec![1, 2]);
    }

    #[test]
    fn exact_solver_optimizes_four_rule_mixed_chain() {
        let rules = vec![
            rule(
                1,
                "DS1",
                ReplacementPriority::General,
                ReplacementKind::DoubleCounters,
            ),
            rule(
                2,
                "DS2",
                ReplacementPriority::General,
                ReplacementKind::DoubleCounters,
            ),
            rule(
                3,
                "HS1",
                ReplacementPriority::General,
                ReplacementKind::PlusOneCounter,
            ),
            rule(
                4,
                "HS2",
                ReplacementPriority::General,
                ReplacementKind::PlusOneCounter,
            ),
        ];
        // Global max: ((3 + 1 + 1) * 2) * 2 = 20
        let max_out = resolve_replacement_chain(
            ReplacementEvent::AddCounters { amount: 3 },
            &rules,
            ReplacementChoiceOrder::MaximizeFirst,
        );
        assert_eq!(
            max_out.final_event,
            ReplacementEvent::AddCounters { amount: 20 }
        );

        // Global min: ((3 * 2) * 2) + 1 + 1 = 14
        let min_out = resolve_replacement_chain(
            ReplacementEvent::AddCounters { amount: 3 },
            &rules,
            ReplacementChoiceOrder::MinimizeFirst,
        );
        assert_eq!(
            min_out.final_event,
            ReplacementEvent::AddCounters { amount: 14 }
        );
    }

    #[test]
    fn exact_solver_respects_self_replacement_and_duplicate_ids() {
        let rules = vec![
            rule(
                1,
                "DS",
                ReplacementPriority::General,
                ReplacementKind::DoubleCounters,
            ),
            rule(
                2,
                "HS",
                ReplacementPriority::General,
                ReplacementKind::PlusOneCounter,
            ),
            rule(
                99,
                "Self +1",
                ReplacementPriority::SelfReplacement,
                ReplacementKind::PlusOneCounter,
            ),
            rule(
                2,
                "HS dup",
                ReplacementPriority::General,
                ReplacementKind::DoubleCounters,
            ),
        ];
        // Self (99) runs first: 3 -> 4; then exact search sees id=1 (*2), id=2 (+1), id=2 (*2).
        // Best pick preserving CR 614.5 single-use per id: id=2 (+1) or id=2 (*2) then id=1 (*2) -> 4*2*2=16!
        // Because id=2 has two entries, picking id=2 (+1) clears the other id=2 (*2), giving (4+1)*2=10;
        // picking id=1 (*2) first gives 8, then id=2 (+1) gives 9 (Wait: both id=2 are distinct kinds,
        // and outer loop picks the first eligible rule matching the chosen id=2!).
        let out = resolve_replacement_chain(
            ReplacementEvent::AddCounters { amount: 3 },
            &rules,
            ReplacementChoiceOrder::MinimizeFirst,
        );
        assert_eq!(out.applied_rule_ids[0], 99);
        assert!(out.terminated_single_use);
        assert_eq!(out.applied_rule_ids.len(), 3);
    }

    #[test]
    fn fallback_handles_more_than_exact_limit_deterministically() {
        let mut rules = Vec::new();
        for i in 1..=10_u64 {
            let kind = if i % 2 == 0 {
                ReplacementKind::DoubleCounters
            } else {
                ReplacementKind::PlusOneCounter
            };
            rules.push(rule(
                i,
                &format!("R{i}"),
                ReplacementPriority::General,
                kind,
            ));
        }
        let a = resolve_replacement_chain(
            ReplacementEvent::AddCounters { amount: 2 },
            &rules,
            ReplacementChoiceOrder::MaximizeFirst,
        );
        let b = resolve_replacement_chain(
            ReplacementEvent::AddCounters { amount: 2 },
            &rules,
            ReplacementChoiceOrder::MaximizeFirst,
        );
        assert_eq!(a, b);
        assert_eq!(a.applied_rule_ids.len(), 10);
    }
}
