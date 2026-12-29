//! Deterministic FNV-1a 64-bit and FIPS 180-4 SHA-256 digest signing helpers.

use ef_release_packager::sha256_hex;
use serde::{Deserialize, Serialize};

/// Canonical FNV-1a 64-bit offset basis.
pub const FNV1A_64_OFFSET_BASIS: u64 = ef_core::digest::FNV1A_OFFSET_BASIS_64;

/// Canonical FNV-1a 64-bit prime multiplier.
pub const FNV1A_64_PRIME: u64 = ef_core::digest::FNV1A_PRIME_64;

/// Signature algorithm identifier recorded on every signed release scorecard.
pub const SCORECARD_SIGNATURE_ALGORITHM: &str = "sha256+fnv1a64";

/// Canonical 64-bit FNV-1a digest helpers re-exported from `ef-core`.
pub use ef_core::digest::{fnv1a_64, fnv1a_64_hex};

/// Dual-hash deterministic signature binding a release scorecard payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScorecardSignature {
    /// Signature algorithm tag (`"sha256+fnv1a64"`).
    pub algorithm: String,
    /// Release version bound into the signature.
    pub release_version: String,
    /// Lowercase 16-hex FNV-1a 64-bit digest of the canonical payload bytes.
    pub payload_fnv1a64_hex: String,
    /// Lowercase 64-hex FIPS 180-4 SHA-256 digest of the canonical payload bytes.
    pub payload_sha256_hex: String,
}

/// Computes a [`ScorecardSignature`] over canonical serialized scorecard bytes.
#[must_use]
pub fn compute_scorecard_signature(
    release_version: &str,
    canonical_payload: &[u8],
) -> ScorecardSignature {
    ScorecardSignature {
        algorithm: SCORECARD_SIGNATURE_ALGORITHM.to_owned(),
        release_version: release_version.to_owned(),
        payload_fnv1a64_hex: fnv1a_64_hex(canonical_payload),
        payload_sha256_hex: sha256_hex(canonical_payload),
    }
}
