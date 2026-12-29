//! Deterministic multi-platform cloud distribution manifest contracts covering
//! `windows-x86_64`, `macos-arm64`, `linux-x86_64`, `wasm-web`, and `android-apk`.
//!
//! Reuses `crate::sha256` and `crate::manifest` validators directly with zero
//! duplicated hashers, zero floating-point math, zero `unsafe`, zero
//! `HashMap`/`std::time`/`rand`, and full `wasm32-unknown-unknown` support.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::manifest::{Platform, validate_relative_bundle_path, validate_version};
use crate::sha256::{sha256_hex, validate_sha256_hex};

/// Schema version for [`CloudDistributionManifest`].
pub const CLOUD_MANIFEST_SCHEMA_VERSION: u32 = 1;

/// Maximum number of cloud artifacts permitted inside one manifest.
pub const MAX_CLOUD_ARTIFACTS: usize = 32;

/// Maximum permitted byte size for any single cloud distribution artifact (`4 GiB`).
pub const MAX_SINGLE_CLOUD_ARTIFACT_BYTES: u64 = 4_u64 * 1024 * 1024 * 1024;

/// Maximum permitted combined byte size across all artifacts (`16 GiB`).
pub const MAX_TOTAL_CLOUD_ARTIFACT_BYTES: u64 = 16_u64 * 1024 * 1024 * 1024;

/// Cloud distribution target platforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CloudTargetPlatform {
    #[serde(rename = "windows-x86_64")]
    WindowsX86_64,
    #[serde(rename = "macos-arm64")]
    MacOsArm64,
    #[serde(rename = "linux-x86_64")]
    LinuxX86_64,
    #[serde(rename = "wasm-web")]
    WasmWeb,
    #[serde(rename = "android-apk")]
    AndroidApk,
}

impl CloudTargetPlatform {
    /// All 5 canonical cloud distribution platforms in deterministic order.
    pub const ALL: [Self; 5] = [
        Self::WindowsX86_64,
        Self::MacOsArm64,
        Self::LinuxX86_64,
        Self::WasmWeb,
        Self::AndroidApk,
    ];

    /// Stable kebab-case platform slug matching release packaging scripts.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::WindowsX86_64 => "windows-x86_64",
            Self::MacOsArm64 => "macos-arm64",
            Self::LinuxX86_64 => "linux-x86_64",
            Self::WasmWeb => "wasm-web",
            Self::AndroidApk => "android-apk",
        }
    }

    /// Maps to the core [`Platform`] enum where applicable (`None` for Android APK).
    #[must_use]
    pub const fn to_core_platform(self) -> Option<Platform> {
        match self {
            Self::WindowsX86_64 => Some(Platform::Windows),
            Self::MacOsArm64 => Some(Platform::MacOs),
            Self::LinuxX86_64 => Some(Platform::Linux),
            Self::WasmWeb => Some(Platform::Wasm),
            Self::AndroidApk => None,
        }
    }

    /// Returns a bit flag (`1 << index`) for compact completeness tracking.
    #[must_use]
    pub const fn bit_flag(self) -> u8 {
        match self {
            Self::WindowsX86_64 => 1 << 0,
            Self::MacOsArm64 => 1 << 1,
            Self::LinuxX86_64 => 1 << 2,
            Self::WasmWeb => 1 << 3,
            Self::AndroidApk => 1 << 4,
        }
    }
}

/// Exact bitmask representing all 5 required cloud distribution platforms.
pub const ALL_CLOUD_PLATFORMS_MASK: u8 = 0b1_1111;

/// Single downloadable cloud release artifact entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudArtifactEntry {
    /// Target distribution platform.
    pub platform: CloudTargetPlatform,
    /// Strict relative POSIX path inside the release prefix (no traversal).
    pub relative_path: String,
    /// Exact artifact byte size.
    pub size_bytes: u64,
    /// Lowercase 64-character FIPS 180-4 SHA-256 digest hex.
    pub sha256: String,
}

