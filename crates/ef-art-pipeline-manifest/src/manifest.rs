// SPDX-License-Identifier: MIT
//! Pure-Rust Git-LFS SHA-256 content-addressed manifest model, FIPS 180-4
//! hashing, pointer formatting/parsing, deduplication, and `.gitattributes`
//! rule generation.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Current schema version for [`LfsManifestV1`].
pub const LFS_MANIFEST_SCHEMA_VERSION: u32 = 1;

/// Required Git-LFS pointer specification header.
pub const GIT_LFS_POINTER_VERSION: &str = "https://git-lfs.github.com/spec/v1";

/// Locked commercial narrator fallback UUID required on every `VoiceStem` entry.
pub const LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// Typed errors emitted by manifest hashing, pointer parsing, and integrity checks.
#[derive(Debug, Error)]
pub enum ManifestError {
    /// Provided string is not a canonical 64-character lowercase ASCII hex SHA-256 digest.
    #[error("invalid SHA-256 hex digest '{value}': expected 64 lowercase ASCII hex characters")]
    InvalidSha256 { value: String },

    /// Git-LFS pointer text failed strict v1 syntax or integrity checks.
    #[error("invalid Git-LFS pointer: {reason}")]
    InvalidLfsPointer { reason: String },

    /// Manifest JSON deserialization failed.
    #[error("manifest JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Asset slot categories tracked by the Git-LFS replacement manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetSlotKind {
    /// 2D card artwork and illustration plates.
    CardArt2d,
    /// 3D rigged character meshes and skeleton archives.
    CharacterRig3d,
    /// Hair groom strand guides and anisotropic texture atlases.
    HairGroomAtlas,
    /// Gemstone faceting geometry and intaglio relief maps.
    GemIntaglioRelief,
    /// Kinetic UI plates, crests, and animated backing textures.
    KineticUiPlate,
    /// Environmental weather lookup textures and volumetric noise maps.
    WeatherTexture,
    /// Spoken character and narrator voice stems.
    VoiceStem,
    /// Adaptive music stem tracks.
    MusicStem,
}

impl AssetSlotKind {
    /// Canonical ordered list of every supported asset slot kind.
    pub const ALL: [Self; 8] = [
        Self::CardArt2d,
        Self::CharacterRig3d,
        Self::HairGroomAtlas,
        Self::GemIntaglioRelief,
        Self::KineticUiPlate,
        Self::WeatherTexture,
        Self::VoiceStem,
        Self::MusicStem,
    ];

    /// Stable pure-ASCII snake_case label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CardArt2d => "card_art_2d",
            Self::CharacterRig3d => "character_rig_3d",
            Self::HairGroomAtlas => "hair_groom_atlas",
            Self::GemIntaglioRelief => "gem_intaglio_relief",
            Self::KineticUiPlate => "kinetic_ui_plate",
            Self::WeatherTexture => "weather_texture",
            Self::VoiceStem => "voice_stem",
            Self::MusicStem => "music_stem",
        }
    }

    /// Canonical Git-LFS `.gitattributes` glob patterns for this slot kind.
    #[must_use]
    pub const fn gitattributes_patterns(self) -> &'static [&'static str] {
        match self {
            Self::CardArt2d => &["assets/art/cards/**/*.png", "assets/art/cards/**/*.webp"],
            Self::CharacterRig3d => &[
                "assets/models/**/*.glb",
                "assets/models/**/*.gltf",
                "assets/models/**/*.pmx",
                "assets/models/**/*.vrm",
            ],
            Self::HairGroomAtlas => &["assets/hair/**/*.ktx2", "assets/hair/**/*.png"],
            Self::GemIntaglioRelief => &[
                "assets/gems/**/*.exr",
                "assets/gems/**/*.gembin",
                "assets/gems/**/*.png",
            ],
            Self::KineticUiPlate => &["assets/ui/plates/**/*.ktx2", "assets/ui/plates/**/*.png"],
            Self::WeatherTexture => &["assets/weather/**/*.exr", "assets/weather/**/*.ktx2"],
            Self::VoiceStem => &[
                "assets/audio/voice/**/*.flac",
                "assets/audio/voice/**/*.ogg",
                "assets/audio/voice/**/*.wav",
            ],
            Self::MusicStem => &[
                "assets/audio/music/**/*.flac",
                "assets/audio/music/**/*.ogg",
                "assets/audio/music/**/*.wav",
            ],
        }
    }
}

