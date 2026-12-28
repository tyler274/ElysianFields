//! Bounded IPC frame byte-length clamping, fail-closed header/payload length
//! verification, and request timeout bounds for the Studio CLI bridge.
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Fixed binary IPC header size in bytes (length prefix + version/flags).
pub const IPC_FRAME_HEADER_BYTES: usize = 8;

/// Maximum permitted IPC frame size including header bytes (1 MiB).
pub const MAX_IPC_FRAME_BYTES: usize = 1024 * 1024;

/// Maximum permitted IPC payload size excluding header bytes.
pub const MAX_IPC_PAYLOAD_BYTES: usize = MAX_IPC_FRAME_BYTES - IPC_FRAME_HEADER_BYTES;

/// Minimum allowed request timeout in milliseconds.
pub const MIN_TIMEOUT_MS: u64 = 50;

/// Maximum allowed request timeout in milliseconds (2 minutes).
pub const MAX_TIMEOUT_MS: u64 = 120_000;

/// Default request timeout in milliseconds.
pub const DEFAULT_TIMEOUT_MS: u64 = 5_000;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const STUDIO_IPC_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by IPC frame and timeout bounds validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IpcBoundsError {
    #[error("IPC frame header size must be at least 1 byte")]
    ZeroHeader,
    #[error("IPC payload must be at least 1 byte")]
    EmptyPayload,
    #[error("IPC header + payload length overflows usize")]
    LengthOverflow,
    #[error("IPC frame length {len} exceeds maximum {max} bytes")]
    FrameTooLarge { len: usize, max: usize },
    #[error("IPC frame length mismatch: expected {expected} bytes, got {actual} bytes")]
    FrameLengthMismatch { expected: usize, actual: usize },
    #[error("request timeout {timeout_ms} ms is below minimum {min_ms} ms")]
    TimeoutTooShort { timeout_ms: u64, min_ms: u64 },
    #[error("request timeout {timeout_ms} ms exceeds maximum {max_ms} ms")]
    TimeoutTooLong { timeout_ms: u64, max_ms: u64 },
}

/// Clamps a raw IPC frame byte length strictly inside `1..=MAX_IPC_FRAME_BYTES`.
#[must_use]
pub const fn clamp_ipc_frame_len_pure(raw_len: usize) -> usize {
    if raw_len == 0 {
        1
    } else if raw_len > MAX_IPC_FRAME_BYTES {
        MAX_IPC_FRAME_BYTES
    } else {
        raw_len
    }
}

/// Validates IPC header size, non-empty payload, overflow-safe total length within
/// `MAX_IPC_FRAME_BYTES`, and exact match against `actual_frame_len`.
pub const fn validate_ipc_header_and_payload_pure(
    header_bytes: usize,
    declared_payload_len: usize,
    actual_frame_len: usize,
) -> Result<usize, IpcBoundsError> {
    if header_bytes == 0 {
        return Err(IpcBoundsError::ZeroHeader);
    }
    if declared_payload_len == 0 {
        return Err(IpcBoundsError::EmptyPayload);
    }
    let expected_total = match header_bytes.checked_add(declared_payload_len) {
        Some(total) => total,
        None => return Err(IpcBoundsError::LengthOverflow),
    };
    if expected_total > MAX_IPC_FRAME_BYTES {
        return Err(IpcBoundsError::FrameTooLarge {
            len: expected_total,
            max: MAX_IPC_FRAME_BYTES,
        });
    }
    if actual_frame_len != expected_total {
        return Err(IpcBoundsError::FrameLengthMismatch {
            expected: expected_total,
            actual: actual_frame_len,
        });
    }
    Ok(declared_payload_len)
}

/// Clamps a request timeout in milliseconds strictly inside `MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS`.
#[must_use]
pub const fn clamp_timeout_ms_pure(raw_timeout_ms: u64) -> u64 {
    if raw_timeout_ms < MIN_TIMEOUT_MS {
        MIN_TIMEOUT_MS
    } else if raw_timeout_ms > MAX_TIMEOUT_MS {
        MAX_TIMEOUT_MS
    } else {
        raw_timeout_ms
    }
}

/// Validates that `timeout_ms` lies strictly inside `MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS`.
pub const fn validate_timeout_ms_pure(timeout_ms: u64) -> Result<u64, IpcBoundsError> {
    if timeout_ms < MIN_TIMEOUT_MS {
        return Err(IpcBoundsError::TimeoutTooShort {
            timeout_ms,
            min_ms: MIN_TIMEOUT_MS,
        });
    }
    if timeout_ms > MAX_TIMEOUT_MS {
        return Err(IpcBoundsError::TimeoutTooLong {
            timeout_ms,
            max_ms: MAX_TIMEOUT_MS,
        });
    }
    Ok(timeout_ms)
}

/// Returns `true` when `elapsed_ms` meets or exceeds the clamped timeout window.
#[must_use]
pub const fn is_request_timed_out_pure(elapsed_ms: u64, timeout_ms: u64) -> bool {
    elapsed_ms >= clamp_timeout_ms_pure(timeout_ms)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that IPC frame clamping stays in `1..=MAX_IPC_FRAME_BYTES`
    /// and header/payload validation fails closed on zero, overflow, overshoot, or mismatch.
    #[kani::proof]
    fn proof_ipc_frame_clamp_and_header_payload_exact() {
        let raw_len: usize = kani::any();
        let clamped = clamp_ipc_frame_len_pure(raw_len);
        assert!(clamped >= 1 && clamped <= MAX_IPC_FRAME_BYTES);

        let header: usize = kani::any();
        let payload: usize = kani::any();
        let actual: usize = kani::any();
        let res = validate_ipc_header_and_payload_pure(header, payload, actual);
        if header == 0 || payload == 0 {
            assert!(res.is_err());
        } else {
            match header.checked_add(payload) {
                Some(total) if total <= MAX_IPC_FRAME_BYTES && actual == total => {
                    assert!(res == Ok(payload));
                }
                _ => assert!(res.is_err()),
            }
        }
    }

    /// Proves unconditionally that timeout clamping always yields a value inside
    /// `MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS` and timeout checks match exact threshold semantics.
    #[kani::proof]
    fn proof_timeout_ms_clamp_and_expiry_bounds() {
        let raw_timeout: u64 = kani::any();
        let elapsed: u64 = kani::any();
        let clamped = clamp_timeout_ms_pure(raw_timeout);
        assert!(clamped >= MIN_TIMEOUT_MS && clamped <= MAX_TIMEOUT_MS);
        assert!(is_request_timed_out_pure(elapsed, raw_timeout) == (elapsed >= clamped));
        assert!(validate_timeout_ms_pure(clamped) == Ok(clamped));
    }
}
