//! Content-addressed SHA-256 local mirror index with fail-closed and procedural fallback modes.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::error::AssetPipelineError;

/// Current schema version for serialized [`LocalMirrorManifest`] documents.
pub const MIRROR_SCHEMA_VERSION: u32 = 1;

/// Logical category of an offline card, audio, or shader asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    /// Full card illustration CG.
    CardArtCg,
    /// Character portrait crop.
    CharacterPortrait,
    /// Animated keyframe still.
    Keyframe,
    /// 24 kHz mono/stereo voiced WAV clip.
    VoiceWav24k,
    /// HOYO-MiX OST stem track.
    OstStem,
    /// Translucent/fishnet hosiery alpha or weave mask.
    HosieryMask,
    /// Foil anisotropic grating normal/phase map.
    FoilNormalMap,
}

impl AssetKind {
    /// Short stable pack slug used by the Git-LFS manifest generator.
    #[must_use]
    pub const fn pack_slug(self) -> &'static str {
        match self {
            Self::CardArtCg => "card-art-cg",
            Self::CharacterPortrait => "portraits",
            Self::Keyframe => "keyframes",
            Self::VoiceWav24k => "voice-24k",
            Self::OstStem => "ost-stems",
            Self::HosieryMask => "hosiery-masks",
            Self::FoilNormalMap => "foil-maps",
        }
    }

    /// File glob patterns routed through Git-LFS for this asset kind.
    #[must_use]
    pub const fn lfs_glob(self) -> &'static str {
        match self {
            Self::CardArtCg => "local_mirror/art/*.png",
            Self::CharacterPortrait => "local_mirror/portraits/*.png",
            Self::Keyframe => "local_mirror/keyframes/*.png",
            Self::VoiceWav24k => "local_mirror/audio/voice/*.wav",
            Self::OstStem => "local_mirror/audio/ost/*.ogg",
            Self::HosieryMask => "local_mirror/materials/hosiery/*.png",
            Self::FoilNormalMap => "local_mirror/materials/foil/*.png",
        }
    }
}

/// Licensing classification tracked alongside every mirrored asset entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LicenseTag {
    /// Procedurally generated locally with zero external rights burden.
    FirstPartyProcedural,
    /// Restricted to non-commercial builds (e.g., cloned reference voice clips).
    NonCommercialOnly,
    /// Cleared for commercial distribution builds.
    CommercialCleared,
}

/// Resolution policy applied when a requested asset is absent from the offline mirror.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MirrorResolutionMode {
    /// Emit a deterministic procedural SVG/gradient placeholder so offline previews keep running.
    ProceduralFallback,
    /// Fail immediately with [`AssetPipelineError::MissingOfflineAsset`] for release packaging.
    FailClosed,
}

/// Single content-addressed entry in [`LocalMirrorManifest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MirrorAssetEntry {
    /// Stable logical asset key (e.g. `art.belobog.cocolia.phase2`).
    pub asset_id: String,
    /// Asset category.
    pub kind: AssetKind,
    /// Lowercase 64-character SHA-256 hex digest.
    pub sha256: String,
    /// Byte length of the mirrored payload.
    pub byte_len: u64,
    /// Repo-relative logical path used for pointer manifests and packing.
    pub logical_path: String,
    /// MIME type string (e.g. `image/png`, `audio/wav`, `audio/ogg`).
    pub mime_type: String,
    /// Optional sample rate in Hz for audio assets.
    pub sample_rate_hz: Option<u32>,
    /// Optional `[width, height]` pixel dimensions for visual assets.
    pub dimensions: Option<[u32; 2]>,
    /// Licensing tag attached to this payload.
    pub license_tag: LicenseTag,
}

impl MirrorAssetEntry {
    /// Computes the content-addressed mirror path `<mirror_root>/sha256/<prefix>/<sha256>`.
    #[must_use]
    pub fn content_addressed_path(&self, mirror_root: &str) -> String {
        let root = mirror_root.trim_end_matches('/');
        let prefix = if self.sha256.len() >= 2 && self.sha256.is_char_boundary(2) {
            &self.sha256[..2]
        } else {
            "00"
        };
        format!("{root}/sha256/{prefix}/{}", self.sha256)
    }
}

