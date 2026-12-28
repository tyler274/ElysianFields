#![forbid(unsafe_code)]
//! G146.37 end-to-end QA suite for `ef-replicon-transport`:
//! - Verifies `sanitize_client_label` strips control/C1/invisible/bidi chars via `ef_core::spoiler_norm`
//! - Verifies seat filter mask isolation, frame bounds, and tick packet rate capping

use ef_replicon_transport::auth::sanitize_client_label;
use ef_replicon_transport::{
    MAX_FRAME_BYTES, MAX_POD_SEAT_COUNT, RepliconBoundsError, admit_tick_packets_bounded_pure,
    private_zone_allowed_recipients_pure, validate_max_frame_bytes, validate_seat_filter_mask_pure,
};

#[test]
fn replicon_transport_sanitizes_labels_and_enforces_seat_and_rate_bounds() {
    let raw = "  \u{00AD}\u{061C}\u{180E}Stel\u{200B}le\u{202E}\u{FEFF}\x07  ";
    assert_eq!(sanitize_client_label(raw), "Stelle");

    for owner in 0..MAX_POD_SEAT_COUNT {
        let bit = 1_u8 << owner;
        assert_eq!(private_zone_allowed_recipients_pure(owner, 0xFF), bit);
        let other_bit = 1_u8 << ((owner + 1) % MAX_POD_SEAT_COUNT);
        assert!(matches!(
            validate_seat_filter_mask_pure(owner, bit | other_bit),
            Err(RepliconBoundsError::CrossSeatLeak { .. })
        ));
    }

    assert_eq!(admit_tick_packets_bounded_pure(60, 10, 64), (64, 4, 6));
    assert!(validate_max_frame_bytes(MAX_FRAME_BYTES).is_ok());
    assert!(validate_max_frame_bytes(MAX_FRAME_BYTES + 1).is_err());
}