/// Canonical validated cloud distribution manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudDistributionManifest {
    /// Manifest schema version (`CLOUD_MANIFEST_SCHEMA_VERSION`).
    pub schema_version: u32,
    /// Release version string (validated via `crate::manifest::validate_version`).
    pub version: String,
    /// Safe HTTPS or relative download base URL prefix.
    pub download_base_url: String,
    /// Sorted, validated artifact entries keyed uniquely by platform.
    pub artifacts: Vec<CloudArtifactEntry>,
    /// Exact checked sum of `size_bytes` across all artifacts.
    pub total_size_bytes: u64,
    /// Lowercase SHA-256 hex digest over the canonical serialized payload.
    pub manifest_sha256: String,
}

/// Errors emitted while validating or building a [`CloudDistributionManifest`].
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum CloudManifestError {
    #[error("invalid release version: {0}")]
    InvalidVersion(String),
    #[error("invalid or unsafe download base URL: {0}")]
    InvalidBaseUrl(String),
    #[error("invalid relative artifact path: {0}")]
    InvalidArtifactPath(String),
    #[error("invalid sha256 digest: {0}")]
    InvalidSha256(String),
    #[error("sha256 mismatch for {path}: expected {expected}, actual {actual}")]
    Sha256Mismatch {
        path: String,
        expected: String,
        actual: String,
    },
    #[error("artifact count {count} exceeds maximum {MAX_CLOUD_ARTIFACTS}")]
    TooManyArtifacts { count: usize },
    #[error(
        "artifact size {size_bytes} exceeds single-artifact cap {MAX_SINGLE_CLOUD_ARTIFACT_BYTES}"
    )]
    ArtifactTooLarge { size_bytes: u64 },
    #[error("total artifact size overflows u64 or exceeds cap {MAX_TOTAL_CLOUD_ARTIFACT_BYTES}")]
    TotalSizeOverflowOrExceeded,
    #[error("duplicate platform entry: {platform}")]
    DuplicatePlatform { platform: String },
    #[error("incomplete platform set: observed mask 0x{observed_mask:02x} != 0x1f")]
    IncompletePlatforms { observed_mask: u8 },
    #[error("manifest digest mismatch: expected {expected}, actual {actual}")]
    ManifestDigestMismatch { expected: String, actual: String },
    #[error("serialization failure: {0}")]
    Serialization(String),
}

/// Pure scalar helper checking artifact count and checked total-size bounds.
#[must_use]
pub const fn check_cloud_size_caps_pure(
    artifact_count: usize,
    single_size_bytes: u64,
    running_total_bytes: u64,
) -> Option<u64> {
    if artifact_count > MAX_CLOUD_ARTIFACTS {
        return None;
    }
    if single_size_bytes > MAX_SINGLE_CLOUD_ARTIFACT_BYTES {
        return None;
    }
    let Some(next_total) = running_total_bytes.checked_add(single_size_bytes) else {
        return None;
    };
    if next_total > MAX_TOTAL_CLOUD_ARTIFACT_BYTES {
        return None;
    }
    Some(next_total)
}

/// Pure scalar helper checking whether all 5 required platform bits are set.
#[must_use]
pub const fn is_platform_mask_complete(mask: u8) -> bool {
    (mask & ALL_CLOUD_PLATFORMS_MASK) == ALL_CLOUD_PLATFORMS_MASK
}

