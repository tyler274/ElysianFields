//! G146 E2E coverage for `ef-loom-concurrency`: epoch slot index wrapping,
//! queue capacity clamping, and backpressure transitions.

#![forbid(unsafe_code)]

use ef_loom_concurrency::{
    MAX_BACKPRESSURE_QUEUE_CAP, MIN_BACKPRESSURE_QUEUE_CAP, clamp_queue_capacity_pure,
    epoch_slot_index_pure, next_epoch_slot_index_pure,
};

#[test]
fn loom_concurrency_epoch_and_queue_bounds_hold() {
    assert_eq!(clamp_queue_capacity_pure(0), MIN_BACKPRESSURE_QUEUE_CAP);
    assert_eq!(
        clamp_queue_capacity_pure(u32::MAX),
        MAX_BACKPRESSURE_QUEUE_CAP
    );
    assert!(epoch_slot_index_pure(u64::MAX, 8) < 8);
    assert_eq!(next_epoch_slot_index_pure(7, 8), 0);
    assert!(next_epoch_slot_index_pure(3, 8) == 4);
}
