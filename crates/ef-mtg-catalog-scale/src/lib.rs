//! 28,000+ card offline MTGJSON `AtomicCards.json` streaming loader, 23-layout scale
//! audit, prioritized outlier worklist, and monotonic coverage ratchet.
//!
//! Reuses `ef-mtg-bulk`, `ef-mtg-card-factory`, `ef-mtg-importer`, and `ef-mtg-oracle`
//! with `#![forbid(unsafe_code)]`, zero new external crates, and full `wasm32` compatibility.

#![forbid(unsafe_code)]

pub mod audit;
pub mod generator;
pub mod outliers;
pub mod ratchet;
pub mod streaming;

use thiserror::Error;

pub use audit::{
    CatalogScaleReport, ChunkDigest, FamilyCoverageStats, LayoutCoverageStats,
    run_28k_catalog_audit_showcase, run_28k_catalog_audit_showcase_json, run_catalog_scale_audit,
};
pub use generator::{
    CANONICAL_AUDIT_CARD_COUNT, CANONICAL_CHUNK_SIZE, all_layouts_sample, generate_catalog_chunk,
    seed_archetype_cards, template_count,
};
pub use outliers::{OutlierAggregator, OutlierComplexity, OutlierGroup, OutlierWorklist};
pub use ratchet::{
    BPS_SCALE, COMMITTED_RATCHET_JSON, CatalogRatchet, RatchetCheckResult, RatchetMetrics,
    enforce_ratchet, evaluate_ratchet, load_committed_ratchet, parse_ratchet_json, ratio_bps,
    to_bulk_baseline,
};
pub use streaming::{
    AtomicStreamCard, StreamStats, atomic_card_to_raw_import, parse_atomic_cards_reader,
    parse_atomic_cards_slice,
};
#[cfg(not(target_arch = "wasm32"))]
pub use streaming::{load_atomic_cards_file, load_atomic_cards_file_if_present};

/// Typed error surface for streaming ingestion, layout validation, and ratchet checks.
#[derive(Debug, Error)]
pub enum CatalogScaleError {
    /// Underlying filesystem or stream I/O failure.
    #[error("I/O error reading `{path}`: {source}")]
    Io {
        /// File path or stream identifier.
        path: String,
        /// Underlying OS I/O error.
        #[source]
        source: std::io::Error,
    },
    /// Structural or encoding violation while streaming `AtomicCards.json`.
    #[error("invalid AtomicCards stream: {reason}")]
    InvalidStream {
        /// Human-readable description of the stream defect.
        reason: String,
    },
    /// Card declared a layout outside the 23 supported official layouts.
    #[error("unsupported layout `{layout}` on card `{card_name}`")]
    UnsupportedLayout {
        /// Canonical card name.
        card_name: String,
        /// Unrecognized layout identifier.
        layout: String,
    },
    /// JSON serialization or deserialization failure.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    /// Invalid ratchet configuration payload.
    #[error("invalid catalog ratchet: {reason}")]
    InvalidRatchet {
        /// Validation diagnostic.
        reason: String,
    },
    /// Fail-closed monotonic coverage ratchet regression.
    #[error("catalog ratchet regression: {}", violations.join("; "))]
    RatchetRegression {
        /// Ordered list of failed ratchet checks.
        violations: Vec<String>,
    },
}