/// Deterministic placeholder generated when offline media is absent in fallback mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralPlaceholder {
    /// Requested logical asset identifier.
    pub asset_id: String,
    /// Requested asset category.
    pub kind: AssetKind,
    /// Inline SVG vector markup for visual asset kinds; `None` for audio kinds.
    pub svg_markup: Option<String>,
    /// Deterministic hex color stops defining the placeholder gradient palette.
    pub gradient_stops: Vec<String>,
    /// Short 16-hex deterministic seed derived from SHA-256 of the asset identifier.
    pub seed_hex: String,
    /// Human-readable label shown inside fallback UI/preview panes.
    pub fallback_label: String,
}

/// Result of resolving an asset ID against [`LocalMirrorManifest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ResolvedMirrorAsset {
    /// Asset was located in the offline mirror (and hash-verified when payload bytes were passed).
    Found {
        /// Matched manifest entry.
        entry: MirrorAssetEntry,
        /// Content-addressed local mirror path.
        mirror_path: String,
        /// `true` when raw payload bytes were supplied and matched `entry.sha256`.
        hash_verified_bytes: bool,
    },
    /// Asset was absent and replaced by a deterministic procedural placeholder.
    Fallback {
        /// Generated deterministic placeholder descriptor.
        placeholder: ProceduralPlaceholder,
        /// Diagnostic note explaining why fallback triggered.
        reason: String,
    },
}

/// Content-addressed local mirror manifest indexed by logical `asset_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalMirrorManifest {
    /// Manifest format version.
    pub schema_version: u32,
    /// Relative root directory of the offline mirror (e.g. `local_mirror`).
    pub mirror_root: String,
    /// Sorted map of logical `asset_id` -> [`MirrorAssetEntry`].
    pub entries: BTreeMap<String, MirrorAssetEntry>,
}

impl LocalMirrorManifest {
    /// Creates an empty manifest rooted at `mirror_root`.
    pub fn new(mirror_root: impl Into<String>) -> Result<Self, AssetPipelineError> {
        let root = mirror_root.into();
        let trimmed = root.trim_end_matches('/');
        validate_relative_path(trimmed)?;
        Ok(Self {
            schema_version: MIRROR_SCHEMA_VERSION,
            mirror_root: trimmed.to_owned(),
            entries: BTreeMap::new(),
        })
    }

    /// Validates and registers a content-addressed asset entry.
    pub fn register(&mut self, entry: MirrorAssetEntry) -> Result<(), AssetPipelineError> {
        validate_sha256_hex(&entry.asset_id, &entry.sha256)?;
        validate_relative_path(&entry.logical_path)?;
        if self.entries.contains_key(&entry.asset_id) {
            return Err(AssetPipelineError::DuplicateAssetEntry {
                asset_id: entry.asset_id,
            });
        }
        self.entries.insert(entry.asset_id.clone(), entry);
        Ok(())
    }

    /// Looks up an entry by logical ID.
    #[must_use]
    pub fn get(&self, asset_id: &str) -> Option<&MirrorAssetEntry> {
        self.entries.get(asset_id)
    }

    /// Returns all entries matching `kind`, sorted by `asset_id`.
    #[must_use]
    pub fn entries_by_kind(&self, kind: AssetKind) -> Vec<&MirrorAssetEntry> {
        self.entries
            .values()
            .filter(|entry| entry.kind == kind)
            .collect()
    }

    /// Sum of declared payload bytes across all registered entries (including duplicates).
    #[must_use]
    pub fn total_bytes(&self) -> u64 {
        self.entries
            .values()
            .map(|e| e.byte_len)
            .fold(0_u64, u64::saturating_add)
    }

    /// Count of distinct SHA-256 digests stored in the manifest.
    #[must_use]
    pub fn unique_digest_count(&self) -> usize {
        self.entries
            .values()
            .map(|e| e.sha256.as_str())
            .collect::<BTreeSet<_>>()
            .len()
    }

