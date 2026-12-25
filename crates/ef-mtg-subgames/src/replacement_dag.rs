//! CR 614 / CR 616 multi-replacement DAG solver.
//!
//! Guarantees:
//! - CR 614.5: each replacement rule applies at most once per event (no infinite loops).
//! - CR 614.15: self-replacement effects run strictly before general replacement effects.
//! - CR 616.1: affected-player ordering lets the player maximize, minimize, or follow
//!   deterministic rule ID order (for example, *Doubling Season* + *Hardened Scales*
//!   producing either `(1 + 1) * 2 = 4` or `(1 * 2) + 1 = 3`).

use std::collections::BTreeSet;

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
