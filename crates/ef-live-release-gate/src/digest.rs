//! Deterministic FNV-1a 64-bit and FIPS 180-4 SHA-256 digest signing helpers.

use ef_release_packager::sha256_hex;
use serde::{Deserialize, Serialize};

/// Canonical FNV-1a 64-bit offset basis.
pub const FNV1A_64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// Canonical FNV-1a 64-bit prime multiplier.
pub const FNV1A_64_PRIME: u64 = 0x0000_0100_0000_01b3;

/// Signature algorithm identifier recorded on every signed release scorecard.
pub const SCORECARD_SIGNATURE_ALGORITHM: &str = "sha256+fnv1a64";

/// Computes a deterministic 64-bit FNV-1a digest over `bytes`.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = FNV1A_64_OFFSET_BASIS;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV1A_64_PRIME);
    }
    hash
}

/// Computes a lowercase 16-character hexadecimal FNV-1a 64-bit digest over `bytes`.
#[must_use]
pub fn fnv1a_64_hex(bytes: &[u8]) -> String {
    format!("{:016x}", fnv1a_64(bytes))
}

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