    /// Resolves an offline asset using the configured [`MirrorResolutionMode`].
    ///
    /// If `expected_sha256` is supplied it is validated and checked against the registered
    /// entry. If `actual_bytes` is supplied its SHA-256 digest is verified against the entry.
    pub fn resolve(
        &self,
        asset_id: &str,
        kind: AssetKind,
        expected_sha256: Option<&str>,
        mode: MirrorResolutionMode,
        actual_bytes: Option<&[u8]>,
    ) -> Result<ResolvedMirrorAsset, AssetPipelineError> {
        if let Some(expected) = expected_sha256 {
            validate_sha256_hex(asset_id, expected)?;
        }

        match self.entries.get(asset_id) {
            Some(entry) => {
                if let Some(expected) = expected_sha256
                    && entry.sha256 != expected
                {
                    return Err(AssetPipelineError::Sha256Mismatch {
                        asset_id: asset_id.to_owned(),
                        expected: expected.to_owned(),
                        actual: entry.sha256.clone(),
                    });
                }

                let hash_verified_bytes = if let Some(bytes) = actual_bytes {
                    let computed = sha256_hex(bytes);
                    if computed != entry.sha256 {
                        return Err(AssetPipelineError::Sha256Mismatch {
                            asset_id: asset_id.to_owned(),
                            expected: entry.sha256.clone(),
                            actual: computed,
                        });
                    }
                    true
                } else {
                    false
                };

                let mirror_path = entry.content_addressed_path(&self.mirror_root);
                Ok(ResolvedMirrorAsset::Found {
                    entry: entry.clone(),
                    mirror_path,
                    hash_verified_bytes,
                })
            }
            None => match mode {
                MirrorResolutionMode::FailClosed => {
                    let expected_label = expected_sha256.unwrap_or("unspecified").to_owned();
                    let mirror_path = expected_sha256.map_or_else(
                        || format!("{}/sha256/missing/{asset_id}", self.mirror_root),
                        |sha| format!("{}/sha256/{}/{sha}", self.mirror_root, &sha[..2]),
                    );
                    Err(AssetPipelineError::MissingOfflineAsset {
                        asset_id: asset_id.to_owned(),
                        expected_sha256: expected_label,
                        mirror_path,
                    })
                }
                MirrorResolutionMode::ProceduralFallback => {
                    let placeholder = build_procedural_placeholder(asset_id, kind);
                    Ok(ResolvedMirrorAsset::Fallback {
                        placeholder,
                        reason: format!("asset `{asset_id}` absent from local mirror"),
                    })
                }
            },
        }
    }

