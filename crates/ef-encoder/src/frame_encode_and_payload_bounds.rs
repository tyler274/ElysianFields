//! Bounded frame encoding, header-plus-payload overflow guards, and
//! deterministic checksum verification reusing `ef_core::digest::fnv1a_64`.
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Fixed 16-byte binary header:
/// `[0..4]` magic, `[4..6]` version LE, `[6..8]` flags LE,
/// `[8..12]` payload length LE, `[12..16]` folded 32-bit checksum LE.
pub const ENCODER_FRAME_HEADER_BYTES: usize = 16;

/// Hard ceiling for a single encoded frame payload (64 KiB).
pub const MAX_ENCODER_FRAME_PAYLOAD_BYTES: usize = 64 * 1024;

/// Hard ceiling for a complete frame including header bytes.
pub const MAX_ENCODER_FRAME_TOTAL_BYTES: usize =
    ENCODER_FRAME_HEADER_BYTES + MAX_ENCODER_FRAME_PAYLOAD_BYTES;

/// Four-byte frame magic prefix (`"EFFR"`).
pub const ENCODER_FRAME_MAGIC: [u8; 4] = *b"EFFR";

/// Supported binary frame format version.
pub const ENCODER_FRAME_VERSION: u16 = 1;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const EF_ENCODER_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by bounded frame encoding and verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameEncodeBoundsError {
    #[error("payload length {len} exceeds maximum {max} bytes")]
    PayloadTooLarge { len: usize, max: usize },
    #[error("frame header + payload length overflows usize")]
    TotalSizeOverflow,
    #[error("frame length {len} is shorter than minimum header {min} bytes")]
    FrameTooShort { len: usize, min: usize },
    #[error("invalid frame magic header")]
    InvalidMagic,
    #[error("unsupported frame version {version}")]
    UnsupportedVersion { version: u16 },
    #[error("unsupported frame flags 0x{flags:04x}")]
    UnsupportedFlags { flags: u16 },
    #[error("frame payload length mismatch: header declares {expected}, actual {actual}")]
    PayloadLengthMismatch { expected: usize, actual: usize },
    #[error("frame checksum mismatch: header 0x{expected:08x}, computed 0x{actual:08x}")]
    ChecksumMismatch { expected: u32, actual: u32 },
}

/// Clamps a raw payload length strictly within `0..=max_payload`.
#[must_use]
pub const fn clamp_payload_len_pure(payload_len: usize, max_payload: usize) -> usize {
    if payload_len <= max_payload {
        payload_len
    } else {
        max_payload
    }
}

/// Computes `header_bytes + payload_bytes` safely, failing closed (`None`) when
/// `payload_bytes > max_payload` or when addition would overflow `usize`.
#[must_use]
pub const fn checked_frame_total_bytes_pure(
    header_bytes: usize,
    payload_bytes: usize,
    max_payload: usize,
) -> Option<usize> {
    if payload_bytes > max_payload {
        return None;
    }
    header_bytes.checked_add(payload_bytes)
}

/// Exact branchless 32-bit checksum equality check.
#[must_use]
pub const fn verify_checksum_exact_pure(expected: u32, computed: u32) -> bool {
    (expected ^ computed) == 0
}

/// Computes a deterministic 32-bit folded checksum over `payload` by reusing
/// `ef_core::digest::fnv1a_64`.
#[must_use]
pub fn frame_checksum32(payload: &[u8]) -> u32 {
    let h = fnv1a_64(payload);
    (h ^ (h >> 32)) as u32
}

/// Encodes `payload` into a bounded binary frame with header metadata and checksum.
pub fn encode_bounded_frame(payload: &[u8]) -> Result<Vec<u8>, FrameEncodeBoundsError> {
    let payload_len = payload.len();
    let total_len = checked_frame_total_bytes_pure(
        ENCODER_FRAME_HEADER_BYTES,
        payload_len,
        MAX_ENCODER_FRAME_PAYLOAD_BYTES,
    )
    .ok_or({
        if payload_len > MAX_ENCODER_FRAME_PAYLOAD_BYTES {
            FrameEncodeBoundsError::PayloadTooLarge {
                len: payload_len,
                max: MAX_ENCODER_FRAME_PAYLOAD_BYTES,
            }
        } else {
            FrameEncodeBoundsError::TotalSizeOverflow
        }
    })?;

    let checksum = frame_checksum32(payload);
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&ENCODER_FRAME_MAGIC);
    out.extend_from_slice(&ENCODER_FRAME_VERSION.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&(payload_len as u32).to_le_bytes());
    out.extend_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(payload);
    Ok(out)
}

