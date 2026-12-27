//! Git-LFS staging promoter, content-addressed CDN pack index builder, zero-duplicate
//! delta diffing, and argv-only `git lfs` upload plan emitter.

#![forbid(unsafe_code)]

pub mod lfs_pointer_oid_and_size_bounds;
pub mod pack_index;
pub mod promoter;
pub mod upload_plan;

use thiserror::Error;

pub use lfs_pointer_oid_and_size_bounds::{
    DEFAULT_MAX_LFS_BATCH_BYTES, DEFAULT_MAX_LFS_OBJECT_BYTES, HARD_MAX_LFS_OBJECT_BYTES,
    LFS_OID_HEX_LEN, LfsBatchByteLedger, LfsPointerBoundError, MIN_LFS_OBJECT_SIZE_BYTES,
    PUBLISHER_CDN_PACK_SCHEMA_VERSION, checked_accumulate_lfs_batch_bytes_pure,
    clamp_lfs_object_size_ceiling_pure, is_lower_hex_byte_pure, validate_lfs_object_size_pure,
    validate_lfs_oid_bytes_pure, validate_lfs_oid_hex_pure,
};

pub use pack_index::{
    CDN_PACK_SCHEMA_VERSION, CdnPackEntry, CdnPackIndex, LfsDeltaPlan, build_cdn_pack_index,
    diff_pack_indices, try_build_cdn_pack_index,
};
pub use promoter::{PromoteConfig, PromotionReport, promote_dist_to_lfs_stage, validate_set_slug};
pub use upload_plan::{GitLfsStep, LfsUploadPlan, build_lfs_upload_plan};

/// Errors emitted while validating, promoting, indexing, or planning Git-LFS publications.
#[derive(Debug, Error)]
pub enum LfsPublishError {
    /// A set slug failed strict `[a-z0-9_-]` validation.
    #[error("invalid set slug `{value}`: {reason}")]
    InvalidSetSlug {
        /// Rejected set slug value.
        value: String,
        /// Explanation of the violated rule.
        reason: String,
    },

    /// A filesystem path or virtual prefix contained unsafe traversal or invalid characters.
    #[error("invalid path `{path}`: {reason}")]
    InvalidPath {
        /// Rejected path string.
        path: String,
        /// Explanation of the violated rule.
        reason: String,
    },

    /// A Git remote or branch argument failed argv safety validation.
    #[error("invalid {field} `{value}`: {reason}")]
    InvalidGitRef {
        /// Argument name (`remote` or `branch`).
        field: &'static str,
        /// Rejected argument value.
        value: String,
        /// Explanation of the violated rule.
        reason: String,
    },

    /// An asset entry carried a malformed or non-canonical lowercase 64-hex SHA-256 OID.
    #[error("invalid OID at `{path}`: {reason}")]
    InvalidOid {
        /// Asset relative path carrying the rejected OID.
        path: String,
        /// Explanation of the violated OID rule.
        reason: String,
    },

    /// Pre-promotion LFS audit failed closed on untracked large binaries.
    #[error("LFS audit failed for set `{set_slug}`: untracked large binaries: {untracked_files:?}")]
    AuditFailed {
        /// Set slug being promoted.
        set_slug: String,
        /// Sorted list of violating relative paths.
        untracked_files: Vec<String>,
    },

    /// Underlying error from `ef-mtg-importer`'s LFS directory auditor.
    #[error("LFS directory audit error: {0}")]
    Importer(#[from] ef_mtg_importer::ImporterError),

    /// JSON serialization or deserialization failure.
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    /// Filesystem I/O failure while reading or staging assets.
    #[error("I/O error at `{path}`: {source}")]
    Io {
        /// Path that failed.
        path: String,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },
}