impl fmt::Display for AssetSlotKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Licensing and clean-room readiness tier assigned to each LFS asset entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LicenseTier {
    /// Temporary development placeholder only; forbidden in Commercial builds without replacement.
    DevPlaceholderOnly,
    /// Non-commercial reference or cloned asset; forbidden in Commercial builds without fallback/replacement.
    NonCommercialClone,
    /// Clean-room original or commercially licensed asset safe for redistribution.
    CleanRoomOriginal,
}

impl LicenseTier {
    /// Canonical ordered list of all license tiers.
    pub const ALL: [Self; 3] = [
        Self::DevPlaceholderOnly,
        Self::NonCommercialClone,
        Self::CleanRoomOriginal,
    ];

    /// Stable pure-ASCII snake_case label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DevPlaceholderOnly => "dev_placeholder_only",
            Self::NonCommercialClone => "non_commercial_clone",
            Self::CleanRoomOriginal => "clean_room_original",
        }
    }
}

impl fmt::Display for LicenseTier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Parsed Git-LFS pointer v1 document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LfsPointer {
    /// Specification URL (`https://git-lfs.github.com/spec/v1`).
    pub version: String,
    /// Lowercase 64-character SHA-256 hex digest.
    pub sha256: String,
    /// Object payload size in bytes.
    pub size_bytes: u64,
}

/// Single content-addressed asset slot entry inside [`LfsManifestV1`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LfsAssetEntry {
    /// Stable slot identifier (pure ASCII, unique per manifest).
    pub slot_id: String,
    /// Asset slot domain kind.
    pub kind: AssetSlotKind,
    /// Lowercase 64-character FIPS 180-4 SHA-256 hex digest of the LFS object.
    pub lfs_object_sha256: String,
    /// Exact byte length of the referenced LFS object.
    pub size_bytes: u64,
    /// Licensing tier controlling Dev/Commercial distribution eligibility.
    pub license_tier: LicenseTier,
    /// Canonical Git-LFS pointer v1 text matching `lfs_object_sha256` and `size_bytes`.
    pub lfs_pointer_text: String,
    /// Optional replacement slot ID or locked commercial fallback UUID
    /// (required for `VoiceStem`: `00613a3b-6460-4b4c-81df-13b06418310e`).
    pub commercial_fallback_id: Option<String>,
    /// Prompt or provenance reference identifier for replacement generation.
    pub prompt_ref_id: String,
}

impl LfsAssetEntry {
    /// Helper constructing an entry with a canonically formatted Git-LFS pointer.
    #[allow(clippy::too_many_arguments)]
    pub fn with_formatted_pointer(
        slot_id: impl Into<String>,
        kind: AssetSlotKind,
        lfs_object_sha256: impl Into<String>,
        size_bytes: u64,
        license_tier: LicenseTier,
        commercial_fallback_id: Option<String>,
        prompt_ref_id: impl Into<String>,
    ) -> Result<Self, ManifestError> {
        let sha256 = lfs_object_sha256.into();
        let lfs_pointer_text = format_lfs_pointer(&sha256, size_bytes)?;
        Ok(Self {
            slot_id: slot_id.into(),
            kind,
            lfs_object_sha256: sha256,
            size_bytes,
            license_tier,
            lfs_pointer_text,
            commercial_fallback_id,
            prompt_ref_id: prompt_ref_id.into(),
        })
    }
}

/// Content-addressed deduplication group sharing one SHA-256 object digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuplicateDigestGroup {
    /// Shared lowercase 64-character SHA-256 digest.
    pub sha256: String,
    /// Object size in bytes (taken from the first entry in sorted order).
    pub size_bytes: u64,
    /// Deterministically sorted slot IDs referencing this SHA-256 digest.
    pub slot_ids: Vec<String>,
    /// Duplicate bytes saved by content-addressed storage (`size_bytes * (len - 1)`).
    pub reclaimable_bytes: u64,
}

