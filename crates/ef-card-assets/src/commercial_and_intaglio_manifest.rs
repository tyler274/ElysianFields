//! Card-asset generation prompt manifest enforcing `Commercial` fail-closed licensing
//! (with narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e`), optical
//! Intaglio/Reverse-Intaglio/Essex-Crystal prompt tag validation, and Book 1-4B Spoiler
//! Firewall scrubbing via `ef_core::spoiler_norm`.
//!
//! Pure-Rust, deterministic, `serde`-serializable, `#![forbid(unsafe_code)]`, and `wasm32`-clean.

use ef_core::digest::fnv1a_64;
use ef_core::spoiler_norm::{
    SPOILER_BOOK_5A_INDEX, has_forbidden_percent_encoding, is_control_or_invisible_char,
    scrub_gated_spoiler,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Canonical commercial-safe fallback narrator voice UUID.
pub const CANONICAL_FALLBACK_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// Distribution profile controlling license gating for card assets and voices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetDistributionMode {
    /// Strict commercial build: blocks `non_commercial_only` / wiki-cloned voices via fallback.
    #[default]
    Commercial,
    /// Personal/community non-commercial build permitting preview/cloned voices.
    NonCommercial,
}

/// Optical craftsmanship tier required for peak character card variants.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum OpticalPromptTier {
    /// Baseline card art/slab prompt.
    #[default]
    Standard,
    /// Front-table engraved intaglio optical treatment.
    FrontTableIntaglio,
    /// Reverse-pavilion refractive intaglio optical treatment.
    ReversePavilionIntaglio,
    /// Masterwork Essex crystal multi-layer optical treatment.
    EssexCrystal,
}

impl OpticalPromptTier {
    /// Required canonical lowercase prompt tags for this optical tier.
    #[must_use]
    pub const fn required_tags(self) -> &'static [&'static str] {
        match self {
            Self::Standard => &[],
            Self::FrontTableIntaglio => &["intaglio"],
            Self::ReversePavilionIntaglio => &["reverse-intaglio", "refraction"],
            Self::EssexCrystal => &["essex-crystal", "multi-layer"],
        }
    }
}

/// Errors emitted when validating optical prompt tags on a card-asset manifest entry.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ManifestPolicyError {
    /// Prompt missed a mandatory optical tag for its declared variant tier.
    #[error("asset '{asset_id}' missing required optical tag '{missing_tag}' for tier {tier:?}")]
    MissingOpticalTag {
        /// Offending asset identifier.
        asset_id: String,
        /// Declared optical tier.
        tier: OpticalPromptTier,
        /// Missing lowercase tag.
        missing_tag: &'static str,
    },
    /// Manifest identifier or voice reference failed safety validation.
    #[error("manifest field '{field}' failed path/URI safety validation: '{reason}'")]
    InvalidIdentifier {
        /// Name of the offending manifest field.
        field: &'static str,
        /// Pure-ASCII rejection reason.
        reason: &'static str,
    },
}

/// Input card-art / 3D / audio prompt manifest entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardAssetPromptEntry {
    /// Stable card asset identifier.
    pub asset_id: String,
    /// Campaign book index (`0..=4` strictly gated; `>= 5` Book 5A post-reveal).
    pub book_index: u8,
    /// Optical craftsmanship tier.
    pub optical_tier: OpticalPromptTier,
    /// Raw generation prompt or caption text.
    pub prompt_text: String,
    /// Requested voice reference ID (e.g. wiki clone or OmniVoice design ID).
    pub voice_ref_id: String,
    /// `true` when this voice/asset is restricted to non-commercial builds.
    pub non_commercial_only: bool,
    /// Configured fallback voice reference (replaced with canonical UUID if empty).
    pub fallback_voice_ref: String,
}