/// Validates a download base URL allowing either:
/// - Strict `https://host[/path]` (no credentials, query, fragment, `..`, CR/LF, backslash)
/// - Strict relative path starting with `/` (not `//`) without `..`, query, fragment, CR/LF, backslash
///
/// Rejects `javascript:`, `data:`, non-loopback `http://`, userinfo, and traversal.
///
/// # Errors
///
/// Returns [`CloudManifestError::InvalidBaseUrl`] on any unsafe URL form.
pub fn validate_download_base_url(raw: &str) -> Result<String, CloudManifestError> {
    if raw
        .chars()
        .any(ef_core::spoiler_norm::is_control_or_invisible_char)
    {
        return Err(CloudManifestError::InvalidBaseUrl(
            "control, invisible, or BiDi character or CR/LF in URL".to_owned(),
        ));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CloudManifestError::InvalidBaseUrl("empty URL".to_owned()));
    }
    if trimmed.contains('\\') || trimmed.contains('?') || trimmed.contains('#') {
        return Err(CloudManifestError::InvalidBaseUrl(
            "forbidden query, fragment, or backslash in URL".to_owned(),
        ));
    }
    if ef_core::spoiler_norm::has_forbidden_percent_encoding(trimmed) {
        return Err(CloudManifestError::InvalidBaseUrl(
            "percent-encoded traversal, userinfo, scheme, NUL, or double-encoding sequence in URL"
                .to_owned(),
        ));
    }

    let normalized = trimmed.trim_end_matches('/');
    if normalized.is_empty() {
        return Err(CloudManifestError::InvalidBaseUrl(
            "root slash only is not a valid release prefix".to_owned(),
        ));
    }

    let lower = normalized.to_ascii_lowercase();
    if let Some(rest) = normalized.strip_prefix("https://") {
        let (host, path) = match rest.split_once('/') {
            Some((h, p)) => (h, Some(p)),
            None => (rest, None),
        };
        if host.is_empty() || host.contains('@') || host.contains(' ') {
            return Err(CloudManifestError::InvalidBaseUrl(
                "invalid host or userinfo in HTTPS URL".to_owned(),
            ));
        }
        if let Some(p) = path
            && p.split('/')
                .any(|seg| seg.is_empty() || seg == "." || seg == "..")
        {
            return Err(CloudManifestError::InvalidBaseUrl(
                "path traversal or empty segment in HTTPS URL".to_owned(),
            ));
        }
        return Ok(normalized.to_owned());
    }

    if let Some(rest) = lower.strip_prefix("http://") {
        let host_port = rest.split('/').next().unwrap_or("");
        let (host, port_opt) = match host_port.split_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (host_port, None),
        };
        let host_is_loopback = matches!(host, "127.0.0.1" | "localhost");
        let port_ok = match port_opt {
            None => true,
            Some(p) => {
                !p.is_empty()
                    && !p.starts_with('0')
                    && p.bytes().all(|b| b.is_ascii_digit())
                    && matches!(p.parse::<u16>(), Ok(1..=65_535))
            }
        };
        if !host_is_loopback || !port_ok {
            return Err(CloudManifestError::InvalidBaseUrl(
                "non-loopback or invalid-port http:// URL rejected; use https://".to_owned(),
            ));
        }
        if normalized.contains('@') || normalized.split('/').any(|seg| seg == "." || seg == "..") {
            return Err(CloudManifestError::InvalidBaseUrl(
                "unsafe loopback HTTP URL".to_owned(),
            ));
        }
        return Ok(normalized.to_owned());
    }

    if normalized.starts_with('/') && !normalized.starts_with("//") {
        let rest = &normalized[1..];
        if rest.is_empty()
            || rest.contains(':')
            || rest
                .split('/')
                .any(|seg| seg.is_empty() || seg == "." || seg == "..")
        {
            return Err(CloudManifestError::InvalidBaseUrl(
                "invalid relative base URL path".to_owned(),
            ));
        }
        return Ok(normalized.to_owned());
    }

    Err(CloudManifestError::InvalidBaseUrl(
        "URL scheme must be https://, loopback http://, or single-slash relative path".to_owned(),
    ))
}

/// Computes the canonical lowercase SHA-256 hex digest over manifest contents
/// (excluding `manifest_sha256` itself).
///
/// # Errors
///
/// Returns [`CloudManifestError::Serialization`] if canonical JSON serialization fails.
pub fn compute_canonical_manifest_sha256(
    version: &str,
    download_base_url: &str,
    artifacts: &[CloudArtifactEntry],
    total_size_bytes: u64,
) -> Result<String, CloudManifestError> {
    #[derive(Serialize)]
    struct CanonicalPayload<'a> {
        schema_version: u32,
        version: &'a str,
        download_base_url: &'a str,
        artifacts: &'a [CloudArtifactEntry],
        total_size_bytes: u64,
    }
    let payload = CanonicalPayload {
        schema_version: CLOUD_MANIFEST_SCHEMA_VERSION,
        version,
        download_base_url,
        artifacts,
        total_size_bytes,
    };
    let encoded = serde_json::to_vec(&payload)
        .map_err(|e| CloudManifestError::Serialization(e.to_string()))?;
    Ok(sha256_hex(&encoded))
}

