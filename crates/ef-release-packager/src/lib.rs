//! Deterministic multi-platform release bundle manifest, FIPS 180-4 SHA-256
//! checksum verifier, and offline SPDX-allowlisted SBOM auditor for
//! Linux, macOS, Windows, and Wasm (`/elysianfields`).

#![forbid(unsafe_code)]

pub mod cloud_distribution_manifest;
pub mod error;
pub mod manifest;
pub mod packager;
pub mod report;
pub mod sbom;
pub mod sha256;

pub use cloud_distribution_manifest::{
    ALL_CLOUD_PLATFORMS_MASK, CLOUD_MANIFEST_SCHEMA_VERSION, CloudArtifactEntry,
    CloudDistributionManifest, CloudManifestError, CloudTargetPlatform, MAX_CLOUD_ARTIFACTS,
    MAX_SINGLE_CLOUD_ARTIFACT_BYTES, MAX_TOTAL_CLOUD_ARTIFACT_BYTES,
    build_cloud_distribution_manifest, check_cloud_size_caps_pure,
    compute_canonical_manifest_sha256, is_platform_mask_complete,
    render_canonical_cloud_manifest_json, validate_download_base_url, verify_cloud_artifact_bytes,
    verify_cloud_distribution_manifest,
};

pub use error::PackagerError;
pub use manifest::{
    APP_NAME, ArtifactKind, BundleArtifactInput, BundleEntry, BundleManifest,
    MANIFEST_SCHEMA_VERSION, MAX_ARCHIVE_PATH_LEN, Platform, WASM_STATIC_MOUNT_PATH,
    validate_mount_path, validate_relative_bundle_path, validate_version,
};
pub use packager::{
    ArtifactIntegrityTable, AssetLicenseClass, AssetLicenseMeta, AttributionEntry, ChecklistItem,
    DistributionProfile, IntegrityRecord, LicenseGateReport, LicenseViolation,
    RELEASE_PACKAGER_SCHEMA_VERSION, ReleaseArtifactSpec, ReleaseBundleManifest, ReleasePackager,
    ReleaseReadinessReport, ReleaseTarget, WasmDeliveryChecklist, WasmDeliveryConfig,
    evaluate_wasm_delivery, fnv1a64, fnv1a64_hex, showcase_release_packager,
    synthetic_target_artifacts, validate_fnv1a64_hex,
};
pub use report::{
    PlatformBundleSummary, REPORT_SCHEMA_VERSION, ReleasePackagerCheck, ReleasePackagerReport,
    SHOWCASE_RELEASE_VERSION, run_release_packager_showcase, run_release_packager_showcase_json,
};
pub use sbom::{
    ALLOWED_SPDX_LICENSES, SBOM_SCHEMA_VERSION, SbomAuditReport, SbomComponent, audit_sbom,
    evaluate_spdx_expression, is_pinned_semver, render_cyclonedx_json, validate_package_name,
};
pub use sha256::{
    NIST_SHA256_ABC, NIST_SHA256_EMPTY, Sha256, format_checksums_file, sha256_bytes, sha256_hex,
    validate_sha256_hex, verify_nist_vectors, verify_sha256,
};