/// Resolved, license-checked, and spoiler-scrubbed manifest entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidatedCardAssetEntry {
    /// Stable card asset identifier.
    pub asset_id: String,
    /// Campaign book index.
    pub book_index: u8,
    /// Optical craftsmanship tier.
    pub optical_tier: OpticalPromptTier,
    /// Prompt text after `ef_core::spoiler_norm::scrub_gated_spoiler`.
    pub scrubbed_prompt: String,
    /// Effective voice reference after commercial license gating.
    pub effective_voice_ref: String,
    /// `true` if a gated spoiler token was scrubbed.
    pub spoiler_scrubbed: bool,
    /// `true` if a non-commercial voice fell back under `Commercial`.
    pub license_fallback_applied: bool,
}

/// Deterministic validated manifest report sealed with `ef_core::digest::fnv1a_64`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetManifestBuildReport {
    /// Active distribution mode evaluated.
    pub mode: AssetDistributionMode,
    /// Canonical Book 5A threshold constant mirrored from `ef-core`.
    pub spoiler_book_5a_index: u8,
    /// Count of entries where a `non_commercial_only` voice triggered fallback.
    pub license_fallbacks_applied: usize,
    /// Count of entries scrubbed by `ef_core::spoiler_norm`.
    pub spoilers_scrubbed: usize,
    /// Resolved entries in input order.
    pub entries: Vec<ValidatedCardAssetEntry>,
    /// Deterministic 16-hex-char FNV-1a 64-bit digest.
    pub digest_hex: String,
}

/// Pure boolean license check shared between runtime and formal Kani harnesses.
#[must_use]
pub const fn is_commercial_asset_allowed(is_commercial: bool, non_commercial_only: bool) -> bool {
    !(is_commercial && non_commercial_only)
}

/// Pure length model guaranteeing fallback voice IDs are strictly non-empty.
#[must_use]
pub const fn resolve_fallback_voice_len(raw_trimmed_len: usize) -> usize {
    if raw_trimmed_len == 0 {
        CANONICAL_FALLBACK_NARRATOR_UUID.len()
    } else {
        raw_trimmed_len
    }
}

/// Resolves a non-empty fallback voice reference string, defaulting to
/// [`CANONICAL_FALLBACK_NARRATOR_UUID`] when blank.
#[must_use]
pub fn resolve_fallback_voice_ref(raw_fallback: &str) -> &str {
    let trimmed = raw_fallback.trim();
    if trimmed.is_empty() {
        CANONICAL_FALLBACK_NARRATOR_UUID
    } else {
        trimmed
    }
}

/// Validates optical prompt tags for a single manifest entry.
pub fn validate_optical_prompt_tags(
    asset_id: &str,
    tier: OpticalPromptTier,
    prompt_text: &str,
) -> Result<(), ManifestPolicyError> {
    let lower = prompt_text.to_ascii_lowercase();
    for &tag in tier.required_tags() {
        if !lower.contains(tag) {
            return Err(ManifestPolicyError::MissingOpticalTag {
                asset_id: asset_id.to_owned(),
                tier,
                missing_tag: tag,
            });
        }
    }
    Ok(())
}

fn validate_manifest_ref(
    field: &'static str,
    raw: &str,
    allow_empty: bool,
    forbid_slashes: bool,
) -> Result<(), ManifestPolicyError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        if allow_empty {
            return Ok(());
        }
        return Err(ManifestPolicyError::InvalidIdentifier {
            field,
            reason: "must not be empty",
        });
    }
    if trimmed.chars().any(is_control_or_invisible_char) {
        return Err(ManifestPolicyError::InvalidIdentifier {
            field,
            reason: "contains control or invisible/bidi character",
        });
    }
    if has_forbidden_percent_encoding(trimmed) {
        return Err(ManifestPolicyError::InvalidIdentifier {
            field,
            reason: "contains forbidden percent-encoding",
        });
    }
    if trimmed.contains("..") || trimmed.contains('\\') {
        return Err(ManifestPolicyError::InvalidIdentifier {
            field,
            reason: "contains path traversal or backslash",
        });
    }
    if forbid_slashes && trimmed.contains('/') {
        return Err(ManifestPolicyError::InvalidIdentifier {
            field,
            reason: "must not contain path separators",
        });
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("file:") || lower.starts_with("blob:") || lower.starts_with("javascript:")
    {
        return Err(ManifestPolicyError::InvalidIdentifier {
            field,
            reason: "contains forbidden URI scheme",
        });
    }
    Ok(())
}

