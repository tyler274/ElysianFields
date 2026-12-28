//! Structured, UTF-8-safe syntax and serialization errors.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Byte span inside the original query string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuerySpan {
    pub start: usize,
    pub end: usize,
}

impl QuerySpan {
    /// Creates a new byte span.
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }
}

/// Structured error kinds returned by the lexer and parser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QuerySyntaxErrorKind {
    #[error("unterminated quoted string")]
    UnterminatedQuote,
    #[error("invalid escape sequence `\\{ch}`")]
    InvalidEscape { ch: char },
    #[error("unexpected closing parenthesis `)`")]
    UnexpectedCloseParen,
    #[error("unclosed opening parenthesis `(`")]
    UnclosedOpenParen,
    #[error("missing operand after `{operator}`")]
    MissingOperand { operator: String },
    #[error("missing value after predicate `{predicate}`")]
    MissingPredicateValue { predicate: String },
    #[error("invalid comparison operator `{operator}` for predicate `{predicate}`")]
    InvalidOperator { predicate: String, operator: String },
    #[error("invalid color value `{value}`")]
    InvalidColorValue { value: String },
    #[error("invalid integer value `{value}` for predicate `{predicate}`")]
    InvalidIntegerValue { predicate: String, value: String },
    #[error("invalid rarity value `{value}`")]
    InvalidRarityValue { value: String },
    #[error("unknown `is:` flag `{value}`")]
    UnknownIsFlag { value: String },
    #[error("unknown predicate `{predicate}`")]
    UnknownPredicate { predicate: String },
    #[error("unexpected token `{token}`")]
    UnexpectedToken { token: String },
}

/// Structured query syntax error with exact UTF-8 byte span and human-readable message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
#[error("syntax error at {start}..{end}: {kind}", start = span.start, end = span.end)]
pub struct QuerySyntaxError {
    pub kind: QuerySyntaxErrorKind,
    pub span: QuerySpan,
    pub snippet: String,
}

impl QuerySyntaxError {
    /// Constructs a syntax error with a safe UTF-8 snippet slice around `span`.
    #[must_use]
    pub fn new(kind: QuerySyntaxErrorKind, span: QuerySpan, input: &str) -> Self {
        let snippet = safe_snippet(input, span);
        Self {
            kind,
            span,
            snippet,
        }
    }
}

/// Top-level error type for snapshot serialization / deserialization.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SearchEngineError {
    #[error("{0}")]
    Syntax(#[from] QuerySyntaxError),
    #[error("json error: {0}")]
    Json(String),
}

/// Extracts a valid UTF-8 slice of `input` clamped to char boundaries.
#[must_use]
pub fn safe_snippet(input: &str, span: QuerySpan) -> String {
    if input.is_empty() {
        return String::new();
    }
    let len = input.len();
    let mut start = span.start.min(len);
    let mut end = span.end.min(len).max(start);

    while start > 0 && !input.is_char_boundary(start) {
        start -= 1;
    }
    while end < len && !input.is_char_boundary(end) {
        end += 1;
    }

    if start == end {
        if let Some(ch) = input[start..].chars().next() {
            return ef_core::spoiler_norm::strip_control_and_invisible(&ch.to_string());
        }
        return String::new();
    }
    ef_core::spoiler_norm::strip_control_and_invisible(&input[start..end])
}