    /// Builds a deterministic sample manifest covering art CGs, portraits, keyframes,
    /// 24 kHz voice WAVs, HOYO-MiX OST stems, hosiery masks, and foil normal maps.
    #[must_use]
    pub fn sample_offline_catalog() -> Self {
        let mut manifest = Self {
            schema_version: MIRROR_SCHEMA_VERSION,
            mirror_root: "local_mirror".to_owned(),
            entries: BTreeMap::new(),
        };

        type SampleRow = (
            &'static str,
            AssetKind,
            &'static str,
            &'static str,
            u64,
            Option<u32>,
            Option<[u32; 2]>,
            LicenseTag,
        );
        let samples: &[SampleRow] = &[
            (
                "art.belobog.cocolia.phase2",
                AssetKind::CardArtCg,
                "local_mirror/art/belobog_cocolia_phase2.png",
                "image/png",
                4_194_304,
                None,
                Some([2048, 2864]),
                LicenseTag::CommercialCleared,
            ),
            (
                "art.astral.stelle.preservation",
                AssetKind::CardArtCg,
                "local_mirror/art/astral_stelle_preservation.png",
                "image/png",
                3_670_016,
                None,
                Some([2048, 2864]),
                LicenseTag::CommercialCleared,
            ),
            (
                "portrait.stelle.deadpan",
                AssetKind::CharacterPortrait,
                "local_mirror/portraits/stelle_deadpan.png",
                "image/png",
                524_288,
                None,
                Some([512, 512]),
                LicenseTag::CommercialCleared,
            ),
            (
                "portrait.cocolia.mother_of_deception",
                AssetKind::CharacterPortrait,
                "local_mirror/portraits/cocolia_mother_of_deception.png",
                "image/png",
                655_360,
                None,
                Some([512, 512]),
                LicenseTag::CommercialCleared,
            ),
            (
                "keyframe.belobog.wildfire_drop",
                AssetKind::Keyframe,
                "local_mirror/keyframes/belobog_wildfire_drop.png",
                "image/png",
                1_572_864,
                None,
                Some([1920, 1080]),
                LicenseTag::CommercialCleared,
            ),
            (
                "voice.stelle.ult_lance_24k",
                AssetKind::VoiceWav24k,
                "local_mirror/audio/voice/stelle_ult_lance_24k.wav",
                "audio/wav",
                288_044,
                Some(24_000),
                None,
                LicenseTag::NonCommercialOnly,
            ),
            (
                "voice.cocolia.phase2_decree_24k",
                AssetKind::VoiceWav24k,
                "local_mirror/audio/voice/cocolia_phase2_decree_24k.wav",
                "audio/wav",
                384_044,
                Some(24_000),
                None,
                LicenseTag::NonCommercialOnly,
            ),
            (
                "ost.belobog.cocolia.phase1_strings",
                AssetKind::OstStem,
                "local_mirror/audio/ost/belobog_cocolia_phase1_strings.ogg",
                "audio/ogg",
                6_291_456,
                Some(48_000),
                None,
                LicenseTag::CommercialCleared,
            ),
            (
                "ost.belobog.wildfire.vocal_drop",
                AssetKind::OstStem,
                "local_mirror/audio/ost/belobog_wildfire_vocal_drop.ogg",
                "audio/ogg",
                8_388_608,
                Some(48_000),
                None,
                LicenseTag::CommercialCleared,
            ),
            (
                "mat.hosiery.sheer_20d_alpha",
                AssetKind::HosieryMask,
                "local_mirror/materials/hosiery/sheer_20d_alpha.png",
                "image/png",
                262_144,
                None,
                Some([1024, 1024]),
                LicenseTag::FirstPartyProcedural,
            ),
            (
                "mat.hosiery.fishnet_micro_alpha",
                AssetKind::HosieryMask,
                "local_mirror/materials/hosiery/fishnet_micro_alpha.png",
                "image/png",
                262_144,
                None,
                Some([1024, 1024]),
                LicenseTag::FirstPartyProcedural,
            ),
            (
                "mat.foil.anisotropic_grating",
                AssetKind::FoilNormalMap,
                "local_mirror/materials/foil/anisotropic_grating.png",
                "image/png",
                1_048_576,
                None,
                Some([1024, 1024]),
                LicenseTag::FirstPartyProcedural,
            ),
        ];

        for (id, kind, path, mime, bytes, rate, dims, license) in samples {
            let entry = MirrorAssetEntry {
                asset_id: (*id).to_owned(),
                kind: *kind,
                sha256: sha256_hex(id.as_bytes()),
                byte_len: *bytes,
                logical_path: (*path).to_owned(),
                mime_type: (*mime).to_owned(),
                sample_rate_hz: *rate,
                dimensions: *dims,
                license_tag: *license,
            };
            manifest.entries.insert(entry.asset_id.clone(), entry);
        }

        manifest
    }
}

/// Validates that `digest` is exactly 64 lowercase hexadecimal ASCII characters.
pub fn validate_sha256_hex(asset_id: &str, digest: &str) -> Result<(), AssetPipelineError> {
    let valid = digest.len() == 64
        && digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !valid {
        return Err(AssetPipelineError::InvalidSha256 {
            asset_id: asset_id.to_owned(),
            value: digest.to_owned(),
        });
    }
    Ok(())
}

/// Validates that a relative path contains no absolute prefix, parent traversal,
/// alternate separators, control characters, URL schemes, or encoded spoofing.
pub fn validate_relative_path(path: &str) -> Result<(), AssetPipelineError> {
    if path.is_empty() {
        return Err(AssetPipelineError::InvalidPath {
            path: path.to_owned(),
            reason: "path cannot be empty".to_owned(),
        });
    }
    if ef_core::spoiler_norm::has_forbidden_percent_encoding(path) {
        return Err(AssetPipelineError::InvalidPath {
            path: path.to_owned(),
            reason: "percent-encoded traversal or NUL sequence is forbidden".to_owned(),
        });
    }

    validate_single_relative_path(path, path)?;

    let mut current = path.to_owned();
    for _ in 0..4 {
        let next = decode_percent_once(&current);
        if next == current {
            break;
        }
        validate_single_relative_path(path, &next)?;
        current = next;
    }
    if decode_percent_once(&current) != current {
        return Err(AssetPipelineError::InvalidPath {
            path: path.to_owned(),
            reason: "excessive nested percent-encoding is forbidden".to_owned(),
        });
    }
    Ok(())
}

