//! Prioritized outlier worklist grouping unresolved/exotic clauses by family and complexity.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_card_factory::{OutlierPriority, OutlierTask};
use serde::{Deserialize, Serialize};

const MAX_SAMPLE_CARDS_PER_GROUP: usize = 5;

/// Relative engineering complexity bucket for an outlier worklist group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutlierComplexity {
    /// Minor edge case or single supplementary keyword/action.
    Low,
    /// Multi-clause interaction or secondary layout modifier.
    Medium,
    /// Cross-system replacement DAG, layer dependency, or recursive subgame.
    High,
    /// Core engine primitive gap (game restart, turn control, missing core rule).
    Critical,
}

impl OutlierComplexity {
    /// Canonical snake_case identifier for this complexity tier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }

    const fn weight(self) -> u64 {
        match self {
            Self::Low => 1,
            Self::Medium => 2,
            Self::High => 4,
            Self::Critical => 8,
        }
    }
}

/// Aggregated outlier group suitable for swarm follow-up lane dispatch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutlierGroup {
    /// Stable grouping key (`"<priority>:<family>"`).
    pub group_key: String,
    /// Priority tier reused from [`ef_mtg_card_factory::OutlierPriority`].
    pub priority: OutlierPriority,
    /// Normalized mechanic/clause family name.
    pub family: String,
    /// Estimated implementation complexity.
    pub complexity: OutlierComplexity,
    /// Number of audited cards falling into this group.
    pub card_count: usize,
    /// Up to 5 deterministically ordered sample card names.
    pub sample_cards: Vec<String>,
    /// Representative outlier diagnostic text.
    pub sample_reason: String,
    /// Deduplicated, sorted Comprehensive Rules references.
    pub cr_refs: Vec<String>,
    /// Primary workspace crate recommended for resolving this group.
    pub suggested_crate: String,
    /// Deterministic descending priority score combining severity, complexity, and volume.
    pub rank_score: u64,
}

/// Bounded, deterministically ranked outlier worklist produced by a scale audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutlierWorklist {
    /// Total individual card outlier observations aggregated into this worklist.
    pub total_outlier_cards: usize,
    /// Total unique groups before cap truncation.
    pub total_groups_discovered: usize,
    /// `true` when `groups` was capped to `outlier_worklist_cap`.
    pub truncated: bool,
    /// Deterministically sorted prioritized groups.
    pub groups: Vec<OutlierGroup>,
}

#[derive(Debug)]
struct GroupAccumulator {
    priority: OutlierPriority,
    family: String,
    complexity: OutlierComplexity,
    card_count: usize,
    sample_cards: BTreeSet<String>,
    sample_reason: String,
    cr_refs: BTreeSet<String>,
    suggested_crate: String,
}

/// Incremental aggregator that groups outlier tasks without retaining all 28k cards in RAM.
#[derive(Debug, Default)]
pub struct OutlierAggregator {
    total_outlier_cards: usize,
    groups: BTreeMap<String, GroupAccumulator>,
}

impl OutlierAggregator {
    /// Creates an empty aggregator.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a single [`OutlierTask`] emitted by `ef_mtg_card_factory::prioritize_outliers`.
    pub fn record_task(&mut self, task: &OutlierTask) {
        self.record_raw(
            task.priority,
            &task.card_name,
            &task.missing_mechanics,
            &task.cr_refs,
            &task.suggested_crate,
        );
    }

    /// Records an outlier observation using a normalized template key.
    pub fn record_raw(
        &mut self,
        priority: OutlierPriority,
        card_name: &str,
        missing_mechanics: &[String],
        cr_refs: &[String],
        suggested_crate: &str,
    ) {
        self.total_outlier_cards = self.total_outlier_cards.saturating_add(1);
        let family = classify_family(priority, missing_mechanics, cr_refs);
        let complexity = classify_complexity(priority, missing_mechanics, cr_refs);
        let group_key = format!("{}:{family}", priority.as_str());
        let sample_reason = missing_mechanics
            .first()
            .cloned()
            .unwrap_or_else(|| "unspecified_outlier".to_owned());

        let entry = self
            .groups
            .entry(group_key)
            .or_insert_with(|| GroupAccumulator {
                priority,
                family,
                complexity,
                card_count: 0,
                sample_cards: BTreeSet::new(),
                sample_reason,
                cr_refs: BTreeSet::new(),
                suggested_crate: suggested_crate.to_owned(),
            });

        entry.card_count = entry.card_count.saturating_add(1);
        if complexity > entry.complexity {
            entry.complexity = complexity;
        }
        if entry.sample_cards.len() < MAX_SAMPLE_CARDS_PER_GROUP {
            let _ = entry.sample_cards.insert(card_name.to_owned());
        }
        for cr in cr_refs {
            let _ = entry.cr_refs.insert(cr.clone());
        }
    }

