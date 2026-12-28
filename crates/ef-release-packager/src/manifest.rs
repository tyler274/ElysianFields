//! Deterministic multi-platform release bundle manifests with strict path hygiene.

use crate::error::PackagerError;
use crate::sha256::{sha256_hex, validate_sha256_hex, verify_sha256};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Canonical static URL mount path for the WebAssembly distribution.
pub const WASM_STATIC_MOUNT_PATH: &str = "/elysianfields";

/// Schema version for serialized release bundle manifests.
pub const MANIFEST_SCHEMA_VERSION: u32 = 1;

/// Canonical application identifier shared across all release archives.
pub const APP_NAME: &str = "elysian-fields";

/// Maximum permitted byte length for a normalized archive member path.
pub const MAX_ARCHIVE_PATH_LEN: usize = 240;

/// Supported release distribution platforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    /// Linux `x86_64` desktop tarball bundle.
    Linux,
    /// macOS `aarch64` application bundle tarball.
    MacOs,
    /// Windows `x86_64` portable zip bundle.
    Windows,
    /// Browser WebAssembly bundle mounted at `/elysianfields`.
    Wasm,
}

impl Platform {
    /// All supported platforms in deterministic order.
    pub const ALL: [Self; 4] = [Self::Linux, Self::MacOs, Self::Windows, Self::Wasm];

    /// Target triple associated with this release platform.
    #[must_use]
    pub const fn target_triple(self) -> &'static str {
        match self {
            Self::Linux => "x86_64-unknown-linux-gnu",
            Self::MacOs => "aarch64-apple-darwin",
            Self::Windows => "x86_64-pc-windows-msvc",
            Self::Wasm => "wasm32-unknown-unknown",
        }
    }

    /// Short bundle slug used in archive filenames.
    #[must_use]
    pub const fn bundle_slug(self) -> &'static str {
        match self {
            Self::Linux => "linux-x86_64",
            Self::MacOs => "macos-arm64",
            Self::Windows => "windows-x86_64",
            Self::Wasm => "wasm32-web",
        }
    }

    /// Archive container extension for this platform.
    #[must_use]
    pub const fn archive_extension(self) -> &'static str {
        match self {
            Self::Linux | Self::MacOs | Self::Wasm => "tar.gz",
            Self::Windows => "zip",
        }
    }

    /// Required static URL mount path, if applicable.
    #[must_use]
    pub const fn required_mount_path(self) -> Option<&'static str> {
        match self {
            Self::Wasm => Some(WASM_STATIC_MOUNT_PATH),
            Self::Linux | Self::MacOs | Self::Windows => None,
        }
    }

    /// Canonical archive filename for `version`.
    #[must_use]
    pub fn archive_name(self, version: &str) -> String {
        format!(
            "{APP_NAME}-{version}-{}.{}",
            self.bundle_slug(),
            self.archive_extension()
        )
    }
}

/// Classification of files stored inside a release bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    Binary,
    WasmModule,
    WebAsset,
    DesktopEntry,
    AppMetadata,
    Icon,
    Installer,
    Documentation,
    Checksum,
    Sbom,
}

/// Raw in-memory artifact payload used to build a deterministic bundle manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleArtifactInput {
    pub path: String,
    pub kind: ArtifactKind,
    pub contents: Vec<u8>,
    pub executable: bool,
}

/// Manifest record for one verified artifact inside a release bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleEntry {
    pub path: String,
    pub kind: ArtifactKind,
    pub size_bytes: u64,
    pub sha256: String,
    pub executable: bool,
}

/// Deterministic, self-hashed release bundle manifest for a single platform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleManifest {
    pub schema_version: u32,
    pub app_name: String,
    pub version: String,
    pub platform: Platform,
    pub target_triple: String,
    pub archive_name: String,
    pub static_mount_path: Option<String>,
    pub entries: Vec<BundleEntry>,
    pub total_size_bytes: u64,
    pub manifest_sha256: String,
}

#[derive(Serialize)]
struct BundleManifestDigestPayload<'a> {
    schema_version: u32,
    app_name: &'a str,
    version: &'a str,
    platform: Platform,
    target_triple: &'a str,
    archive_name: &'a str,
    static_mount_path: &'a Option<String>,
    entries: &'a [BundleEntry],
    total_size_bytes: u64,
}

