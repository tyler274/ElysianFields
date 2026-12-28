//! G146 E2E coverage for `ef-net-commander`: wire frame caps, strict monotonic
//! sequence progression, and constant-time reconnect token verification.

#![forbid(unsafe_code)]

use ef_net_commander::{
    MAX_COMMANDER_WIRE_FRAME_BYTES, RECONNECT_TOKEN_LEN, WireFrameBoundsError,
    check_wire_frame_pure, validate_wire_frame_pure, verify_reconnect_token,
};

#[test]
fn net_commander_wire_bounds_and_reconnect_tokens_fail_closed() {
    assert!(!check_wire_frame_pure(0, 0, 1));
    assert!(!check_wire_frame_pure(
        MAX_COMMANDER_WIRE_FRAME_BYTES + 1,
        0,
        1
    ));
    assert!(!check_wire_frame_pure(64, 5, 5));
    assert!(validate_wire_frame_pure(64, 5, 6).is_ok());

    let expected = [0xA5_u8; RECONNECT_TOKEN_LEN];
    let mut wrong = expected;
    wrong[RECONNECT_TOKEN_LEN - 1] ^= 0x01;
    assert!(verify_reconnect_token(&expected, &expected).is_ok());
    assert!(matches!(
        verify_reconnect_token(&expected, &wrong),
        Err(WireFrameBoundsError::TokenMismatch)
    ));
    assert!(matches!(
        verify_reconnect_token(&expected, &[0xA5; RECONNECT_TOKEN_LEN - 1]),
        Err(WireFrameBoundsError::InvalidTokenLength { .. })
    ));
}