/// Aggregate storage and licensing statistics for an [`LfsManifestV1`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestStats {
    /// Manifest schema version.
    pub schema_version: u32,
    /// Total number of slot entries.
    pub total_entries: usize,
    /// Count of distinct SHA-256 objects referenced.
    pub unique_objects: usize,
    /// Count of SHA-256 digests referenced by two or more slots.
    pub duplicate_groups: usize,
    /// Sum of `size_bytes` across all slot entries.
    pub total_logical_bytes: u64,
    /// Sum of `size_bytes` across unique SHA-256 objects.
    pub unique_storage_bytes: u64,
    /// Logical bytes deduplicated (`total_logical_bytes - unique_storage_bytes`).
    pub reclaimable_bytes: u64,
    /// Entry counts grouped by [`AssetSlotKind`].
    pub by_kind: BTreeMap<AssetSlotKind, usize>,
    /// Entry counts grouped by [`LicenseTier`].
    pub by_license_tier: BTreeMap<LicenseTier, usize>,
}

/// Individual integrity or schema validation issue discovered inside a manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationIssue {
    /// Slot ID associated with the issue, or `"<manifest>"` for manifest-level errors.
    pub slot_id: String,
    /// Stable machine-readable error code.
    pub code: String,
    /// Pure-ASCII human-readable diagnostic message.
    pub message: String,
}

/// Result returned by [`LfsManifestV1::validate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationReport {
    /// Manifest schema version.
    pub schema_version: u32,
    /// `true` iff zero integrity or schema issues were found.
    pub valid: bool,
    /// Number of entries examined.
    pub entry_count: usize,
    /// Deterministically sorted list of issues.
    pub issues: Vec<ValidationIssue>,
}

/// Generated `.gitattributes` Git-LFS tracking specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitAttributesReport {
    /// Deterministic pure-ASCII `.gitattributes` content ending with LF.
    pub content: String,
    /// Individual tracking rule lines in sorted order.
    pub rules: Vec<String>,
    /// Asset slot kinds covered by the emitted rules.
    pub covered_kinds: Vec<AssetSlotKind>,
}

/// Root Git-LFS SHA-256 content-addressed art replacement manifest (v1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LfsManifestV1 {
    /// Schema version (must equal [`LFS_MANIFEST_SCHEMA_VERSION`]).
    pub schema_version: u32,
    /// Deterministically sortable list of asset slot entries.
    pub entries: Vec<LfsAssetEntry>,
}

impl Default for LfsManifestV1 {
    fn default() -> Self {
        Self {
            schema_version: LFS_MANIFEST_SCHEMA_VERSION,
            entries: Vec::new(),
        }
    }
}

impl LfsManifestV1 {
    /// Creates a new v1 manifest and sorts entries deterministically.
    #[must_use]
    pub fn new(entries: Vec<LfsAssetEntry>) -> Self {
        let mut manifest = Self {
            schema_version: LFS_MANIFEST_SCHEMA_VERSION,
            entries,
        };
        manifest.sort_deterministic();
        manifest
    }

    /// Sorts entries deterministically by `(slot_id, kind, lfs_object_sha256)`.
    pub fn sort_deterministic(&mut self) {
        self.entries.sort_by(|a, b| {
            a.slot_id
                .cmp(&b.slot_id)
                .then_with(|| a.kind.cmp(&b.kind))
                .then_with(|| a.lfs_object_sha256.cmp(&b.lfs_object_sha256))
        });
    }

    /// Returns a cloned copy with entries sorted deterministically.
    #[must_use]
    pub fn canonicalized(&self) -> Self {
        let mut copy = self.clone();
        copy.sort_deterministic();
        copy
    }

    /// Parses a manifest from strict JSON bytes/text.
    pub fn from_json_str(json: &str) -> Result<Self, ManifestError> {
        let manifest: Self = serde_json::from_str(json)?;
        Ok(manifest)
    }

