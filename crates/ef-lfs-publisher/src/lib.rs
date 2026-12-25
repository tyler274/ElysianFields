//! Git-LFS staging promoter, content-addressed CDN pack index builder, zero-duplicate
//! delta diffing, and argv-only `git lfs` upload plan emitter.

pub mod pack_index;
pub mod promoter;
pub mod upload_plan;

use thiserror::Error;

pub use pack_index::{
    CDN_PACK_SCHEMA_VERSION, CdnPackEntry, CdnPackIndex, LfsDeltaPlan, build_cdn_pack_index,
    diff_pack_indices,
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
