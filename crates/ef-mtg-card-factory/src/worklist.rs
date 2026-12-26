//! Prioritized exotic outlier swarm worklist derived from a [`UniversalCardBatchReport`].

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::compiler::{
    CompiledCardSpec, CoverageTier, MechanicBindingKind, UniversalCardBatchReport,
};

/// Scheduling priority bucket for exotic outlier card implementation tasks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutlierPriority {
    /// Core rules engine primitive gaps (turn control, game restarts, stack/state primitives).
    P0RulesPrimitive,
    /// CR 614/616 replacement DAG or CR 613/613.8 continuous layer dependency work.
    P1ReplacementOrLayer,
    /// CR 727 recursive subgame orchestration work.
    P2SubgameOrRecursive,
    /// Flavor-heavy or supplementary edge-case mechanics (coin flips, wishes, accessories).
    P3FlavorOrEdgeCase,
}

impl OutlierPriority {
    /// Canonical snake_case identifier for this priority level.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::P0RulesPrimitive => "p0_rules_primitive",
            Self::P1ReplacementOrLayer => "p1_replacement_or_layer",
            Self::P2SubgameOrRecursive => "p2_subgame_or_recursive",
            Self::P3FlavorOrEdgeCase => "p3_flavor_or_edge_case",
        }
    }
}

/// Deterministic outlier follow-up task emitted for one non-fully-executable card spec.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutlierTask {
    /// Card display name requiring outlier completion.
    pub card_name: String,
    /// Priority tier driving swarm scheduling order.
    pub priority: OutlierPriority,
    /// Mechanic labels or missing-clause descriptions needed to complete the card.
    pub missing_mechanics: Vec<String>,
    /// Deduplicated, sorted Comprehensive Rules citations supporting this task.
    pub cr_refs: Vec<String>,
    /// Primary workspace crate recommended for implementing this task.
    pub suggested_crate: String,
}

/// Extracts and deterministically sorts all outlier tasks from `report`
/// by `(priority, card_name)`.
#[must_use]
pub fn prioritize_outliers(report: &UniversalCardBatchReport) -> Vec<OutlierTask> {
    let mut tasks: Vec<OutlierTask> = report
        .specs
        .iter()
        .filter(|spec| {
            spec.coverage_tier != CoverageTier::FullExecutable || spec.outlier_reason.is_some()
        })
        .map(build_outlier_task)
        .collect();

    tasks.sort_by(|a, b| {
        (a.priority, a.card_name.as_str()).cmp(&(b.priority, b.card_name.as_str()))
    });
    tasks
}

fn build_outlier_task(spec: &CompiledCardSpec) -> OutlierTask {
    let priority = classify_priority(spec);
    let suggested_crate = pick_suggested_crate(priority, spec);
    let mut missing: BTreeSet<String> = BTreeSet::new();

    if let Some(reason) = &spec.outlier_reason {
        missing.insert(reason.clone());
    }
    for binding in &spec.bindings {
        if matches!(
            binding,
            MechanicBindingKind::Subgame
                | MechanicBindingKind::ReplacementEffect
                | MechanicBindingKind::ContinuousLayer
        ) {
            missing.insert(binding.as_str().to_owned());
        }
    }
    if missing.is_empty() {
        missing.insert("unspecified_outlier_rule".to_owned());
    }

    let mut cr_refs: BTreeSet<String> = spec.cr_citations.iter().cloned().collect();
    if cr_refs.is_empty() {
        match priority {
            OutlierPriority::P0RulesPrimitive => {
                cr_refs.insert("CR 700".to_owned());
            }
            OutlierPriority::P1ReplacementOrLayer => {
                cr_refs.insert("CR 613".to_owned());
                cr_refs.insert("CR 614".to_owned());
            }
            OutlierPriority::P2SubgameOrRecursive => {
                cr_refs.insert("CR 727".to_owned());
            }
            OutlierPriority::P3FlavorOrEdgeCase => {
                cr_refs.insert("CR 705".to_owned());
            }
        }
    }

    OutlierTask {
        card_name: spec.card_name.clone(),
        priority,
        missing_mechanics: missing.into_iter().collect(),
        cr_refs: cr_refs.into_iter().collect(),
        suggested_crate,
    }
}

fn classify_priority(spec: &CompiledCardSpec) -> OutlierPriority {
    let reason_lower = spec
        .outlier_reason
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let has_subgame = spec.bindings.contains(&MechanicBindingKind::Subgame)
        || spec.cr_citations.iter().any(|c| c.contains("727"))
        || reason_lower.contains("subgame")
        || reason_lower.contains("recursive");
    let has_replacement_or_layer = spec
        .bindings
        .contains(&MechanicBindingKind::ReplacementEffect)
        || spec
            .bindings
            .contains(&MechanicBindingKind::ContinuousLayer)
        || spec
            .cr_citations
            .iter()
            .any(|c| c.contains("613") || c.contains("614") || c.contains("616"))
        || reason_lower.contains("replacement")
        || reason_lower.contains("layer");
    let has_p0_keyword = reason_lower.contains("rules primitive")
        || reason_lower.contains("restart the game")
        || reason_lower.contains("turn decisions")
        || reason_lower.contains("ending the turn")
        || reason_lower.contains("control target player");

    if has_p0_keyword
        || (spec.coverage_tier == CoverageTier::OutlierStubOnly
            && !has_subgame
            && !has_replacement_or_layer)
    {
        OutlierPriority::P0RulesPrimitive
    } else if has_replacement_or_layer {
        OutlierPriority::P1ReplacementOrLayer
    } else if has_subgame {
        OutlierPriority::P2SubgameOrRecursive
    } else {
        OutlierPriority::P3FlavorOrEdgeCase
    }
}

fn pick_suggested_crate(priority: OutlierPriority, spec: &CompiledCardSpec) -> String {
    match priority {
        OutlierPriority::P0RulesPrimitive => "ef-mtg-rules".to_owned(),
        OutlierPriority::P1ReplacementOrLayer | OutlierPriority::P2SubgameOrRecursive => {
            "ef-mtg-subgames".to_owned()
        }
        OutlierPriority::P3FlavorOrEdgeCase => spec.bindings.first().map_or_else(
            || "ef-mtg-card-factory".to_owned(),
            |b| b.suggested_crate().to_owned(),
        ),
    }
}