/// Validates a release version token against safe archive naming constraints.
pub fn validate_version(version: &str) -> Result<(), PackagerError> {
    let bytes = version.as_bytes();
    let valid_chars = !bytes.is_empty()
        && bytes.len() <= 64
        && bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && !version.contains("..");
    if valid_chars {
        Ok(())
    } else {
        Err(PackagerError::InvalidVersion(version.to_owned()))
    }
}

/// Validates that an archive member path is normalized POSIX relative with zero traversal.
pub fn validate_relative_bundle_path(path: &str) -> Result<(), PackagerError> {
    let fail = |reason: &str| PackagerError::PathTraversal {
        path: path.to_owned(),
        reason: reason.to_owned(),
    };

    if path.is_empty() {
        return Err(fail("path is empty"));
    }
    if path.len() > MAX_ARCHIVE_PATH_LEN {
        return Err(fail("path exceeds maximum length"));
    }
    if path.starts_with('/') || path.starts_with('\\') {
        return Err(fail("absolute paths are forbidden"));
    }
    if path.ends_with('/') {
        return Err(fail("trailing slash is forbidden"));
    }
    if path.contains('\\') {
        return Err(fail("backslash separators are forbidden"));
    }
    if path
        .chars()
        .any(ef_core::spoiler_norm::is_control_or_invisible_char)
    {
        return Err(fail(
            "control, invisible, or BiDi characters and NUL bytes are forbidden",
        ));
    }
    if ef_core::spoiler_norm::has_forbidden_percent_encoding(path) {
        return Err(fail(
            "percent-encoded traversal, userinfo, scheme, NUL, or double-encoding sequences are forbidden",
        ));
    }
    for (idx, segment) in path.split('/').enumerate() {
        if segment.is_empty() {
            return Err(fail("empty path segment"));
        }
        if segment == "." || segment == ".." {
            return Err(fail("relative traversal segment is forbidden"));
        }
        if idx == 0 && segment.contains(':') {
            return Err(fail("drive-letter or URI scheme prefix is forbidden"));
        }
    }
    Ok(())
}

/// Validates the static mount path contract for a target platform.
pub fn validate_mount_path(
    platform: Platform,
    static_mount_path: Option<&str>,
) -> Result<(), PackagerError> {
    match (platform.required_mount_path(), static_mount_path) {
        (Some(expected), Some(actual)) if actual == expected => Ok(()),
        (Some(expected), actual) => Err(PackagerError::InvalidWasmMount {
            expected: expected.to_owned(),
            actual: actual.unwrap_or("<none>").to_owned(),
        }),
        (None, None) => Ok(()),
        (None, Some(actual)) => Err(PackagerError::InvalidWasmMount {
            expected: "<none>".to_owned(),
            actual: actual.to_owned(),
        }),
    }
}

fn compute_manifest_sha256(
    version: &str,
    platform: Platform,
    target_triple: &str,
    archive_name: &str,
    static_mount_path: &Option<String>,
    entries: &[BundleEntry],
    total_size_bytes: u64,
) -> Result<String, PackagerError> {
    let payload = BundleManifestDigestPayload {
        schema_version: MANIFEST_SCHEMA_VERSION,
        app_name: APP_NAME,
        version,
        platform,
        target_triple,
        archive_name,
        static_mount_path,
        entries,
        total_size_bytes,
    };
    let canonical = serde_json::to_vec(&payload)
        .map_err(|err| PackagerError::Serialization(err.to_string()))?;
    Ok(sha256_hex(&canonical))
}

impl BundleManifest {
    /// Builds a canonically sorted, SHA-256-sealed bundle manifest from raw artifacts.
    pub fn build(
        version: &str,
        platform: Platform,
        static_mount_path: Option<&str>,
        artifacts: &[BundleArtifactInput],
    ) -> Result<Self, PackagerError> {
        validate_version(version)?;
        validate_mount_path(platform, static_mount_path)?;
        if artifacts.is_empty() {
            return Err(PackagerError::EmptyBundle(platform));
        }

        let mut seen = BTreeSet::new();
        let mut entries = Vec::with_capacity(artifacts.len());
        let mut total_size_bytes = 0u64;

        for artifact in artifacts {
            validate_relative_bundle_path(&artifact.path)?;
            if !seen.insert(artifact.path.as_str()) {
                return Err(PackagerError::DuplicatePath {
                    platform,
                    path: artifact.path.clone(),
                });
            }
            let size_bytes = artifact.contents.len() as u64;
            total_size_bytes = total_size_bytes.saturating_add(size_bytes);
            entries.push(BundleEntry {
                path: artifact.path.clone(),
                kind: artifact.kind,
                size_bytes,
                sha256: sha256_hex(&artifact.contents),
                executable: artifact.executable,
            });
        }

        entries.sort_by(|a, b| a.path.cmp(&b.path));
        let target_triple = platform.target_triple().to_owned();
        let archive_name = platform.archive_name(version);
        let static_mount_path = static_mount_path.map(ToOwned::to_owned);
        let manifest_sha256 = compute_manifest_sha256(
            version,
            platform,
            &target_triple,
            &archive_name,
            &static_mount_path,
            &entries,
            total_size_bytes,
        )?;

        Ok(Self {
            schema_version: MANIFEST_SCHEMA_VERSION,
            app_name: APP_NAME.to_owned(),
            version: version.to_owned(),
            platform,
            target_triple,
            archive_name,
            static_mount_path,
            entries,
            total_size_bytes,
            manifest_sha256,
        })
    }

