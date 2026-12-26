//! Deterministic, `wasm32`-clean Scryfall-syntax card search, AST parser, sorting,
//! and single-pass facet histogram engine.

#![forbid(unsafe_code)]

pub mod digest;
pub mod engine;
pub mod error;
pub mod eval;
pub mod facets;
pub mod lexer;
pub mod parser;
pub mod showcase;
pub mod types;

pub use digest::{fnv1a_64, json_digest};
pub use engine::{SearchResult, SearchSnapshot, compare_cards, search_cards, search_with_ast};
pub use error::{
    QuerySpan, QuerySyntaxError, QuerySyntaxErrorKind, SearchEngineError, safe_snippet,
};
pub use eval::matches_ast;
pub use facets::{ColorFacets, FacetCounts, RarityFacets, TypeFacets};
pub use lexer::{Token, TokenKind, tokenize};
pub use parser::parse_query;
pub use showcase::{
    CardSearchShowcase, sample_catalog, showcase_card_search_filter,
    showcase_card_search_filter_json,
};
pub use types::{
    CardLayout, CardType, ColorSet, ColorTarget, CompareOp, IsFlag, QueryAst, QueryPredicate,
    Rarity, SearchCard, SortOrder,
};