    /// Returns every SHA-256 digest referenced by two or more slot entries.
    #[must_use]
    pub fn duplicate_groups(&self) -> Vec<DuplicateDigestGroup> {
        let mut by_digest: BTreeMap<&str, (u64, Vec<String>)> = BTreeMap::new();
        for entry in &self.entries {
            let group = by_digest
                .entry(entry.lfs_object_sha256.as_str())
                .or_insert_with(|| (entry.size_bytes, Vec::new()));
            group.1.push(entry.slot_id.clone());
        }

        let mut duplicates = Vec::new();
        for (sha256, (size_bytes, mut slot_ids)) in by_digest {
            if slot_ids.len() > 1 {
                slot_ids.sort();
                let dup_count = (slot_ids.len() - 1) as u64;
                duplicates.push(DuplicateDigestGroup {
                    sha256: sha256.to_owned(),
                    size_bytes,
                    slot_ids,
                    reclaimable_bytes: size_bytes.saturating_mul(dup_count),
                });
            }
        }
        duplicates
    }

    /// Produces a content-addressed deduplicated manifest keeping the
    /// lexicographically first `slot_id` for each unique SHA-256 digest, along
    /// with the list of duplicate groups collapsed.
    #[must_use]
    pub fn deduplicate_by_sha256(&self) -> (Self, Vec<DuplicateDigestGroup>) {
        let sorted = self.canonicalized();
        let duplicates = sorted.duplicate_groups();
        let mut seen = BTreeSet::new();
        let mut unique_entries = Vec::with_capacity(sorted.entries.len());

        for entry in sorted.entries {
            if seen.insert(entry.lfs_object_sha256.clone()) {
                unique_entries.push(entry);
            }
        }

        (
            Self {
                schema_version: sorted.schema_version,
                entries: unique_entries,
            },
            duplicates,
        )
    }

    /// Computes aggregate logical, unique, and reclaimable storage statistics.
    #[must_use]
    pub fn stats(&self) -> ManifestStats {
        let mut by_kind: BTreeMap<AssetSlotKind, usize> = BTreeMap::new();
        let mut by_license_tier: BTreeMap<LicenseTier, usize> = BTreeMap::new();
        let mut unique_sizes: BTreeMap<&str, u64> = BTreeMap::new();
        let mut total_logical_bytes: u64 = 0;

        for entry in &self.entries {
            *by_kind.entry(entry.kind).or_insert(0) += 1;
            *by_license_tier.entry(entry.license_tier).or_insert(0) += 1;
            total_logical_bytes = total_logical_bytes.saturating_add(entry.size_bytes);
            let _ = unique_sizes
                .entry(entry.lfs_object_sha256.as_str())
                .or_insert(entry.size_bytes);
        }

        let unique_storage_bytes = unique_sizes
            .values()
            .copied()
            .fold(0u64, u64::saturating_add);
        let duplicate_groups = self.duplicate_groups().len();
        let reclaimable_bytes = total_logical_bytes.saturating_sub(unique_storage_bytes);

        ManifestStats {
            schema_version: self.schema_version,
            total_entries: self.entries.len(),
            unique_objects: unique_sizes.len(),
            duplicate_groups,
            total_logical_bytes,
            unique_storage_bytes,
            reclaimable_bytes,
            by_kind,
            by_license_tier,
        }
    }

