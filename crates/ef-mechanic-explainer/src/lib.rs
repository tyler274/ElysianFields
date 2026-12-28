//! Offline MTG and HSR mechanic explainer and contextual hover glossary engine.
//!
//! Pure-Rust, zero-network, `wasm32-unknown-unknown`-compatible engine providing:
//! - 104 structured [`MechanicEntry`] definitions spanning evergreen/combat keywords,
//!   Commander & core rules, popular non-evergreen Commander mechanics, and
//!   Elysian Fields / HSR mechanics.
//! - Three explanation verbosity levels via [`ExplainDepth`]:
//!   `Beginner`, `Standard`, and `ComprehensiveRules`.
//! - Layered, deduplicated, UI-capped card hover tooltip stacks ([`CardTooltipStack`])
//!   with automatic rules/synergy [`InteractionTip`] detection.
//! - Contextual "Why Can't I Play This?" rejection coaching ([`RejectionCode`] ->
//!   [`RejectionExplanation`]).
//! - Ranked offline glossary search ([`MechanicExplainer::search_mechanics`]) and
//!   MCP/CLI summary helper ([`showcase_mechanic_explainer`]).

#![forbid(unsafe_code)]

pub mod ascii_fallback;
pub mod catalog;
pub mod explainer;
pub mod interactions;
pub mod nested_commander_explainer;
pub mod rejections;
pub mod showcase;
pub mod tooltip_depth_and_cr_citation_bounds;
pub mod types;

pub use ascii_fallback::{
    AsciiInteractionTip, AsciiRejectionCoachSnapshot, AsciiTooltipCard, AsciiTooltipStackSnapshot,
    explain_rejection_coach_ascii, is_pure_ascii, sanitize_explainer_text_ascii,
    to_ascii_interaction_tip, to_ascii_rejection_coach, to_ascii_tooltip_card,
    to_ascii_tooltip_stack,
};
pub use catalog::{all_mechanics, mechanic_count};
pub use explainer::{DEFAULT_MAX_TOOLTIPS, MechanicExplainer};
pub use interactions::{all_interaction_tips, match_interaction_tips};
pub use nested_commander_explainer::{
    ExpandedExplainerEntry, ExplainerNodeId, MAX_NESTED_EXPLAINER_DEPTH, ManaFontRef,
    NUM_COMMANDER_EXPLAINER_NODES, NestedExplainerNode, NestedExplainerTree, expand_explainer_tree,
    is_dag_strictly_acyclic, lookup_rule_card, lookup_rule_card_by_index, lookup_rule_card_by_key,
};
pub use rejections::{all_rejection_codes, explain_rejection_code};
pub use showcase::{
    ExplainerShowcase, showcase_mechanic_explainer, showcase_mechanic_explainer_json,
};
pub use tooltip_depth_and_cr_citation_bounds::{
    CrRuleNumber, EXPLAINER_DEPTH_KANI_HARNESS_COUNT, ExpandedTooltipItem, ExpandedTooltipResult,
    MAX_CR_CITATION_CHARS, MAX_TOOLTIP_NODES_PER_STACK, MAX_TOOLTIP_RECURSION_DEPTH,
    MAX_TRUNCATED_SUMMARY_CHARS, TooltipBoundsError, TooltipGraphNode,
    effective_tooltip_depth_cap_pure, expand_tooltip_stack_bounded, format_cr_citation,
    is_valid_cr_rule_pure, is_valid_tooltip_depth_pure, truncate_ascii_bounded,
};
pub use types::{
    CardExplainRequest, CardTooltipStack, ExplainDepth, ExplainerError, HoverTooltipCard,
    InteractionKind, InteractionTip, MechanicCategory, MechanicEntry, RejectionCode,
    RejectionExplanation, SearchResult, fnv1a_64,
};