    /// Re-verifies manifest structural integrity, sorting, path hygiene, mount path, and digest.
    pub fn verify_integrity(&self) -> Result<(), PackagerError> {
        if self.schema_version != MANIFEST_SCHEMA_VERSION {
            return Err(PackagerError::Serialization(format!(
                "unsupported manifest schema_version {} (expected {MANIFEST_SCHEMA_VERSION})",
                self.schema_version
            )));
        }
        if self.app_name != APP_NAME {
            return Err(PackagerError::Serialization(format!(
                "unexpected manifest app_name `{}` (expected `{APP_NAME}`)",
                self.app_name
            )));
        }
        validate_version(&self.version)?;
        validate_mount_path(self.platform, self.static_mount_path.as_deref())?;
        if self.entries.is_empty() {
            return Err(PackagerError::EmptyBundle(self.platform));
        }
        validate_sha256_hex(&self.manifest_sha256)?;

        let mut seen = BTreeSet::new();
        let mut computed_total = 0u64;
        let mut prev_path: Option<&str> = None;

        for entry in &self.entries {
            validate_relative_bundle_path(&entry.path)?;
            validate_sha256_hex(&entry.sha256)?;
            if !seen.insert(entry.path.as_str()) {
                return Err(PackagerError::DuplicatePath {
                    platform: self.platform,
                    path: entry.path.clone(),
                });
            }
            if let Some(prev) = prev_path
                && entry.path.as_str() < prev
            {
                return Err(PackagerError::UnsortedEntries(self.platform));
            }
            prev_path = Some(&entry.path);
            computed_total = computed_total.saturating_add(entry.size_bytes);
        }

        if computed_total != self.total_size_bytes {
            return Err(PackagerError::TotalSizeMismatch {
                expected: self.total_size_bytes,
                actual: computed_total,
            });
        }

        let expected_digest = compute_manifest_sha256(
            &self.version,
            self.platform,
            &self.target_triple,
            &self.archive_name,
            &self.static_mount_path,
            &self.entries,
            self.total_size_bytes,
        )?;
        if self.manifest_sha256 != expected_digest {
            return Err(PackagerError::ChecksumMismatch {
                path: self.archive_name.clone(),
                expected: self.manifest_sha256.clone(),
                actual: expected_digest,
            });
        }
        let expected_triple = self.platform.target_triple();
        if self.target_triple != expected_triple {
            return Err(PackagerError::Serialization(format!(
                "unexpected manifest target_triple `{}` (expected `{expected_triple}`)",
                self.target_triple
            )));
        }
        let expected_archive = self.platform.archive_name(&self.version);
        if self.archive_name != expected_archive {
            return Err(PackagerError::Serialization(format!(
                "unexpected manifest archive_name `{}` (expected `{expected_archive}`)",
                self.archive_name
            )));
        }
        Ok(())
    }

    /// Verifies every artifact payload in `payloads` matches its manifest size and SHA-256.
    pub fn verify_payloads(
        &self,
        payloads: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), PackagerError> {
        self.verify_integrity()?;
        for entry in &self.entries {
            let bytes = payloads
                .get(&entry.path)
                .ok_or_else(|| PackagerError::MissingArtifact(entry.path.clone()))?;
            let actual_size = bytes.len() as u64;
            if actual_size != entry.size_bytes {
                return Err(PackagerError::SizeMismatch {
                    path: entry.path.clone(),
                    expected: entry.size_bytes,
                    actual: actual_size,
                });
            }
            verify_sha256(&entry.path, bytes, &entry.sha256)?;
        }
        Ok(())
    }
}
