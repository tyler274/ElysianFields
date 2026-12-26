//! Typed error surface for `ef-oracle-rule-compiler`.

use ef_mtg_cr::CrError;
use thiserror::Error;

/// Errors emitted while validating inputs, tokenizing Oracle text, or serializing reports.
#[derive(Debug, Error)]
pub enum OracleCompilerError {
    /// Card input carried an empty or whitespace-only name.
    #[error("card name must not be empty")]
    EmptyCardName,
    /// A Comprehensive Rules citation string failed `RuleNumber` parsing.
    #[error("invalid Comprehensive Rules citation `{citation}`: {source}")]
    InvalidCrCitation {
        /// Original citation text.
        citation: String,
        /// Underlying `ef-mtg-cr` parse error.
        #[source]
        source: CrError,
    },
    /// Strict tokenizer encountered an unclosed `{` mana or symbol brace.
    #[error("unclosed symbol brace in `{clause}` at byte offset {offset}")]
    MalformedSymbolBrace {
        /// Offending clause line.
        clause: String,
        /// Byte offset of the unclosed `{`.
        offset: usize,
    },
    /// Strict tokenizer encountered an unexpected closing `}` brace.
    #[error("unexpected closing brace in `{clause}` at byte offset {offset}")]
    UnexpectedClosingBrace {
        /// Offending clause line.
        clause: String,
        /// Byte offset of the stray `}`.
        offset: usize,
    },
    /// Modal header declared without any selectable mode lines.
    #[error("modal header `{header}` declared with no option clauses")]
    EmptyModalOptions {
        /// Modal header text.
        header: String,
    },
    /// JSON serialization or deserialization failure.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}