fn validate_single_relative_path(
    original_path: &str,
    candidate: &str,
) -> Result<(), AssetPipelineError> {
    let lower = candidate.to_ascii_lowercase();
    if lower.contains("://")
        || lower.starts_with("data:")
        || lower.starts_with("blob:")
        || lower.starts_with("file:")
        || lower.starts_with("javascript:")
    {
        return Err(AssetPipelineError::InvalidPath {
            path: original_path.to_owned(),
            reason: "URI scheme is forbidden in relative mirror path".to_owned(),
        });
    }
    if candidate.starts_with('/')
        || candidate
            .chars()
            .any(ef_core::spoiler_norm::is_control_or_invisible_char)
        || candidate.chars().any(|c| {
            matches!(
                c,
                '\\' | '\u{2044}'
                    | '\u{2215}'
                    | '\u{2216}'
                    | '\u{29F5}'
                    | '\u{FE68}'
                    | '\u{FF0F}'
                    | '\u{FF3C}'
            )
        })
    {
        return Err(AssetPipelineError::InvalidPath {
            path: original_path.to_owned(),
            reason: "path must be a normalized relative POSIX path".to_owned(),
        });
    }
    for (idx, seg) in candidate.split('/').enumerate() {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(AssetPipelineError::InvalidPath {
                path: original_path.to_owned(),
                reason: "parent, current, or empty path segment is forbidden".to_owned(),
            });
        }
        if idx == 0 && seg.contains(':') {
            return Err(AssetPipelineError::InvalidPath {
                path: original_path.to_owned(),
                reason: "drive-letter or URI scheme prefix is forbidden".to_owned(),
            });
        }
    }
    Ok(())
}

fn decode_percent_once(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

const fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Builds a deterministic procedural SVG/gradient placeholder from an asset ID and kind.
#[must_use]
pub fn build_procedural_placeholder(asset_id: &str, kind: AssetKind) -> ProceduralPlaceholder {
    let digest = sha256_hex(asset_id.as_bytes());
    let seed_hex = digest[..16].to_owned();
    let c1 = format!("#{}", &digest[0..6]);
    let c2 = format!("#{}", &digest[6..12]);
    let c3 = format!("#{}", &digest[12..18]);
    let gradient_stops = vec![c1.clone(), c2.clone(), c3];
    let svg_markup = match kind {
        AssetKind::CardArtCg
        | AssetKind::CharacterPortrait
        | AssetKind::Keyframe
        | AssetKind::HosieryMask
        | AssetKind::FoilNormalMap => Some(format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 256 356\" data-seed=\"{seed_hex}\">\
<defs><linearGradient id=\"g\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\">\
<stop offset=\"0%\" stop-color=\"{c1}\"/><stop offset=\"100%\" stop-color=\"{c2}\"/>\
</linearGradient></defs>\
<rect width=\"256\" height=\"356\" rx=\"16\" fill=\"url(#g)\"/>\
<text x=\"128\" y=\"182\" text-anchor=\"middle\" fill=\"#f5f7fa\" font-family=\"sans-serif\" font-size=\"11\">{}</text>\
</svg>",
            kind.pack_slug()
        )),
        AssetKind::VoiceWav24k | AssetKind::OstStem => None,
    };

    ProceduralPlaceholder {
        asset_id: asset_id.to_owned(),
        kind,
        svg_markup,
        gradient_stops,
        seed_hex,
        fallback_label: format!("procedural:{}:{asset_id}", kind.pack_slug()),
    }
}

/// Canonical FIPS 180-4 SHA-256 hex digest re-exported from `ef-core`.
pub use ef_core::digest::sha256_hex;
