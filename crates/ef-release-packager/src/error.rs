//! Typed error definitions for deterministic release packaging and SBOM audits.

use crate::manifest::Platform;
use thiserror::Error;

/// Errors returned by manifest generation, SHA-256 verification, and SBOM audits.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PackagerError {
    /// Release version string failed safe identifier validation.
    #[error("invalid release version `{0}`")]
    InvalidVersion(String),
    /// Archive member path violated zero-traversal or POSIX normalization rules.
    #[error("unsafe bundle path `{path}`: {reason}")]
    PathTraversal { path: String, reason: String },
    /// Two artifacts mapped to the same archive path in a platform bundle.
    #[error("duplicate bundle path `{path}` for platform {platform:?}")]
    DuplicatePath { platform: Platform, path: String },
    /// Platform bundle contained zero artifacts.
    #[error("bundle for platform {0:?} must contain at least one artifact")]
    EmptyBundle(Platform),
    /// Bundle manifest entries were not in strict ascending lexicographic order.
    #[error("bundle entries for platform {0:?} are not sorted by path")]
    UnsortedEntries(Platform),
    /// Static mount path violated the Wasm `/elysianfields` contract.
    #[error("invalid static mount path: expected `{expected}`, got `{actual}`")]
    InvalidWasmMount { expected: String, actual: String },
    /// Checksum string was not 64 lowercase hexadecimal ASCII characters.
    #[error("invalid SHA-256 hex digest `{0}`")]
    InvalidSha256Hex(String),
    /// Computed SHA-256 digest did not match the expected digest.
    #[error("SHA-256 mismatch for `{path}`: expected {expected}, actual {actual}")]
    ChecksumMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    /// Artifact byte length did not match the manifest declaration.
    #[error("size mismatch for `{path}`: expected {expected} bytes, actual {actual} bytes")]
    SizeMismatch {
        path: String,
        expected: u64,
        actual: u64,
    },
    /// Artifact listed in manifest was missing from verification payload map.
    #[error("missing artifact payload for `{0}`")]
    MissingArtifact(String),
    /// Manifest aggregate size did not equal the sum of entry sizes.
    #[error("total bundle size mismatch: expected {expected}, actual {actual}")]
    TotalSizeMismatch { expected: u64, actual: u64 },
    /// Component name in SBOM was empty or contained invalid characters.
    #[error("invalid SBOM component name `{0}`")]
    InvalidPackageName(String),
    /// Component version was missing, wildcarded, ranged, or otherwise unpinned.
    #[error("unpinned dependency `{name}` with version `{version}`")]
    UnpinnedDependency { name: String, version: String },
    /// Component license was missing or empty (fail-closed policy).
    #[error("missing SPDX license for component `{0}`")]
    MissingLicense(String),
    /// Component SPDX license failed allowlist or syntax validation.
    #[error("disallowed or invalid license `{license}` for component `{name}`: {reason}")]
    DisallowedLicense {
        name: String,
        license: String,
        reason: String,
    },
    /// Duplicate `(name, version)` component appeared in the SBOM.
    #[error("duplicate SBOM component `{name}@{version}`")]
    DuplicateComponent { name: String, version: String },
    /// SBOM contained zero components.
    #[error("SBOM must contain at least one component")]
    EmptySbom,
    /// Canonical JSON serialization failed.
    #[error("serialization failed: {0}")]
    Serialization(String),
}
