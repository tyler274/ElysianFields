//! Typed error definitions for ranked season operations, ratings, matchmaking, and telemetry.

use ef_campaign_meta::CampaignMetaError;
use ef_meta_progression::MetaProgressionError;
use ef_net_session_sync::SyncError;
use ef_playable_shell::ShellError;
use thiserror::Error;

/// Typed errors emitted by `ef-ranked-season-ops`.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RankedOpsError {
    /// A rating or configuration parameter violated domain invariants.
    #[error("invalid rating parameter `{field}`: {detail}")]
    InvalidRatingParameter {
        /// Offending parameter or field name.
        field: &'static str,
        /// Human-readable reason.
        detail: String,
    },

    /// A multiplayer pod placement set failed validation.
    #[error(
        "invalid pod placement (expected {expected_count} seats, got {actual_count}): {detail}"
    )]
    InvalidPlacement {
        /// Expected number of seats (`4..=6` or matching slice length).
        expected_count: usize,
        /// Observed number of seats.
        actual_count: usize,
        /// Validation failure detail.
        detail: String,
    },

    /// Duplicate player identifier encountered in a pod or matchmaking queue.
    #[error("duplicate player `{player_id}`")]
    DuplicatePlayer {
        /// Conflicting player identifier.
        player_id: String,
    },

    /// Referenced player identifier was not found.
    #[error("unknown player `{player_id}`")]
    UnknownPlayer {
        /// Missing player identifier.
        player_id: String,
    },

    /// A matchmaking queue entry violated bounds or invariants.
    #[error("invalid queue entry for `{player_id}`: {reason}")]
    InvalidQueueEntry {
        /// Player identifier on the rejected entry.
        player_id: String,
        /// Rejection detail.
        reason: String,
    },

    /// A party size exceeded the configured limit or was zero.
    #[error("invalid party size {size} for party `{party_id}` (allowed 1..={max_size})")]
    InvalidPartySize {
        /// Party identifier.
        party_id: String,
        /// Requested party size.
        size: usize,
        /// Maximum supported party size.
        max_size: usize,
    },

    /// A season transition attempted to stay on or regress below the current season.
    #[error("invalid season transition from season {current} to season {target}")]
    InvalidSeasonTransition {
        /// Active season ordinal.
        current: u32,
        /// Requested target season ordinal.
        target: u32,
    },

    /// Telemetry rollup received no match records.
    #[error("cannot compute season telemetry rollup from an empty record slice")]
    EmptyTelemetryInput,

    /// A telemetry record contained invalid or inconsistent data.
    #[error("invalid telemetry record: {detail}")]
    InvalidTelemetryRecord {
        /// Validation failure detail.
        detail: String,
    },

    /// Error propagated from `ef-meta-progression`.
    #[error("meta-progression error: {0}")]
    MetaIntegration(String),

    /// Error propagated from `ef-campaign-meta`.
    #[error("campaign-meta error: {0}")]
    CampaignIntegration(String),

    /// Error propagated from `ef-playable-shell`.
    #[error("playable-shell error: {0}")]
    ShellIntegration(String),

    /// Error propagated from `ef-net-session-sync`.
    #[error("session-sync error: {0}")]
    SyncIntegration(String),

    /// JSON serialization or deserialization failure.
    #[error("serialization error: {0}")]
    Serialization(String),
}

impl From<MetaProgressionError> for RankedOpsError {
    fn from(err: MetaProgressionError) -> Self {
        Self::MetaIntegration(err.to_string())
    }
}

impl From<CampaignMetaError> for RankedOpsError {
    fn from(err: CampaignMetaError) -> Self {
        Self::CampaignIntegration(err.to_string())
    }
}

impl From<ShellError> for RankedOpsError {
    fn from(err: ShellError) -> Self {
        Self::ShellIntegration(err.to_string())
    }
}

impl From<SyncError> for RankedOpsError {
    fn from(err: SyncError) -> Self {
        Self::SyncIntegration(err.to_string())
    }
}
