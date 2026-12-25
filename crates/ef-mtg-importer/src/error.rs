//! Typed errors emitted by the offline MTG set importer and LFS auditor.

use thiserror::Error;

/// Errors returned when parsing, validating, or auditing offline set imports.
#[derive(Debug, Error)]
pub enum ImporterError {
    /// Input JSON failed structural deserialization.
    #[error("invalid JSON payload: {0}")]
    InvalidJson(#[from] serde_json::Error),

    /// Auto-detection could not identify a supported import format.
    #[error("unrecognized set import JSON format: {reason}")]
    UnrecognizedFormat {
        /// Detail describing why auto-detection rejected the payload.
        reason: String,
    },

    /// The import payload contained zero cards where at least one card was required.
    #[error("import payload contains no cards")]
    EmptyImport,

    /// A required field was missing or empty inside the import payload.
    #[error("missing required field `{field}` in {context}")]
    MissingField {
        /// Name of the missing field.
        field: &'static str,
        /// Location or card context.
        context: String,
    },

    /// Underlying error from `ef-mtg-cards`.
    #[error("card blueprint import error: {0}")]
    CardImport(#[from] ef_mtg_cards::CardImportError),

    /// Underlying error from `ef-mtg-oracle`.
    #[error("oracle compilation error: {0}")]
    Oracle(#[from] ef_mtg_oracle::OracleError),

    /// Filesystem I/O failure during directory audit.
    #[error("I/O error at `{path}`: {source}")]
    Io {
        /// Path that failed.
        path: String,
        /// Underlying OS error.
        source: std::io::Error,
    },
}
