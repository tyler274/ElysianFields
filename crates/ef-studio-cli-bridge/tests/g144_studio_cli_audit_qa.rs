#![forbid(unsafe_code)]

use ef_studio_cli_bridge::{
    IPC_FRAME_HEADER_BYTES, IpcBoundsError, MAX_IPC_FRAME_BYTES, MAX_TIMEOUT_MS, MIN_TIMEOUT_MS,
    clamp_ipc_frame_len_pure, clamp_timeout_ms_pure, is_request_timed_out_pure,
    validate_ipc_header_and_payload_pure, validate_timeout_ms_pure,
};

#[test]
fn ipc_frame_and_payload_validation_rejects_overflow_and_mismatches() {
    assert_eq!(clamp_ipc_frame_len_pure(0), 1);
    assert_eq!(clamp_ipc_frame_len_pure(usize::MAX), MAX_IPC_FRAME_BYTES);
    assert_eq!(
        validate_ipc_header_and_payload_pure(0, 16, 16),
        Err(IpcBoundsError::ZeroHeader)
    );
    assert_eq!(
        validate_ipc_header_and_payload_pure(IPC_FRAME_HEADER_BYTES, 0, IPC_FRAME_HEADER_BYTES),
        Err(IpcBoundsError::EmptyPayload)
    );
    assert_eq!(
        validate_ipc_header_and_payload_pure(IPC_FRAME_HEADER_BYTES, usize::MAX, 16),
        Err(IpcBoundsError::LengthOverflow)
    );
    assert!(matches!(
        validate_ipc_header_and_payload_pure(IPC_FRAME_HEADER_BYTES, MAX_IPC_FRAME_BYTES, 16),
        Err(IpcBoundsError::FrameTooLarge { .. })
    ));
    assert!(matches!(
        validate_ipc_header_and_payload_pure(IPC_FRAME_HEADER_BYTES, 16, 32),
        Err(IpcBoundsError::FrameLengthMismatch {
            expected: 24,
            actual: 32
        })
    ));
    assert_eq!(
        validate_ipc_header_and_payload_pure(IPC_FRAME_HEADER_BYTES, 16, 24),
        Ok(16)
    );
}

#[test]
fn timeout_bounds_clamp_and_detect_expiry() {
    assert_eq!(clamp_timeout_ms_pure(0), MIN_TIMEOUT_MS);
    assert_eq!(clamp_timeout_ms_pure(u64::MAX), MAX_TIMEOUT_MS);
    assert!(validate_timeout_ms_pure(MIN_TIMEOUT_MS - 1).is_err());
    assert!(validate_timeout_ms_pure(MAX_TIMEOUT_MS + 1).is_err());
    assert_eq!(validate_timeout_ms_pure(500), Ok(500));
    assert!(!is_request_timed_out_pure(499, 500));
    assert!(is_request_timed_out_pure(500, 500));
}
