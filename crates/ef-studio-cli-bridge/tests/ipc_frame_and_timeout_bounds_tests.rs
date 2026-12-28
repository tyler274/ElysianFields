//! Integration tests for bounded IPC frame length validation and request timeout clamping.

use ef_studio_cli_bridge::{
    DEFAULT_TIMEOUT_MS, IPC_FRAME_HEADER_BYTES, IpcBoundsError, MAX_IPC_FRAME_BYTES,
    MAX_IPC_PAYLOAD_BYTES, MAX_TIMEOUT_MS, MIN_TIMEOUT_MS, clamp_ipc_frame_len_pure,
    clamp_timeout_ms_pure, is_request_timed_out_pure, validate_ipc_header_and_payload_pure,
    validate_timeout_ms_pure,
};

#[test]
fn ipc_frame_clamp_and_header_payload_validation_fail_closed() {
    assert_eq!(clamp_ipc_frame_len_pure(0), 1);
    assert_eq!(clamp_ipc_frame_len_pure(512), 512);
    assert_eq!(
        clamp_ipc_frame_len_pure(MAX_IPC_FRAME_BYTES + 100),
        MAX_IPC_FRAME_BYTES
    );

    assert_eq!(
        validate_ipc_header_and_payload_pure(0, 64, 64),
        Err(IpcBoundsError::ZeroHeader)
    );
    assert_eq!(
        validate_ipc_header_and_payload_pure(IPC_FRAME_HEADER_BYTES, 0, IPC_FRAME_HEADER_BYTES),
        Err(IpcBoundsError::EmptyPayload)
    );
    assert_eq!(
        validate_ipc_header_and_payload_pure(IPC_FRAME_HEADER_BYTES, usize::MAX, 1),
        Err(IpcBoundsError::LengthOverflow)
    );
    assert_eq!(
        validate_ipc_header_and_payload_pure(
            IPC_FRAME_HEADER_BYTES,
            MAX_IPC_PAYLOAD_BYTES + 1,
            MAX_IPC_FRAME_BYTES + 1
        ),
        Err(IpcBoundsError::FrameTooLarge {
            len: MAX_IPC_FRAME_BYTES + 1,
            max: MAX_IPC_FRAME_BYTES,
        })
    );
    assert_eq!(
        validate_ipc_header_and_payload_pure(IPC_FRAME_HEADER_BYTES, 64, 70),
        Err(IpcBoundsError::FrameLengthMismatch {
            expected: 72,
            actual: 70,
        })
    );
    assert_eq!(
        validate_ipc_header_and_payload_pure(IPC_FRAME_HEADER_BYTES, 64, 72),
        Ok(64)
    );
    assert_eq!(
        validate_ipc_header_and_payload_pure(
            IPC_FRAME_HEADER_BYTES,
            MAX_IPC_PAYLOAD_BYTES,
            MAX_IPC_FRAME_BYTES
        ),
        Ok(MAX_IPC_PAYLOAD_BYTES)
    );
}

#[test]
fn request_timeout_bounds_and_expiry_checks_hold() {
    assert_eq!(clamp_timeout_ms_pure(0), MIN_TIMEOUT_MS);
    assert_eq!(
        clamp_timeout_ms_pure(DEFAULT_TIMEOUT_MS),
        DEFAULT_TIMEOUT_MS
    );
    assert_eq!(clamp_timeout_ms_pure(MAX_TIMEOUT_MS + 1), MAX_TIMEOUT_MS);

    assert_eq!(
        validate_timeout_ms_pure(MIN_TIMEOUT_MS - 1),
        Err(IpcBoundsError::TimeoutTooShort {
            timeout_ms: MIN_TIMEOUT_MS - 1,
            min_ms: MIN_TIMEOUT_MS,
        })
    );
    assert_eq!(
        validate_timeout_ms_pure(MAX_TIMEOUT_MS + 1),
        Err(IpcBoundsError::TimeoutTooLong {
            timeout_ms: MAX_TIMEOUT_MS + 1,
            max_ms: MAX_TIMEOUT_MS,
        })
    );
    assert_eq!(
        validate_timeout_ms_pure(DEFAULT_TIMEOUT_MS),
        Ok(DEFAULT_TIMEOUT_MS)
    );

    assert!(!is_request_timed_out_pure(
        DEFAULT_TIMEOUT_MS - 1,
        DEFAULT_TIMEOUT_MS
    ));
    assert!(is_request_timed_out_pure(
        DEFAULT_TIMEOUT_MS,
        DEFAULT_TIMEOUT_MS
    ));
    assert!(is_request_timed_out_pure(MIN_TIMEOUT_MS, 0));
}
