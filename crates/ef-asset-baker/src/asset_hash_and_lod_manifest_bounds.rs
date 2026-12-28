//! SHA-256 lowercase hex digest format validation, monotonic LOD mesh triangle
//! budget verification, and overflow-safe manifest byte-size accounting.
//!
//! Zero-Bevy, `#![forbid(unsafe_code)]`, pure integer, zero floats, zero
//! `HashMap`/`HashSet`/`std::time`/`rand`, `wasm32`-clean, and pure ASCII.
//! Reuses `ef_core::digest::fnv1a_64`.

#![forbid(unsafe_code)]

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Exact required character length of a lowercase SHA-256 hexadecimal digest.
pub const SHA256_HEX_LEN: usize = 64;

/// Maximum permitted triangle count on any baked LOD level.
pub const MAX_LOD_TRIS_CEILING: u32 = 250_000;

/// Maximum number of LOD levels permitted in a single asset chain.
pub const MAX_LOD_LEVELS: usize = 5;

/// Global hard ceiling on total baked manifest payload bytes (`512 MiB`).
pub const MAX_MANIFEST_TOTAL_BYTES: u64 = 512 * 1024 * 1024;

/// Fail-closed validation errors returned by asset hash and LOD manifest guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum AssetManifestBoundsError {
    #[error("sha256 hex length {len} must be exactly {SHA256_HEX_LEN}")]
    InvalidSha256Length { len: usize },
    #[error("sha256 digest contains invalid non-lowercase-hex byte {byte:#x}")]
    InvalidSha256Byte { byte: u8 },
    #[error("LOD chain must contain 1..={MAX_LOD_LEVELS} levels (got {count})")]
    InvalidLodLevelCount { count: usize },
    #[error("LOD triangle count {tris} exceeds ceiling {MAX_LOD_TRIS_CEILING}")]
    LodTrisExceedCeiling { tris: u32 },
    #[error("LOD triangle count increased from {prev_tris} to {next_tris}")]
    LodNotMonotonic { prev_tris: u32, next_tris: u32 },
    #[error("manifest byte total overflowed u64")]
    ByteTotalOverflow,
    #[error("manifest byte total {attempted} exceeds cap {cap}")]
    ByteTotalExceedsCap { attempted: u64, cap: u64 },
}

/// Returns `true` strictly for lowercase ASCII hexadecimal digits (`0-9`, `a-f`).
#[must_use]
pub const fn is_lower_hex_byte_pure(byte: u8) -> bool {
    matches!(byte, b'0'..=b'9' | b'a'..=b'f')
}

/// Validates exact 64-character lowercase ASCII hexadecimal SHA-256 format.
///
/// # Errors
///
/// Fails closed on wrong length, uppercase `A-F`, whitespace, or non-hex bytes.
pub fn validate_sha256_lower_hex(raw: &str) -> Result<&str, AssetManifestBoundsError> {
    let bytes = raw.as_bytes();
    if bytes.len() != SHA256_HEX_LEN {
        return Err(AssetManifestBoundsError::InvalidSha256Length { len: bytes.len() });
    }
    for &b in bytes {
        if !is_lower_hex_byte_pure(b) {
            return Err(AssetManifestBoundsError::InvalidSha256Byte { byte: b });
        }
    }
    Ok(raw)
}

/// Clamps any raw triangle count strictly into `0..=MAX_LOD_TRIS_CEILING`.
#[must_use]
pub const fn clamp_lod_tris_pure(raw_tris: u32) -> u32 {
    if raw_tris > MAX_LOD_TRIS_CEILING {
        MAX_LOD_TRIS_CEILING
    } else {
        raw_tris
    }
}

/// Pure monotonic step check between consecutive LOD triangle budgets.
#[must_use]
pub const fn is_lod_chain_monotonic_pure(prev_tris: u32, next_tris: u32) -> bool {
    prev_tris <= MAX_LOD_TRIS_CEILING && next_tris <= prev_tris
}

/// Validates a non-empty LOD triangle chain (`1..=5` levels, capped, non-increasing).
///
/// # Errors
///
/// Fails closed on empty/oversized chains, ceiling violations, or increasing tri counts.
pub fn validate_lod_tris_chain(tris: &[u32]) -> Result<(), AssetManifestBoundsError> {
    if tris.is_empty() || tris.len() > MAX_LOD_LEVELS {
        return Err(AssetManifestBoundsError::InvalidLodLevelCount { count: tris.len() });
    }
    for (idx, &count) in tris.iter().enumerate() {
        if count > MAX_LOD_TRIS_CEILING {
            return Err(AssetManifestBoundsError::LodTrisExceedCeiling { tris: count });
        }
        if idx > 0 && count > tris[idx - 1] {
            return Err(AssetManifestBoundsError::LodNotMonotonic {
                prev_tris: tris[idx - 1],
                next_tris: count,
            });
        }
    }
    Ok(())
}

