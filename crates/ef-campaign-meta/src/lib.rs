//! Cross-genre Astral Express Parlor Car hub, 6-world progression DAG,
//! 51 Stage3D act slots across 23 volumes, Trailblazer aspect unlocks,
//! early-arc Spoiler Firewall, and FNV-1a checksummed save persistence.

pub mod hub;
pub mod progression;
pub mod save;

use thiserror::Error;

pub use hub::{
    ParlorCarHubState, ParlorCarStation, StationAccess, StationDescriptor, build_parlor_car_hub,
    find_station,
};
pub use progression::{
    AdvanceOutcome, CANONICAL_ACT_SLOT_COUNT, CANONICAL_VOLUME_COUNT, CampaignChapterNode,
    CampaignState, GenreBeatKind, TrailblazerAspect, WorldArc, advance_chapter,
    canonical_campaign_chapters, chapters_for_world, find_chapter,
    verify_campaign_spoiler_firewall,
};
pub use save::{
    CAMPAIGN_SAVE_SCHEMA_VERSION, CampaignSaveFile, fnv1a_state_checksum,
    load_and_verify_campaign_json, save_campaign_json,
};

/// Typed errors emitted by the headless meta-campaign engine.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CampaignMetaError {
    /// Referenced chapter identifier does not exist in the canonical DAG.
    #[error("unknown campaign chapter `{chapter_id}`")]
    UnknownChapter {
        /// Missing chapter identifier.
        chapter_id: String,
    },

    /// Attempted to advance a chapter before completing prerequisite worlds.
    #[error("chapter `{chapter_id}` is locked; missing prerequisite worlds: {missing_worlds:?}")]
    WorldPrerequisiteLocked {
        /// Target chapter identifier.
        chapter_id: String,
        /// Prerequisite worlds not yet marked complete.
        missing_worlds: Vec<WorldArc>,
    },

    /// Early-volume spoiler firewall rejected reader-facing chapter metadata.
    #[error(
        "spoiler firewall violation in chapter `{chapter_id}` (volume `{volume_id}`): {detail}"
    )]
    SpoilerFirewallViolation {
        /// Offending chapter identifier.
        chapter_id: String,
        /// Mapped Stage3D volume identifier.
        volume_id: String,
        /// Diagnostic summary returned by `ef-stage3d-core`.
        detail: String,
    },

    /// Save file schema version does not match the supported version.
    #[error("unsupported campaign save schema `{actual}`; expected `{expected}`")]
    UnsupportedSaveSchema {
        /// Supported schema version string.
        expected: &'static str,
        /// Schema version read from disk.
        actual: String,
    },

    /// Save file FNV-1a checksum did not match the deserialized state.
    #[error("campaign save checksum mismatch: expected {expected:#018x}, computed {actual:#018x}")]
    ChecksumMismatch {
        /// Checksum recorded in the save envelope.
        expected: u64,
        /// Checksum recomputed from the loaded state.
        actual: u64,
    },

    /// JSON serialization or deserialization failure.
    #[error("campaign serialization error: {0}")]
    Serialization(String),
}
