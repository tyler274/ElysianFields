//! Offline content-addressed mirror integrity verifier and strict
//! `DistributionProfile::Commercial` licensing gate blocking
//! `LicenseTag::NonCommercialOnly` `.ogg`/art assets while routing audio
//! fallbacks to `CANONICAL_NARRATOR_VOICE_ID`.
//!
//! Pure-Rust, offline-only, `#![forbid(unsafe_code)]`, `wasm32`-clean, and
//! strictly pure ASCII. Reuses `ef_core::digest::fnv1a_64`, `crate::mirror::sha256_hex`,
//! `LicenseTag`, and `DistributionProfile`.

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};

use crate::audio::{CANONICAL_NARRATOR_VOICE_ID, DistributionProfile};
use crate::mirror::{LicenseTag, sha256_hex};

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const MIRROR_COMMERCIAL_GATE_KANI_HARNESS_COUNT: usize = 2;

/// Clean-room procedural placeholder identifier emitted when a commercial art asset is gated.
pub const COMMERCIAL_ART_FALLBACK_ID: &str = "procedural-cleanroom-art-fallback";

/// Decision emitted by the pure scalar mirror integrity and licensing gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MirrorGateOutcome {
    /// Digest verified and asset license is cleared for the active distribution profile.
    AllowedDirect,
    /// Asset hash did not match expected content digest (fail-closed rejection).
    RejectedHashMismatch,
    /// `NonCommercialOnly` asset blocked under `Commercial`; routed to safe fallback.
    CommercialFallbackRerouted,
}

/// Pure scalar mirror integrity and licensing check used by zero-escape Kani proofs.
///
/// Enforces:
/// 1. Any hash mismatch fails closed immediately with `RejectedHashMismatch`.
/// 2. Under `DistributionProfile::Commercial`, `LicenseTag::NonCommercialOnly`
///    is never allowed directly (`CommercialFallbackRerouted`).
#[must_use]
pub const fn check_mirror_gate_pure(
    profile: DistributionProfile,
    license: LicenseTag,
    hash_matches: bool,
) -> MirrorGateOutcome {
    if !hash_matches {
        return MirrorGateOutcome::RejectedHashMismatch;
    }
    if matches!(profile, DistributionProfile::Commercial)
        && matches!(license, LicenseTag::NonCommercialOnly)
    {
        return MirrorGateOutcome::CommercialFallbackRerouted;
    }
    MirrorGateOutcome::AllowedDirect
}

/// Input asset record verified against offline content-addressed mirror bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MirrorGateAssetInput {
    /// Stable logical asset key (e.g. `"voice.stelle.ogg"` or `"art.card.001"`).
    pub asset_id: String,
    /// True for audio/voice assets routed to `CANONICAL_NARRATOR_VOICE_ID` on fallback.
    pub is_audio_asset: bool,
    /// Declared licensing tier.
    pub license_tag: LicenseTag,
    /// Expected lowercase 64-char FIPS 180-4 SHA-256 hex digest.
    pub expected_sha256_hex: String,
}

/// Resolution result returned by [`verify_and_gate_mirror_asset`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MirrorGateDecision {
    /// Evaluated logical asset identifier.
    pub asset_id: String,
    /// Distribution profile evaluated.
    pub profile: DistributionProfile,
    /// Gate decision outcome.
    pub outcome: MirrorGateOutcome,
    /// Measured SHA-256 hex digest of the offline payload bytes.
    pub actual_sha256_hex: String,
    /// Resolved target reference (`asset_id`, `CANONICAL_NARRATOR_VOICE_ID`, or
    /// `COMMERCIAL_ART_FALLBACK_ID`; `None` on hash mismatch).
    pub resolved_target: Option<String>,
    /// True when the original asset is allowed directly under `profile`.
    pub direct_asset_allowed: bool,
    /// Deterministic 16-hex FNV-1a digest reusing `ef_core::digest::fnv1a_64`.
    pub decision_digest_hex: String,
}

/// Verifies offline payload bytes against canonical lowercase `asset.expected_sha256_hex`
/// (matching [`crate::validate_sha256_hex`]) and enforces `DistributionProfile::Commercial`
/// isolation on `LicenseTag::NonCommercialOnly`.
#[must_use]
pub fn verify_and_gate_mirror_asset(
    asset: &MirrorGateAssetInput,
    payload_bytes: &[u8],
    profile: DistributionProfile,
) -> MirrorGateDecision {
    let actual_sha256_hex = sha256_hex(payload_bytes);
    let expected_trimmed = asset.expected_sha256_hex.trim();
    let hash_matches = crate::mirror::validate_sha256_hex(&asset.asset_id, expected_trimmed)
        .is_ok()
        && actual_sha256_hex == expected_trimmed;

    let outcome = check_mirror_gate_pure(profile, asset.license_tag, hash_matches);
    let (resolved_target, direct_asset_allowed) = match outcome {
        MirrorGateOutcome::AllowedDirect => (Some(asset.asset_id.clone()), true),
        MirrorGateOutcome::RejectedHashMismatch => (None, false),
        MirrorGateOutcome::CommercialFallbackRerouted => {
            let fb = if asset.is_audio_asset {
                CANONICAL_NARRATOR_VOICE_ID
            } else {
                COMMERCIAL_ART_FALLBACK_ID
            };
            (Some(fb.to_owned()), false)
        }
    };

    let target_str = resolved_target.as_deref().unwrap_or("REJECTED");
    let digest_buf = format!(
        "MIRROR-GATE:{}:{:?}:{:?}:{actual_sha256_hex}:{target_str}",
        asset.asset_id, profile, outcome
    );
    let decision_digest_hex = format!("{:016x}", fnv1a_64(digest_buf.as_bytes()));

    MirrorGateDecision {
        asset_id: asset.asset_id.clone(),
        profile,
        outcome,
        actual_sha256_hex,
        resolved_target,
        direct_asset_allowed,
        decision_digest_hex,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: Commercial profile never allows a `NonCommercialOnly` mirror asset.
    #[kani::proof]
    fn proof_commercial_never_allows_non_commercial_mirror_asset() {
        let hash_matches: bool = kani::any();
        let outcome = check_mirror_gate_pure(
            DistributionProfile::Commercial,
            LicenseTag::NonCommercialOnly,
            hash_matches,
        );
        assert_ne!(outcome, MirrorGateOutcome::AllowedDirect);
    }

    /// Zero-escape proof: any hash mismatch always fails closed.
    #[kani::proof]
    fn proof_hash_mismatch_always_fails_closed() {
        let commercial: bool = kani::any();
        let lic_idx: u8 = kani::any();
        let profile = if commercial {
            DistributionProfile::Commercial
        } else {
            DistributionProfile::NonCommercial
        };
        let license = match lic_idx % 3 {
            0 => LicenseTag::FirstPartyProcedural,
            1 => LicenseTag::NonCommercialOnly,
            _ => LicenseTag::CommercialCleared,
        };
        let outcome = check_mirror_gate_pure(profile, license, false);
        assert_eq!(outcome, MirrorGateOutcome::RejectedHashMismatch);
    }
}