/// Overflow-safe accumulator enforcing `current + add_bytes <= min(cap, MAX_MANIFEST_TOTAL_BYTES)`.
///
/// # Errors
///
/// Fails closed on `u64` overflow or cap exceedance.
pub const fn checked_accumulate_bytes_pure(
    current: u64,
    add_bytes: u64,
    cap: u64,
) -> Result<u64, AssetManifestBoundsError> {
    let eff_cap = if cap < MAX_MANIFEST_TOTAL_BYTES {
        cap
    } else {
        MAX_MANIFEST_TOTAL_BYTES
    };
    let Some(next) = current.checked_add(add_bytes) else {
        return Err(AssetManifestBoundsError::ByteTotalOverflow);
    };
    if next > eff_cap {
        return Err(AssetManifestBoundsError::ByteTotalExceedsCap {
            attempted: next,
            cap: eff_cap,
        });
    }
    Ok(next)
}

/// Compact validated manifest record for a baked asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BakedManifestAsset {
    pub asset_id: String,
    pub sha256_hex: String,
    pub byte_size: u64,
    pub lod_tris: Vec<u32>,
}

/// Validates every entry's SHA-256 format, LOD chain monotonicity, and total
/// manifest byte budget (overflow-safe). Returns exact total byte size.
///
/// # Errors
///
/// Fails closed on the first invalid digest, LOD chain, overflow, or cap breach.
pub fn validate_manifest_entries(
    entries: &[BakedManifestAsset],
    cap_bytes: u64,
) -> Result<u64, AssetManifestBoundsError> {
    let mut total: u64 = 0;
    for entry in entries {
        let _ = validate_sha256_lower_hex(&entry.sha256_hex)?;
        validate_lod_tris_chain(&entry.lod_tris)?;
        total = checked_accumulate_bytes_pure(total, entry.byte_size, cap_bytes)?;
    }
    Ok(total)
}

/// Computes a deterministic digest over manifest entries reusing `ef_core::digest::fnv1a_64`.
#[must_use]
pub fn digest_manifest_assets(entries: &[BakedManifestAsset]) -> u64 {
    let mut bytes = Vec::new();
    for e in entries {
        bytes.extend_from_slice(e.asset_id.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(e.sha256_hex.as_bytes());
        bytes.extend_from_slice(&e.byte_size.to_le_bytes());
        for &tris in &e.lod_tris {
            bytes.extend_from_slice(&tris.to_le_bytes());
        }
        bytes.push(0xff);
    }
    fnv1a_64(&bytes)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_lower_hex_and_lod_chain_monotonic() {
        let b: u8 = kani::any();
        let is_hex = is_lower_hex_byte_pure(b);
        if (b'A'..=b'F').contains(&b) {
            assert!(!is_hex);
        }
        assert_eq!(is_hex, b.is_ascii_digit() || (b'a'..=b'f').contains(&b));

        let prev: u32 = kani::any();
        let next: u32 = kani::any();
        let ok = is_lod_chain_monotonic_pure(prev, next);
        assert_eq!(ok, prev <= MAX_LOD_TRIS_CEILING && next <= prev);
        assert!(clamp_lod_tris_pure(prev) <= MAX_LOD_TRIS_CEILING);
    }

    #[kani::proof]
    fn kani_manifest_byte_accumulation_overflow_safe() {
        let cur: u64 = kani::any();
        let add: u64 = kani::any();
        let cap: u64 = kani::any();
        let eff_cap = if cap < MAX_MANIFEST_TOTAL_BYTES {
            cap
        } else {
            MAX_MANIFEST_TOTAL_BYTES
        };
        let res = checked_accumulate_bytes_pure(cur, add, cap);
        match cur.checked_add(add) {
            None => assert!(matches!(
                res,
                Err(AssetManifestBoundsError::ByteTotalOverflow)
            )),
            Some(sum) if sum > eff_cap => assert!(matches!(
                res,
                Err(AssetManifestBoundsError::ByteTotalExceedsCap { .. })
            )),
            Some(sum) => assert_eq!(res, Ok(sum)),
        }
    }
}