/// Validates header magic, version, bounded payload length, exact frame size,
/// and deterministic checksum, returning the borrowed payload slice.
pub fn decode_and_verify_bounded_frame(frame: &[u8]) -> Result<&[u8], FrameEncodeBoundsError> {
    if frame.len() < ENCODER_FRAME_HEADER_BYTES {
        return Err(FrameEncodeBoundsError::FrameTooShort {
            len: frame.len(),
            min: ENCODER_FRAME_HEADER_BYTES,
        });
    }
    if frame[0..4] != ENCODER_FRAME_MAGIC {
        return Err(FrameEncodeBoundsError::InvalidMagic);
    }
    let version = u16::from_le_bytes([frame[4], frame[5]]);
    if version != ENCODER_FRAME_VERSION {
        return Err(FrameEncodeBoundsError::UnsupportedVersion { version });
    }
    let flags = u16::from_le_bytes([frame[6], frame[7]]);
    if flags != 0 {
        return Err(FrameEncodeBoundsError::UnsupportedFlags { flags });
    }
    let declared_len = u32::from_le_bytes([frame[8], frame[9], frame[10], frame[11]]) as usize;
    if declared_len > MAX_ENCODER_FRAME_PAYLOAD_BYTES {
        return Err(FrameEncodeBoundsError::PayloadTooLarge {
            len: declared_len,
            max: MAX_ENCODER_FRAME_PAYLOAD_BYTES,
        });
    }
    let expected_total = checked_frame_total_bytes_pure(
        ENCODER_FRAME_HEADER_BYTES,
        declared_len,
        MAX_ENCODER_FRAME_PAYLOAD_BYTES,
    )
    .ok_or(FrameEncodeBoundsError::TotalSizeOverflow)?;

    let actual_payload = &frame[ENCODER_FRAME_HEADER_BYTES..];
    if frame.len() != expected_total {
        return Err(FrameEncodeBoundsError::PayloadLengthMismatch {
            expected: declared_len,
            actual: actual_payload.len(),
        });
    }

    let expected_checksum = u32::from_le_bytes([frame[12], frame[13], frame[14], frame[15]]);
    let computed_checksum = frame_checksum32(actual_payload);
    if !verify_checksum_exact_pure(expected_checksum, computed_checksum) {
        return Err(FrameEncodeBoundsError::ChecksumMismatch {
            expected: expected_checksum,
            actual: computed_checksum,
        });
    }

    Ok(actual_payload)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that `checked_frame_total_bytes_pure` rejects oversized
    /// payloads and integer overflow while returning the exact sum otherwise.
    #[kani::proof]
    fn proof_frame_total_bytes_overflow_safe_and_bounded() {
        let header: usize = kani::any();
        let payload: usize = kani::any();
        let max_payload: usize = kani::any();

        let res = checked_frame_total_bytes_pure(header, payload, max_payload);
        if payload > max_payload {
            assert!(res.is_none());
        } else {
            match header.checked_add(payload) {
                Some(sum) => {
                    assert!(res == Some(sum));
                    assert!(sum >= header);
                    assert!(sum >= payload);
                }
                None => assert!(res.is_none()),
            }
        }
    }

    /// Proves unconditionally that `clamp_payload_len_pure` enforces the ceiling and
    /// `verify_checksum_exact_pure` matches exact integer equality.
    #[kani::proof]
    fn proof_payload_clamp_and_checksum_verify_exact() {
        let payload_len: usize = kani::any();
        let max_payload: usize = kani::any();
        let clamped = clamp_payload_len_pure(payload_len, max_payload);
        assert!(clamped <= max_payload);
        assert!(clamped <= payload_len);
        if payload_len <= max_payload {
            assert!(clamped == payload_len);
        }

        let expected: u32 = kani::any();
        let computed: u32 = kani::any();
        assert!(verify_checksum_exact_pure(expected, computed) == (expected == computed));
    }
}
