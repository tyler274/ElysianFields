//! Core data structures for the offline mechanic explainer and glossary engine.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Verbosity level for hover tooltips and glossary entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExplainDepth {
    /// Plain-English 1-2 sentence explanation paired with a concrete example.
    Beginner,
    /// Crisp Arena-style reminder text suited for fast hover popovers.
    Standard,
    /// Exact Comprehensive Rules citation plus key edge cases.
    ComprehensiveRules,
}

impl ExplainDepth {
    /// All three supported depths in increasing detail order.
    pub const ALL: [Self; 3] = [Self::Beginner, Self::Standard, Self::ComprehensiveRules];

    /// Stable human-readable label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Beginner => "Beginner",
            Self::Standard => "Standard",
            Self::ComprehensiveRules => "Comprehensive Rules",
        }
    }
}

/// Top-level grouping used by the in-game glossary drawer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MechanicCategory {
    EvergreenCombat,
    CommanderCoreRules,
    NonEvergreenCommander,
    ElysianHsr,
}

impl MechanicCategory {
    /// Stable display label for UI section headers.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::EvergreenCombat => "Evergreen & Combat Keywords",
            Self::CommanderCoreRules => "Commander & Core Rules",
            Self::NonEvergreenCommander => "Popular Commander Mechanics",
            Self::ElysianHsr => "Elysian Fields / HSR Mechanics",
        }
    }

    /// All categories in canonical display order.
    pub const ALL: [Self; 4] = [
        Self::EvergreenCombat,
        Self::CommanderCoreRules,
        Self::NonEvergreenCommander,
        Self::ElysianHsr,
    ];
}

/// Single offline mechanic definition with three verbosity tiers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MechanicEntry {
    /// Stable canonical snake_case identifier (e.g. `"first_strike"`).
    pub id: String,
    /// Display name shown in tooltip headers and glossary lists.
    pub name: String,
    /// Category grouping for filtering and UI badges.
    pub category: MechanicCategory,
    /// Exact CR section citation (or game-mode rules section for HSR mechanics).
    pub cr_citation: String,
    /// Alternate names, abbreviations, and oracle phrases matched during lookup/scanning.
    pub aliases: Vec<String>,
    /// Plain-English explanation with a concrete example.
    pub beginner: String,
    /// Crisp Arena-style hover popover reminder text.
    pub standard: String,
    /// Comprehensive Rules citation and edge-case summary.
    pub comprehensive_rules: String,
    /// Related canonical mechanic IDs for cross-links.
    pub related_ids: Vec<String>,
}

impl MechanicEntry {
    /// Returns the explanation body matching the requested [`ExplainDepth`].
    #[must_use]
    pub fn text_for(&self, depth: ExplainDepth) -> &str {
        match depth {
            ExplainDepth::Beginner => &self.beginner,
            ExplainDepth::Standard => &self.standard,
            ExplainDepth::ComprehensiveRules => &self.comprehensive_rules,
        }
    }
}

/// Source describing why a tooltip appeared in a card's hover stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TooltipSource {
    ExplicitKeyword,
    OracleText,
}

/// Rendered tooltip card inside a layered hover stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoverTooltipCard {
    pub mechanic_id: String,
    pub title: String,
    pub category: MechanicCategory,
    pub depth: ExplainDepth,
    pub cr_citation: String,
    pub body: String,
    pub source: TooltipSource,
}

/// Classification of an automatic interaction tip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractionKind {
    Synergy,
    Counterplay,
    RulesEdgeCase,
}

/// Automatic synergy or rules interaction callout surfaced alongside tooltips.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractionTip {
    pub id: String,
    pub title: String,
    pub kind: InteractionKind,
    /// Canonical mechanic IDs required to trigger this tip.
    pub required_mechanics: Vec<String>,
    /// Optional oracle phrase triggers that also qualify the second side (e.g. `"-x/-x"`).
    pub oracle_triggers: Vec<String>,
    pub cr_citation: String,
    pub summary: String,
    pub example: String,
}

/// Input payload for generating a card hover tooltip stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardExplainRequest {
    pub card_name: String,
    pub keywords: Vec<String>,
    pub oracle_text: String,
    pub depth: ExplainDepth,
    /// Maximum number of tooltip cards returned; `None` uses the engine default.
    pub max_tooltips: Option<usize>,
}

/// Ordered, deduplicated, UI-capped hover tooltip stack for a single card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardTooltipStack {
    pub card_name: String,
    pub depth: ExplainDepth,
    pub tooltips: Vec<HoverTooltipCard>,
    /// Number of additional matched mechanics omitted due to `max_tooltips`.
    pub omitted_count: usize,
    pub interaction_tips: Vec<InteractionTip>,
    /// Deterministic FNV-1a digest of this rendered stack.
    pub digest: u64,
}

/// Rules rejections explained by the "Why Can't I Play This?" coach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RejectionCode {
    SorcerySpeedOnly,
    NotYourPriority,
    InsufficientMana,
    SummoningSickness,
    LandDropUsed,
    ColorIdentityViolation,
    BannedInFormat,
    DuplicateCopyViolation,
    InvalidTargetHexproof,
    WardCostUnpaid,
    MenaceNeedsTwoBlockers,
    CantBlockFlying,
    Rule0AdminRequired,
    Turn1BetrayalBlocked,
}

/// Plain-English rejection explanation with CR citation and next action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectionExplanation {
    pub code: RejectionCode,
    pub title: String,
    pub summary: String,
    pub cr_citation: String,
    pub actionable_next_step: String,
    pub related_mechanic_ids: Vec<String>,
}

/// Ranked glossary search match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    pub mechanic_id: String,
    pub name: String,
    pub category: MechanicCategory,
    pub cr_citation: String,
    pub score: u32,
    pub matched_field: String,
    pub snippet: String,
}

/// Error type for JSON serialization helpers.
#[derive(Debug, Error)]
pub enum ExplainerError {
    #[error("json serialization failed: {0}")]
    Json(#[from] serde_json::Error),
}

/// Deterministic 64-bit FNV-1a hash suitable for native and `wasm32` targets.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = OFFSET_BASIS;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}