    /// Verifies schema version, identifiers, pure-ASCII hygiene, SHA-256 format,
    /// pointer round-trip integrity, duplicate slot IDs, SHA-256 size consistency,
    /// and mandatory `VoiceStem` commercial narrator fallback UUIDs.
    #[must_use]
    pub fn validate(&self) -> ValidationReport {
        let mut issues = Vec::new();

        if self.schema_version != LFS_MANIFEST_SCHEMA_VERSION {
            issues.push(ValidationIssue {
                slot_id: "<manifest>".to_owned(),
                code: "unsupported_schema_version".to_owned(),
                message: format!(
                    "expected schema_version {LFS_MANIFEST_SCHEMA_VERSION}, got {}",
                    self.schema_version
                ),
            });
        }

        let mut seen_slot_ids: BTreeSet<&str> = BTreeSet::new();
        let mut digest_sizes: BTreeMap<&str, (u64, &str)> = BTreeMap::new();

        for entry in &self.entries {
            if entry.slot_id.trim().is_empty() {
                issues.push(ValidationIssue {
                    slot_id: entry.slot_id.clone(),
                    code: "empty_slot_id".to_owned(),
                    message: "slot_id must not be empty".to_owned(),
                });
            } else {
                check_clean_ascii_field(&mut issues, &entry.slot_id, "slot_id", &entry.slot_id);
                if !seen_slot_ids.insert(entry.slot_id.as_str()) {
                    issues.push(ValidationIssue {
                        slot_id: entry.slot_id.clone(),
                        code: "duplicate_slot_id".to_owned(),
                        message: format!("duplicate slot_id '{}'", entry.slot_id),
                    });
                }
            }

            if entry.prompt_ref_id.trim().is_empty() {
                issues.push(ValidationIssue {
                    slot_id: entry.slot_id.clone(),
                    code: "empty_prompt_ref_id".to_owned(),
                    message: "prompt_ref_id must not be empty".to_owned(),
                });
            } else {
                check_clean_ascii_field(
                    &mut issues,
                    &entry.slot_id,
                    "prompt_ref_id",
                    &entry.prompt_ref_id,
                );
            }

            if let Some(fallback_id) = &entry.commercial_fallback_id {
                if fallback_id.trim().is_empty() {
                    issues.push(ValidationIssue {
                        slot_id: entry.slot_id.clone(),
                        code: "empty_commercial_fallback_id".to_owned(),
                        message: "commercial_fallback_id must not be empty when set".to_owned(),
                    });
                } else {
                    check_clean_ascii_field(
                        &mut issues,
                        &entry.slot_id,
                        "commercial_fallback_id",
                        fallback_id,
                    );
                }
            }

            if !is_valid_sha256_hex(&entry.lfs_object_sha256) {
                issues.push(ValidationIssue {
                    slot_id: entry.slot_id.clone(),
                    code: "invalid_sha256".to_owned(),
                    message: format!(
                        "lfs_object_sha256 '{}' must be 64 lowercase ASCII hex characters",
                        entry.lfs_object_sha256
                    ),
                });
            } else if let Some((prev_size, prev_slot)) =
                digest_sizes.get(entry.lfs_object_sha256.as_str())
            {
                if *prev_size != entry.size_bytes {
                    issues.push(ValidationIssue {
                        slot_id: entry.slot_id.clone(),
                        code: "sha256_size_conflict".to_owned(),
                        message: format!(
                            "SHA-256 '{}' has size {} here but size {} in slot '{}'",
                            entry.lfs_object_sha256, entry.size_bytes, prev_size, prev_slot
                        ),
                    });
                }
            } else {
                let _ = digest_sizes.insert(
                    entry.lfs_object_sha256.as_str(),
                    (entry.size_bytes, entry.slot_id.as_str()),
                );
            }

            match parse_lfs_pointer(&entry.lfs_pointer_text) {
                Ok(pointer) => {
                    if pointer.sha256 != entry.lfs_object_sha256 {
                        issues.push(ValidationIssue {
                            slot_id: entry.slot_id.clone(),
                            code: "pointer_sha256_mismatch".to_owned(),
                            message: format!(
                                "pointer oid sha256 '{}' does not match entry lfs_object_sha256 '{}'",
                                pointer.sha256, entry.lfs_object_sha256
                            ),
                        });
                    }
                    if pointer.size_bytes != entry.size_bytes {
                        issues.push(ValidationIssue {
                            slot_id: entry.slot_id.clone(),
                            code: "pointer_size_mismatch".to_owned(),
                            message: format!(
                                "pointer size {} does not match entry size_bytes {}",
                                pointer.size_bytes, entry.size_bytes
                            ),
                        });
                    }
                }
                Err(err) => {
                    issues.push(ValidationIssue {
                        slot_id: entry.slot_id.clone(),
                        code: "invalid_lfs_pointer".to_owned(),
                        message: err.to_string(),
                    });
                }
            }

            if entry.kind == AssetSlotKind::VoiceStem
                && entry.commercial_fallback_id.as_deref()
                    != Some(LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID)
            {
                issues.push(ValidationIssue {
                    slot_id: entry.slot_id.clone(),
                    code: "missing_narrator_fallback_uuid".to_owned(),
                    message: format!(
                        "voice_stem entries must set commercial_fallback_id to locked UUID '{LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID}'"
                    ),
                });
            }
        }

        issues.sort_by(|a, b| {
            a.slot_id
                .cmp(&b.slot_id)
                .then_with(|| a.code.cmp(&b.code))
                .then_with(|| a.message.cmp(&b.message))
        });

        ValidationReport {
            schema_version: self.schema_version,
            valid: issues.is_empty(),
            entry_count: self.entries.len(),
            issues,
        }
    }

