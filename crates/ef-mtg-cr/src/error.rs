//! Typed error definitions for Comprehensive Rules parsing and identifier lookup.

use thiserror::Error;

/// Errors produced when parsing a rule number or Comprehensive Rules document.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CrError {
    /// The input document was empty or contained only whitespace.
    #[error("comprehensive rules input is empty")]
    EmptyInput,

    /// No `"These rules are effective as of <date>."` header line was found.
    #[error("missing effective date header in comprehensive rules input")]
    MissingEffectiveDate,

    /// A rule number string could not be parsed into a typed `RuleNumber`.
    #[error("invalid rule number `{input}`: {reason}")]
    InvalidRuleNumber {
        /// Original rule number token.
        input: String,
        /// Human-readable reason parsing failed.
        reason: &'static str,
    },

    /// A numeric component of a rule number overflowed `u16`.
    #[error("rule number `{input}` component out of range: {source}")]
    RuleNumberOverflow {
        /// Original rule number token.
        input: String,
        /// Underlying integer parsing error.
        #[source]
        source: std::num::ParseIntError,
    },

    /// A duplicate rule number appeared inside the rules body.
    #[error("duplicate rule number `{rule}` at line {line}")]
    DuplicateRule {
        /// Duplicate rule identifier.
        rule: String,
        /// 1-based line number in the normalized input.
        line: usize,
    },

    /// A duplicate extended (multi-letter) rule appeared inside the rules body.
    #[error("duplicate extended rule `{code}` at line {line}")]
    DuplicateExtendedRule {
        /// Duplicate extended rule code (for example, `"704.5aa"`).
        code: String,
        /// 1-based line number in the normalized input.
        line: usize,
    },

    /// A section heading number outside `1..=9` was encountered.
    #[error("invalid section number `{section}` at line {line}")]
    InvalidSectionNumber {
        /// Parsed section number.
        section: u16,
        /// 1-based line number in the normalized input.
        line: usize,
    },
}
