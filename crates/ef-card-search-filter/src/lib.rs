//! Deterministic, `wasm32`-clean Scryfall-syntax card search, AST parser, sorting,
//! and single-pass facet histogram engine.

#![forbid(unsafe_code)]

pub mod arena_query_parser_and_filter_bounds;
pub mod commander_lapidary_facets;
pub mod digest;
pub mod engine;
pub mod error;
pub mod eval;
pub mod facets;
pub mod lexer;
pub mod parser;
pub mod query_bounds_and_ci_soundness;
pub mod showcase;
pub mod types;

pub use arena_query_parser_and_filter_bounds::{
    ArenaColorFilter, ArenaFilterResult, ArenaQuery, ArenaQueryClause, ArenaQueryError,
    MAX_ARENA_CLAUSE_VALUE_BYTES, MAX_ARENA_QUERY_CLAUSES, MAX_MANA_VALUE_FILTER,
    card_matches_arena_query, check_arena_query_caps_pure, check_ci_and_mv_pure,
    evaluate_arena_query, filter_cards_by_arena_query, is_valid_commander_subset_mask,
    parse_arena_query,
};
pub use commander_lapidary_facets::{
    CommanderFacetResult, CommanderLapidaryFacetQuery, FacetGemCutTier, FacetIntaglioTier,
    FacetLegalityStatus, FacetedCommanderCard, GemFacetFilter, MechanicTagChip,
    Rule0LegalityFilter, StarterProtectionFilter, color_identity_is_subset, matches_rule0_legality,
    search_commander_lapidary_facets,
};
pub use digest::{fnv1a_64, json_digest};
pub use engine::{SearchResult, SearchSnapshot, compare_cards, search_cards, search_with_ast};
pub use error::{
    QuerySpan, QuerySyntaxError, QuerySyntaxErrorKind, SearchEngineError, safe_snippet,
};
pub use eval::matches_ast;
pub use facets::{ColorFacets, FacetCounts, RarityFacets, TypeFacets};
pub use lexer::{Token, TokenKind, tokenize};
pub use parser::parse_query;
pub use query_bounds_and_ci_soundness::{
    MAX_QUERY_BYTES, MAX_QUERY_NESTING_DEPTH, MAX_QUERY_TOKENS, QueryBoundsError,
    QueryBoundsReport, WUBRG_MASK_ALL, card_matches_commander_ci_checked, check_query_limits_pure,
    compute_sorted_result_digest_hex, is_valid_ci_mask, parse_wubrg_ci_mask, validate_query_bounds,
};
pub use showcase::{
    CardSearchShowcase, sample_catalog, showcase_card_search_filter,
    showcase_card_search_filter_json,
};
pub use types::{
    CardLayout, CardType, ColorSet, ColorTarget, CompareOp, IsFlag, QueryAst, QueryPredicate,
    Rarity, SearchCard, SortOrder,
};