/// Validates optical tags, enforces commercial voice licensing, and scrubs Book 1-4B
/// spoilers via `ef_core::spoiler_norm::scrub_gated_spoiler`.
pub fn validate_and_scrub_manifest(
    mode: AssetDistributionMode,
    entries: &[CardAssetPromptEntry],
) -> Result<AssetManifestBuildReport, ManifestPolicyError> {
    let is_commercial = mode == AssetDistributionMode::Commercial;
    let mut validated = Vec::with_capacity(entries.len());
    let mut license_fallbacks_applied = 0usize;
    let mut spoilers_scrubbed = 0usize;

    for entry in entries {
        validate_manifest_ref("asset_id", &entry.asset_id, false, true)?;
        validate_manifest_ref("voice_ref_id", &entry.voice_ref_id, true, false)?;
        validate_manifest_ref("fallback_voice_ref", &entry.fallback_voice_ref, true, false)?;
        validate_optical_prompt_tags(&entry.asset_id, entry.optical_tier, &entry.prompt_text)?;

        let (scrubbed_prompt, spoiler_scrubbed) =
            scrub_gated_spoiler(&entry.prompt_text, entry.book_index);
        if spoiler_scrubbed {
            spoilers_scrubbed = spoilers_scrubbed.saturating_add(1);
        }

        let allowed = is_commercial_asset_allowed(is_commercial, entry.non_commercial_only);
        let (effective_voice_ref, license_fallback_applied) =
            if !allowed || entry.voice_ref_id.trim().is_empty() {
                license_fallbacks_applied = license_fallbacks_applied.saturating_add(1);
                (
                    resolve_fallback_voice_ref(&entry.fallback_voice_ref).to_owned(),
                    true,
                )
            } else {
                (entry.voice_ref_id.trim().to_owned(), false)
            };

        validated.push(ValidatedCardAssetEntry {
            asset_id: entry.asset_id.clone(),
            book_index: entry.book_index,
            optical_tier: entry.optical_tier,
            scrubbed_prompt,
            effective_voice_ref,
            spoiler_scrubbed,
            license_fallback_applied,
        });
    }

    let mut report = AssetManifestBuildReport {
        mode,
        spoiler_book_5a_index: SPOILER_BOOK_5A_INDEX,
        license_fallbacks_applied,
        spoilers_scrubbed,
        entries: validated,
        digest_hex: String::new(),
    };
    let encoded = serde_json::to_vec(&report).unwrap_or_default();
    report.digest_hex = format!("{:016x}", fnv1a_64(&encoded));
    Ok(report)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves that `Commercial` mode never permits a `non_commercial_only` asset.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_commercial_never_permits_non_commercial_asset() {
        let is_commercial: bool = kani::any();
        let non_commercial_only: bool = kani::any();

        let allowed = is_commercial_asset_allowed(is_commercial, non_commercial_only);
        if is_commercial && non_commercial_only {
            assert!(!allowed);
        } else {
            assert!(allowed);
        }
    }

    /// Proves that every resolved fallback voice reference is strictly non-empty.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_fallback_voice_reference_always_non_empty() {
        let raw_trimmed_len: usize = kani::any();
        let resolved_len = resolve_fallback_voice_len(raw_trimmed_len);
        assert!(resolved_len > 0);
        if raw_trimmed_len == 0 {
            assert!(resolved_len == CANONICAL_FALLBACK_NARRATOR_UUID.len());
        }
    }
}