    /// Generates deterministic `.gitattributes` Git-LFS track rules covering
    /// all canonical asset slot kinds (or all kinds present plus defaults).
    #[must_use]
    pub fn generate_gitattributes(&self) -> GitAttributesReport {
        generate_gitattributes_for_kinds(&AssetSlotKind::ALL)
    }

    /// Generates deterministic `.gitattributes` rules restricted to the asset
    /// slot kinds present in this manifest. If the manifest is empty, emits
    /// rules for all canonical [`AssetSlotKind`] variants.
    #[must_use]
    pub fn generate_gitattributes_from_present_kinds(&self) -> GitAttributesReport {
        if self.entries.is_empty() {
            return generate_gitattributes_for_kinds(&AssetSlotKind::ALL);
        }
        let mut present: BTreeSet<AssetSlotKind> = BTreeSet::new();
        for entry in &self.entries {
            let _ = present.insert(entry.kind);
        }
        let kinds: Vec<AssetSlotKind> = present.into_iter().collect();
        generate_gitattributes_for_kinds(&kinds)
    }
}

/// Generates deterministic `.gitattributes` rules for an explicit slice of
/// [`AssetSlotKind`] variants.
#[must_use]
pub fn generate_gitattributes_for_kinds(kinds: &[AssetSlotKind]) -> GitAttributesReport {
    let mut covered: BTreeSet<AssetSlotKind> = BTreeSet::new();
    let mut patterns: BTreeSet<&'static str> = BTreeSet::new();
    for kind in kinds {
        let _ = covered.insert(*kind);
        for pattern in kind.gitattributes_patterns() {
            let _ = patterns.insert(*pattern);
        }
    }

    let rules: Vec<String> = patterns
        .into_iter()
        .map(|pattern| format!("{pattern} filter=lfs diff=lfs merge=lfs -text"))
        .collect();

    let mut content = String::from("# Git-LFS track rules (ef-asset-manifest-cli)\n");
    for rule in &rules {
        content.push_str(rule);
        content.push('\n');
    }

    GitAttributesReport {
        content,
        rules,
        covered_kinds: covered.into_iter().collect(),
    }
}

fn check_clean_ascii_field(
    issues: &mut Vec<ValidationIssue>,
    slot_id: &str,
    field_name: &str,
    value: &str,
) {
    if !value.is_ascii() {
        issues.push(ValidationIssue {
            slot_id: slot_id.to_owned(),
            code: "non_ascii_field".to_owned(),
            message: format!("{field_name} must contain pure ASCII only"),
        });
    }
    if is_forbidden_absolute_path(value) {
        issues.push(ValidationIssue {
            slot_id: slot_id.to_owned(),
            code: "forbidden_absolute_path".to_owned(),
            message: format!(
                "{field_name} must not contain absolute filesystem paths or parent traversal"
            ),
        });
    }
}