/// Builds and validates a canonical 5-platform [`CloudDistributionManifest`].
///
/// Entries are sorted deterministically by [`CloudTargetPlatform`] so output
/// JSON and `manifest_sha256` are identical regardless of input ordering.
///
/// # Errors
///
/// Fails closed on invalid version, unsafe URL, bad relative path, bad SHA-256,
/// duplicate/missing platform, or artifact count/size violations.
pub fn build_cloud_distribution_manifest(
    version: &str,
    download_base_url: &str,
    entries: &[CloudArtifactEntry],
    require_all_platforms: bool,
) -> Result<CloudDistributionManifest, CloudManifestError> {
    validate_version(version).map_err(|e| CloudManifestError::InvalidVersion(e.to_string()))?;
    let safe_base_url = validate_download_base_url(download_base_url)?;

    if entries.len() > MAX_CLOUD_ARTIFACTS {
        return Err(CloudManifestError::TooManyArtifacts {
            count: entries.len(),
        });
    }

    let mut ordered: BTreeMap<CloudTargetPlatform, CloudArtifactEntry> = BTreeMap::new();
    let mut seen_paths: BTreeSet<String> = BTreeSet::new();
    let mut total_size_bytes: u64 = 0;
    let mut platform_mask: u8 = 0;

    for raw in entries {
        validate_relative_bundle_path(&raw.relative_path)
            .map_err(|e| CloudManifestError::InvalidArtifactPath(e.to_string()))?;
        let normalized_path = raw.relative_path.clone();
        validate_sha256_hex(&raw.sha256)
            .map_err(|e| CloudManifestError::InvalidSha256(e.to_string()))?;
        if raw.size_bytes > MAX_SINGLE_CLOUD_ARTIFACT_BYTES {
            return Err(CloudManifestError::ArtifactTooLarge {
                size_bytes: raw.size_bytes,
            });
        }
        let Some(next_total) =
            check_cloud_size_caps_pure(entries.len(), raw.size_bytes, total_size_bytes)
        else {
            return Err(CloudManifestError::TotalSizeOverflowOrExceeded);
        };
        total_size_bytes = next_total;

        if ordered.contains_key(&raw.platform) {
            return Err(CloudManifestError::DuplicatePlatform {
                platform: raw.platform.slug().to_owned(),
            });
        }
        if !seen_paths.insert(normalized_path.clone()) {
            return Err(CloudManifestError::InvalidArtifactPath(format!(
                "duplicate artifact path: {normalized_path}"
            )));
        }

        platform_mask |= raw.platform.bit_flag();
        let _ = ordered.insert(
            raw.platform,
            CloudArtifactEntry {
                platform: raw.platform,
                relative_path: normalized_path,
                size_bytes: raw.size_bytes,
                sha256: raw.sha256.to_ascii_lowercase(),
            },
        );
    }

    if require_all_platforms && !is_platform_mask_complete(platform_mask) {
        return Err(CloudManifestError::IncompletePlatforms {
            observed_mask: platform_mask,
        });
    }

    let artifacts: Vec<CloudArtifactEntry> = ordered.into_values().collect();
    let manifest_sha256 =
        compute_canonical_manifest_sha256(version, &safe_base_url, &artifacts, total_size_bytes)?;

    Ok(CloudDistributionManifest {
        schema_version: CLOUD_MANIFEST_SCHEMA_VERSION,
        version: version.to_owned(),
        download_base_url: safe_base_url,
        artifacts,
        total_size_bytes,
        manifest_sha256,
    })
}

