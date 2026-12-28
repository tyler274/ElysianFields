//! MCP/CLI showcase summary helper for `ef-mechanic-explainer`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::explainer::MechanicExplainer;
use crate::interactions::all_interaction_tips;
use crate::rejections::all_rejection_codes;
use crate::types::{CardTooltipStack, ExplainDepth, MechanicCategory, RejectionExplanation};

/// Deterministic overview report suited for CLI inspection and MCP tools.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainerShowcase {
    pub total_mechanics: usize,
    pub category_counts: BTreeMap<String, usize>,
    pub interaction_tip_count: usize,
    pub rejection_code_count: usize,
    pub catalog_digest: u64,
    pub sample_card_stack: CardTooltipStack,
    pub sample_rejection: RejectionExplanation,
}

/// Generates a deterministic showcase report exercising catalog, tooltips,
/// interaction tips, and rejection coaching.
#[must_use]
pub fn showcase_mechanic_explainer() -> ExplainerShowcase {
    let explainer = MechanicExplainer::new();
    let mut category_counts = BTreeMap::new();
    for category in MechanicCategory::ALL {
        category_counts.insert(
            category.label().to_owned(),
            explainer.by_category(category).len(),
        );
    }

    let sample_card_stack = explainer.explain_card_keywords(
        "Astral Vanguard",
        &["First Strike", "Deathtouch", "Trample", "Indestructible"],
        "If an opponent's spell gives creatures -5/-5 or forces you to sacrifice, stay sharp.",
        ExplainDepth::Standard,
    );

    let sample_rejection = explainer.explain_rejection(
        crate::types::RejectionCode::Turn1BetrayalBlocked,
        Some("PVPVE Pod \u{2014} Turn 1"),
    );

    ExplainerShowcase {
        total_mechanics: explainer.entries().len(),
        category_counts,
        interaction_tip_count: all_interaction_tips().len(),
        rejection_code_count: all_rejection_codes().len(),
        catalog_digest: explainer.catalog_digest(),
        sample_card_stack,
        sample_rejection,
    }
}

/// Serializes [`showcase_mechanic_explainer`] to pretty JSON.
///
/// # Errors
/// Returns an error only if `serde_json` fails to format the payload.
pub fn showcase_mechanic_explainer_json() -> Result<String, crate::types::ExplainerError> {
    MechanicExplainer::to_json_pretty(&showcase_mechanic_explainer())
}
