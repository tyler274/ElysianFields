//! The legend rule state-based action and player choice resolution (CR 704.5j).

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{ObjectId, PlayerId};
use serde::{Deserialize, Serialize};

use crate::error::MechanicError;

/// Comprehensive Rules citation for the legend rule.
pub const RULE_LEGEND_RULE: &str = "CR 704.5j";

/// Snapshot of a legendary permanent on the battlefield.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegendaryPermanent {
    /// Permanent object identifier.
    pub object_id: ObjectId,
    /// Player who controls the permanent.
    pub controller: PlayerId,
    /// Owner of the card/token.
    pub owner: PlayerId,
    /// Exact card name used for legend rule grouping (CR 704.5j).
    pub name: String,
}

/// A legend rule violation where one controller has two or more same-named legends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegendRuleViolation {
    /// Player who controls the duplicate legendary permanents.
    pub controller: PlayerId,
    /// Shared exact legendary permanent name.
    pub name: String,
    /// Ordered object identifiers of all conflicting permanents.
    pub permanents: Vec<ObjectId>,
}

/// Result of a player choosing which legendary permanent to keep (CR 704.5j).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegendRuleResolution {
    /// Controller who resolved the choice.
    pub controller: PlayerId,
    /// Shared exact legendary permanent name.
    pub name: String,
    /// Permanent remaining on the battlefield.
    pub kept: ObjectId,
    /// Non-chosen duplicates moved to their owners' graveyards.
    pub put_into_graveyard: Vec<ObjectId>,
    /// Rule citation (`CR 704.5j`).
    pub rule: String,
}

/// Detects legend rule violations grouped deterministically by `(controller, name)`.
///
/// Separate players controlling legendary permanents with the same name do not violate CR 704.5j.
#[must_use]
pub fn detect_legend_rule_violations(
    permanents: &[LegendaryPermanent],
) -> Vec<LegendRuleViolation> {
    let mut grouped: BTreeMap<(PlayerId, &str), Vec<ObjectId>> = BTreeMap::new();
    for permanent in permanents {
        grouped
            .entry((permanent.controller, permanent.name.as_str()))
            .or_default()
            .push(permanent.object_id);
    }

    grouped
        .into_iter()
        .filter(|(_, ids)| ids.len() >= 2)
        .map(|((controller, name), permanents)| LegendRuleViolation {
            controller,
            name: name.to_owned(),
            permanents,
        })
        .collect()
}

/// Resolves a legend rule violation by keeping `keep_id` and binning all other duplicates.
pub fn resolve_legend_rule_choice(
    violation: &LegendRuleViolation,
    keep_id: ObjectId,
) -> Result<LegendRuleResolution, MechanicError> {
    if violation.permanents.is_empty() {
        return Err(MechanicError::EmptyLegendRuleViolation {
            controller: violation.controller,
            name: violation.name.clone(),
        });
    }
    let mut seen = BTreeSet::new();
    for &id in &violation.permanents {
        if !seen.insert(id) {
            return Err(MechanicError::InvalidLegendRuleKeep {
                keep_id,
                controller: violation.controller,
                name: violation.name.clone(),
            });
        }
    }
    if !seen.contains(&keep_id) {
        return Err(MechanicError::InvalidLegendRuleKeep {
            keep_id,
            controller: violation.controller,
            name: violation.name.clone(),
        });
    }

    let put_into_graveyard = violation
        .permanents
        .iter()
        .copied()
        .filter(|&id| id != keep_id)
        .collect();

    Ok(LegendRuleResolution {
        controller: violation.controller,
        name: violation.name.clone(),
        kept: keep_id,
        put_into_graveyard,
        rule: RULE_LEGEND_RULE.to_owned(),
    })
}
