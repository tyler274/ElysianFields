//! Offline MTG and HSR mechanic explainer and contextual hover glossary engine.
//!
//! Pure-Rust, zero-network, `wasm32-unknown-unknown`-compatible engine providing:
//! - 99 structured [`MechanicEntry`] definitions spanning evergreen/combat keywords,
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

pub mod catalog;
pub mod explainer;
pub mod interactions;
pub mod rejections;
pub mod showcase;
pub mod types;

pub use catalog::{all_mechanics, mechanic_count};
pub use explainer::{DEFAULT_MAX_TOOLTIPS, MechanicExplainer};
pub use interactions::{all_interaction_tips, match_interaction_tips};
pub use rejections::{all_rejection_codes, explain_rejection_code};
pub use showcase::{
    ExplainerShowcase, showcase_mechanic_explainer, showcase_mechanic_explainer_json,
};
pub use types::{
    CardExplainRequest, CardTooltipStack, ExplainDepth, ExplainerError, HoverTooltipCard,
    InteractionKind, InteractionTip, MechanicCategory, MechanicEntry, RejectionCode,
    RejectionExplanation, SearchResult, fnv1a_64,
};