/// Verifies raw artifact payload bytes against a manifest entry's exact byte
/// size and lowercase SHA-256 digest (reusing `crate::sha256::sha256_bytes`).
///
/// # Errors
///
/// Returns [`CloudManifestError::Sha256Mismatch`] on size or digest mismatch.
pub fn verify_cloud_artifact_bytes(
    entry: &CloudArtifactEntry,
    bytes: &[u8],
) -> Result<(), CloudManifestError> {
    validate_sha256_hex(&entry.sha256)
        .map_err(|e| CloudManifestError::InvalidSha256(e.to_string()))?;
    if (bytes.len() as u64) != entry.size_bytes {
        return Err(CloudManifestError::Sha256Mismatch {
            path: entry.relative_path.clone(),
            expected: format!("len={}", entry.size_bytes),
            actual: format!("len={}", bytes.len()),
        });
    }
    let actual_hex = crate::sha256::sha256_hex(bytes);
    if !actual_hex.eq_ignore_ascii_case(&entry.sha256) {
        return Err(CloudManifestError::Sha256Mismatch {
            path: entry.relative_path.clone(),
            expected: entry.sha256.to_ascii_lowercase(),
            actual: actual_hex,
        });
    }
    Ok(())
}

/// Re-validates a deserialized [`CloudDistributionManifest`] end-to-end,
/// including its canonical `manifest_sha256` digest.
///
/// # Errors
///
/// Returns [`CloudManifestError`] on any tampering or constraint violation.
pub fn verify_cloud_distribution_manifest(
    manifest: &CloudDistributionManifest,
    require_all_platforms: bool,
) -> Result<(), CloudManifestError> {
    if manifest.schema_version != CLOUD_MANIFEST_SCHEMA_VERSION {
        return Err(CloudManifestError::InvalidVersion(format!(
            "unsupported cloud manifest schema_version {}",
            manifest.schema_version
        )));
    }
    let rebuilt = build_cloud_distribution_manifest(
        &manifest.version,
        &manifest.download_base_url,
        &manifest.artifacts,
        require_all_platforms,
    )?;
    if rebuilt.total_size_bytes != manifest.total_size_bytes
        || !rebuilt
            .manifest_sha256
            .eq_ignore_ascii_case(&manifest.manifest_sha256)
    {
        return Err(CloudManifestError::ManifestDigestMismatch {
            expected: rebuilt.manifest_sha256,
            actual: manifest.manifest_sha256.clone(),
        });
    }
    Ok(())
}

/// Renders deterministic compact canonical JSON for a manifest.
///
/// # Errors
///
/// Returns [`CloudManifestError::Serialization`] on JSON encoding failure.
pub fn render_canonical_cloud_manifest_json(
    manifest: &CloudDistributionManifest,
) -> Result<String, CloudManifestError> {
    serde_json::to_string_pretty(manifest)
        .map_err(|e| CloudManifestError::Serialization(e.to_string()))
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_cloud_size_caps_prevent_overflow_and_bound_totals() {
        let count: usize = kani::any();
        let single: u64 = kani::any();
        let running: u64 = kani::any();

        let res = check_cloud_size_caps_pure(count, single, running);
        if let Some(total) = res {
            assert!(count <= MAX_CLOUD_ARTIFACTS);
            assert!(single <= MAX_SINGLE_CLOUD_ARTIFACT_BYTES);
            assert!(total <= MAX_TOTAL_CLOUD_ARTIFACT_BYTES);
            assert!(total >= running);
            assert!(total >= single);
        } else {
            let overflow_or_cap = count > MAX_CLOUD_ARTIFACTS
                || single > MAX_SINGLE_CLOUD_ARTIFACT_BYTES
                || running
                    .checked_add(single)
                    .is_none_or(|t| t > MAX_TOTAL_CLOUD_ARTIFACT_BYTES);
            assert!(overflow_or_cap);
        }
    }

    #[kani::proof]
    fn kani_platform_completeness_mask_exact() {
        let mask: u8 = kani::any();
        let complete = is_platform_mask_complete(mask);
        let all_five = (mask & CloudTargetPlatform::WindowsX86_64.bit_flag()) != 0
            && (mask & CloudTargetPlatform::MacOsArm64.bit_flag()) != 0
            && (mask & CloudTargetPlatform::LinuxX86_64.bit_flag()) != 0
            && (mask & CloudTargetPlatform::WasmWeb.bit_flag()) != 0
            && (mask & CloudTargetPlatform::AndroidApk.bit_flag()) != 0;
        assert_eq!(complete, all_five);
    }
}
