//! Typed error definitions for XMage DSL transpilation, log parsing, and differential comparison.

use thiserror::Error;

/// Top-level error returned by `ef-xmage-log-oracle` operations.
#[derive(Debug, Error)]
pub enum XmageOracleError {
    /// Input text was empty or contained only whitespace/comments.
    #[error("empty {source_kind} input")]
    EmptyInput {
        /// Human-readable input category (for example, `"xmage_java"` or `"card_forge"`).
        source_kind: &'static str,
    },
    /// Requested log format identifier is not supported.
    #[error("unsupported game log format: {format}")]
    UnsupportedFormat {
        /// Unrecognized format token.
        format: String,
    },
    /// Syntactic error encountered while parsing an XMage test or text game log.
    #[error("{format} syntax error at line {line}: {message}")]
    SyntaxError {
        /// Source format name.
        format: &'static str,
        /// One-based line number in the input.
        line: usize,
        /// Specific syntax diagnostic.
        message: String,
    },
    /// Method call or log line had invalid arity or malformed argument values.
    #[error("{format} invalid argument for `{call}` at line {line}: {detail}")]
    InvalidArgument {
        /// Source format name.
        format: &'static str,
        /// One-based line number in the input.
        line: usize,
        /// Method or directive name.
        call: String,
        /// Human-readable detail.
        detail: String,
    },
    /// Player identifier could not be resolved in the declared player set.
    #[error("{format} unknown player `{player}` at line {line}")]
    UnknownPlayer {
        /// Source format name.
        format: &'static str,
        /// One-based line number in the input.
        line: usize,
        /// Unresolved player token.
        player: String,
    },
    /// Zone identifier could not be mapped to a standard CR 400.1 zone.
    #[error("{format} unknown zone `{zone}` at line {line}")]
    UnknownZone {
        /// Source format name.
        format: &'static str,
        /// One-based line number in the input.
        line: usize,
        /// Unresolved zone token.
        zone: String,
    },
    /// Phase or step token could not be mapped to a CR 500–514 phase/step.
    #[error("{format} unknown phase `{phase}` at line {line}")]
    UnknownPhase {
        /// Source format name.
        format: &'static str,
        /// One-based line number in the input.
        line: usize,
        /// Unresolved phase token.
        phase: String,
    },
    /// Integer literal failed to parse.
    #[error("{format} invalid integer `{value}` at line {line}: {source}")]
    InvalidInteger {
        /// Source format name.
        format: &'static str,
        /// One-based line number in the input.
        line: usize,
        /// Raw token that failed integer parsing.
        value: String,
        /// Underlying parse error.
        #[source]
        source: std::num::ParseIntError,
    },
    /// No recognizable events or assertions were parsed from a log stream.
    #[error("{format} produced zero recognized events")]
    NoEventsParsed {
        /// Source format name.
        format: &'static str,
    },
    /// Converting an `OracleTrace` into an `ef-mtg-scenario-dsl` script failed.
    #[error("scenario DSL conversion error: {detail}")]
    ScenarioConversion {
        /// Conversion failure detail.
        detail: String,
    },
    /// Underlying `ef-mtg-scenario-dsl` execution failed.
    #[error("scenario execution error: {0}")]
    ScenarioExecution(#[from] ef_mtg_scenario_dsl::ScenarioDslError),
    /// Underlying `ef-mtg-oracle` compiler error.
    #[error("oracle compilation error: {0}")]
    OracleCompile(#[from] ef_mtg_oracle::OracleError),
    /// JSON serialization or deserialization failed.
    #[error("JSON serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}