    /// Finalizes and ranks all groups deterministically, enforcing `cap` when non-zero.
    #[must_use]
    pub fn finalize(self, cap: usize) -> OutlierWorklist {
        let mut groups: Vec<OutlierGroup> = self
            .groups
            .into_iter()
            .map(|(group_key, acc)| {
                let rank_score = compute_rank_score(acc.priority, acc.complexity, acc.card_count);
                OutlierGroup {
                    group_key,
                    priority: acc.priority,
                    family: acc.family,
                    complexity: acc.complexity,
                    card_count: acc.card_count,
                    sample_cards: acc.sample_cards.into_iter().collect(),
                    sample_reason: acc.sample_reason,
                    cr_refs: acc.cr_refs.into_iter().collect(),
                    suggested_crate: acc.suggested_crate,
                    rank_score,
                }
            })
            .collect();

        groups.sort_by(|a, b| {
            (
                a.priority,
                Reverse(a.complexity),
                Reverse(a.card_count),
                a.group_key.as_str(),
            )
                .cmp(&(
                    b.priority,
                    Reverse(b.complexity),
                    Reverse(b.card_count),
                    b.group_key.as_str(),
                ))
        });

        let total_groups_discovered = groups.len();
        let truncated = cap > 0 && groups.len() > cap;
        if truncated {
            groups.truncate(cap);
        }

        OutlierWorklist {
            total_outlier_cards: self.total_outlier_cards,
            total_groups_discovered,
            truncated,
            groups,
        }
    }
}

fn classify_family(
    priority: OutlierPriority,
    missing_mechanics: &[String],
    cr_refs: &[String],
) -> String {
    let joined = missing_mechanics.join(" ").to_ascii_lowercase();
    if joined.contains("restart the game") || cr_refs.iter().any(|c| c.contains("726")) {
        "restart_game".to_owned()
    } else if joined.contains("subgame") || cr_refs.iter().any(|c| c.contains("727")) {
        "subgame_recursive".to_owned()
    } else if joined.contains("continuous_layer")
        || joined.contains("layer")
        || cr_refs.iter().any(|c| c.contains("613"))
    {
        "continuous_layer_dependency".to_owned()
    } else if joined.contains("replacement")
        || cr_refs
            .iter()
            .any(|c| c.contains("614") || c.contains("616"))
    {
        "replacement_dag".to_owned()
    } else if joined.contains("coin") || cr_refs.iter().any(|c| c.contains("705")) {
        "coin_flip_randomness".to_owned()
    } else if joined.contains("turn") || joined.contains("control target player") {
        "turn_control_primitive".to_owned()
    } else {
        match priority {
            OutlierPriority::P0RulesPrimitive => "core_rules_primitive".to_owned(),
            OutlierPriority::P1ReplacementOrLayer => "replacement_or_layer".to_owned(),
            OutlierPriority::P2SubgameOrRecursive => "subgame_or_recursive".to_owned(),
            OutlierPriority::P3FlavorOrEdgeCase => "edge_case_misc".to_owned(),
        }
    }
}

fn classify_complexity(
    priority: OutlierPriority,
    missing_mechanics: &[String],
    cr_refs: &[String],
) -> OutlierComplexity {
    match priority {
        OutlierPriority::P0RulesPrimitive => OutlierComplexity::Critical,
        OutlierPriority::P1ReplacementOrLayer | OutlierPriority::P2SubgameOrRecursive => {
            OutlierComplexity::High
        }
        OutlierPriority::P3FlavorOrEdgeCase => {
            if missing_mechanics.len() > 2 || cr_refs.len() > 3 {
                OutlierComplexity::Medium
            } else {
                OutlierComplexity::Low
            }
        }
    }
}

fn compute_rank_score(
    priority: OutlierPriority,
    complexity: OutlierComplexity,
    card_count: usize,
) -> u64 {
    let priority_boost = match priority {
        OutlierPriority::P0RulesPrimitive => 1_000_000_u64,
        OutlierPriority::P1ReplacementOrLayer => 500_000_u64,
        OutlierPriority::P2SubgameOrRecursive => 250_000_u64,
        OutlierPriority::P3FlavorOrEdgeCase => 50_000_u64,
    };
    priority_boost
        .saturating_add(complexity.weight().saturating_mul(10_000))
        .saturating_add(card_count as u64)
}