fn is_forbidden_absolute_path(value: &str) -> bool {
    if value.starts_with('/') || value.starts_with('\\') || value.contains("..") {
        return true;
    }
    let bytes = value.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

/// Computes a pure-Rust FIPS 180-4 SHA-256 digest of `data`.
#[must_use]
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let pad_len = 9 + (64 - (data.len() + 9) % 64) % 64;
    let mut padded = Vec::with_capacity(data.len() + pad_len);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0x00);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (dst, bytes) in w.iter_mut().take(16).zip(chunk.as_chunks::<4>().0) {
            *dst = u32::from_be_bytes(*bytes);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut digest = [0u8; 32];
    for (i, word) in h.into_iter().enumerate() {
        let offset = i * 4;
        digest[offset..offset + 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

/// Computes a canonical lowercase 64-character SHA-256 hex digest of `data`.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    let bytes = sha256_bytes(data);
    let mut out = String::with_capacity(64);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Returns `true` iff `digest` is an exact 64-character lowercase ASCII hex string.
#[must_use]
pub fn is_valid_sha256_hex(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Formats a canonical Git-LFS pointer v1 text payload ending with LF.
pub fn format_lfs_pointer(sha256: &str, size_bytes: u64) -> Result<String, ManifestError> {
    if !is_valid_sha256_hex(sha256) {
        return Err(ManifestError::InvalidSha256 {
            value: sha256.to_owned(),
        });
    }
    Ok(format!(
        "version {GIT_LFS_POINTER_VERSION}\noid sha256:{sha256}\nsize {size_bytes}\n"
    ))
}

/// Strictly parses a canonical Git-LFS pointer v1 text payload.
///
/// Rejects CRLF line endings, missing/duplicate keys, unknown keys, non-canonical
/// uppercase digests, non-ASCII characters, and malformed byte sizes.
pub fn parse_lfs_pointer(text: &str) -> Result<LfsPointer, ManifestError> {
    if !text.is_ascii() {
        return Err(ManifestError::InvalidLfsPointer {
            reason: "pointer contains non-ASCII characters".to_owned(),
        });
    }
    if text.contains('\r') {
        return Err(ManifestError::InvalidLfsPointer {
            reason: "pointer must use LF line endings, not CRLF".to_owned(),
        });
    }
    let trimmed = text.strip_suffix('\n').unwrap_or(text);
    if trimmed.is_empty() {
        return Err(ManifestError::InvalidLfsPointer {
            reason: "pointer text is empty".to_owned(),
        });
    }

    let mut version: Option<String> = None;
    let mut sha256: Option<String> = None;
    let mut size_bytes: Option<u64> = None;

    for line in trimmed.split('\n') {
        let Some((key, value)) = line.split_once(' ') else {
            return Err(ManifestError::InvalidLfsPointer {
                reason: format!("malformed pointer line '{line}'"),
            });
        };
        match key {
            "version" => {
                if version.is_some() {
                    return Err(ManifestError::InvalidLfsPointer {
                        reason: "duplicate 'version' field".to_owned(),
                    });
                }
                if value != GIT_LFS_POINTER_VERSION {
                    return Err(ManifestError::InvalidLfsPointer {
                        reason: format!(
                            "unsupported pointer version '{value}', expected '{GIT_LFS_POINTER_VERSION}'"
                        ),
                    });
                }
                version = Some(value.to_owned());
            }
            "oid" => {
                if sha256.is_some() {
                    return Err(ManifestError::InvalidLfsPointer {
                        reason: "duplicate 'oid' field".to_owned(),
                    });
                }
                let Some(hex) = value.strip_prefix("sha256:") else {
                    return Err(ManifestError::InvalidLfsPointer {
                        reason: format!("unsupported oid '{value}', expected 'sha256:<64-hex>'"),
                    });
                };
                if !is_valid_sha256_hex(hex) {
                    return Err(ManifestError::InvalidLfsPointer {
                        reason: format!(
                            "invalid oid sha256 digest '{hex}': expected 64 lowercase ASCII hex characters"
                        ),
                    });
                }
                sha256 = Some(hex.to_owned());
            }
            "size" => {
                if size_bytes.is_some() {
                    return Err(ManifestError::InvalidLfsPointer {
                        reason: "duplicate 'size' field".to_owned(),
                    });
                }
                if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(ManifestError::InvalidLfsPointer {
                        reason: format!("invalid byte size '{value}'"),
                    });
                }
                let parsed =
                    value
                        .parse::<u64>()
                        .map_err(|err| ManifestError::InvalidLfsPointer {
                            reason: format!("failed to parse byte size '{value}': {err}"),
                        })?;
                size_bytes = Some(parsed);
            }
            other => {
                return Err(ManifestError::InvalidLfsPointer {
                    reason: format!("unknown pointer key '{other}'"),
                });
            }
        }
    }

    let version = version.ok_or_else(|| ManifestError::InvalidLfsPointer {
        reason: "missing 'version' field".to_owned(),
    })?;
    let sha256 = sha256.ok_or_else(|| ManifestError::InvalidLfsPointer {
        reason: "missing 'oid' field".to_owned(),
    })?;
    let size_bytes = size_bytes.ok_or_else(|| ManifestError::InvalidLfsPointer {
        reason: "missing 'size' field".to_owned(),
    })?;

    Ok(LfsPointer {
        version,
        sha256,
        size_bytes,
    })
}
