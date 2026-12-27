//! Cross-genre Astral Express Parlor Car hub, 6-world progression DAG,
//! 51 Stage3D act slots across 23 volumes, Trailblazer aspect unlocks,
//! early-arc Spoiler Firewall, and FNV-1a checksummed save persistence.

pub mod hub;
pub mod lapidary_save_migration;
pub mod milestone_spoiler_and_starter_guard;
pub mod progression;
pub mod save;

use thiserror::Error;

pub use hub::{
    ParlorCarHubState, ParlorCarStation, StationAccess, StationDescriptor, build_parlor_car_hub,
    find_station,
};
pub use lapidary_save_migration::{
    CrashRecoveryReport, LAPIDARY_SAVE_V1, LAPIDARY_SAVE_V2, LAPIDARY_SAVE_V3,
    LapidarySaveEnvelope, LapidarySaveV1, LapidarySaveV2, LapidarySaveV3, SaveMigrationError,
    compute_lapidary_save_checksum64, load_and_verify_lapidary_envelope_json,
    merge_append_only_designs, merge_learned_design_mask, migrate_v1_to_v3, migrate_v2_to_v3,
    recover_from_abrupt_exit, recover_stash_on_crash, save_lapidary_envelope_json,
    verify_monotonic_retention,
};
pub use milestone_spoiler_and_starter_guard::{
    CAMPAIGN_BOOK_5A_UNLOCK_INDEX, CAMPAIGN_SPOILER_MARKER, CampaignMilestoneState,
    MAX_REWARD_GRANT_PER_MILESTONE, MilestoneGuardError, MilestoneNode, bounded_reward_grant,
    chapter_contains_gated_spoiler, is_chapter_progression_monotone, is_starter_and_design_safe,
    scrub_chapter_summary, validate_milestone_dag,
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
