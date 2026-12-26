//! Built-in MTG format rulesets, banlists, restricted lists, Commander color identity,
//! and Lobby Admin Rule-0 override validator.

#![forbid(unsafe_code)]

pub mod catalog;
pub mod formats;
pub mod overrides;
pub mod showcase;
pub mod validator;

pub use catalog::{
    ascii_safe_display_text, default_extended_catalog, hybrid_pairs_for_card,
    matches_color_identity,
};
pub use formats::{
    ColorIdentityPolicy, CommanderMode, CommanderPolicy, DeckSizePolicy, FormatId, FormatRuleset,
    PlanarFlavor, RarityRestriction, all_builtin_rulesets, builtin_ruleset, normalize_card_name,
};
pub use overrides::{
    EffectiveRuleset, LobbyRulesetOverride, Rule0DiffEntry, Rule0DiffKind, RulesetError,
    apply_ruleset_override, compute_ruleset_hash,
};
pub use showcase::{
    FormatRulesetEngineShowcase, FormatSummaryRow, ShowcaseRule0Checks,
    run_format_ruleset_engine_showcase, run_format_ruleset_engine_showcase_json,
};
pub use validator::{
    CardIssue, CardLegalityCheck, CardLegalityEntry, CardLegalityStatus, CardRule0Badge, DeckIssue,
    DetailedLegalityReport, is_card_legal_in_ruleset, validate_deck_against_ruleset,
};
