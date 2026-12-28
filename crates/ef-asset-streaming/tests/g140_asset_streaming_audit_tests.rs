//! Regression tests for `ef-asset-streaming` audit hardening:
//! unvalidated `VirtualTextureDesc::tiles_at_mip` div-by-zero/shift guards,
//! `StreamingResidencyBudgetGuard` deserialization invariant validation, and
//! stale-handle `touch_slot` sequence preservation.
#![forbid(unsafe_code)]

use ef_asset_streaming::{
    FencePinnedLruPool, MAX_IN_FLIGHT_IO_QUEUE_CAP, MAX_STREAMING_BUDGET_BYTES, MAX_TRACKED_MIPS,
    MIN_STREAMING_BUDGET_BYTES, PageKey, PhysicalSlot, StreamingError,
    StreamingResidencyBudgetGuard, VirtualTextureDesc,
};

#[test]
fn touch_slot_rejects_stale_and_oob_handles_cleanly() {
    let mut pool = FencePinnedLruPool::new(2).expect("pool of 2");
    let p0 = PageKey::new(1, 0, 0, 0);
    let s0 = pool.allocate_slot(p0, 1, 5).expect("s0");
    assert!(matches!(
        pool.touch_slot(PhysicalSlot::new(99, 1), 2),
        Err(StreamingError::SlotOutOfBounds { .. })
    ));
    assert!(matches!(
        pool.touch_slot(PhysicalSlot::new(s0.slot_index, s0.generation + 1), 2),
        Err(StreamingError::StaleSlotGeneration { .. })
    ));
    assert!(pool.verify_slot_live(s0).is_ok());
    assert!(pool.verify_no_use_after_free().is_ok());
}

#[test]
fn tiles_at_mip_rejects_zero_tile_size_and_unvalidated_high_mip() {
    let zero_tile = VirtualTextureDesc {
        texture_id: 1,
        width_px: 1024,
        height_px: 1024,
        mip_count: 4,
        tile_size_px: 0,
        border_px: 0,
        bytes_per_texel: 1,
        max_anisotropy: 1,
    };
    assert!(matches!(
        zero_tile.tiles_at_mip(0),
        Err(StreamingError::InvalidTextureConfig { .. })
    ));

    let high_mip = VirtualTextureDesc {
        texture_id: 2,
        width_px: 1024,
        height_px: 1024,
        mip_count: 64,
        tile_size_px: 64,
        border_px: 0,
        bytes_per_texel: 1,
        max_anisotropy: 1,
    };
    assert!(matches!(
        high_mip.tiles_at_mip(MAX_TRACKED_MIPS),
        Err(StreamingError::InvalidMipLevel {
            mip: MAX_TRACKED_MIPS,
            ..
        })
    ));
    assert!(matches!(
        high_mip.tiles_at_mip(32),
        Err(StreamingError::InvalidMipLevel { mip: 32, .. })
    ));
}

#[test]
fn residency_guard_deserialization_rejects_corrupt_invariants() {
    let valid = StreamingResidencyBudgetGuard::new(MIN_STREAMING_BUDGET_BYTES, 4, 0, 4)
        .expect("valid guard");
    let valid_json = serde_json::to_string(&valid).expect("serialize");
    let restored: StreamingResidencyBudgetGuard =
        serde_json::from_str(&valid_json).expect("deserialize valid");
    assert_eq!(restored, valid);

    let corrupt_cases = [
        // budget_bytes below minimum
        serde_json::json!({
            "budget_bytes": 16,
            "resident_bytes": 0,
            "evicted_bytes_total": 0,
            "io_queue_cap": 1,
            "in_flight_io": 0,
            "mip_min": 0,
            "mip_max": 2,
            "current_mip": 2,
            "residency_mask": 0
        }),
        // resident_bytes > budget_bytes
        serde_json::json!({
            "budget_bytes": MIN_STREAMING_BUDGET_BYTES,
            "resident_bytes": MAX_STREAMING_BUDGET_BYTES,
            "evicted_bytes_total": 0,
            "io_queue_cap": 1,
            "in_flight_io": 0,
            "mip_min": 0,
            "mip_max": 2,
            "current_mip": 2,
            "residency_mask": 0
        }),
        // io_queue_cap > MAX_IN_FLIGHT_IO_QUEUE_CAP
        serde_json::json!({
            "budget_bytes": MIN_STREAMING_BUDGET_BYTES,
            "resident_bytes": 0,
            "evicted_bytes_total": 0,
            "io_queue_cap": MAX_IN_FLIGHT_IO_QUEUE_CAP + 1,
            "in_flight_io": 0,
            "mip_min": 0,
            "mip_max": 2,
            "current_mip": 2,
            "residency_mask": 0
        }),
        // mip_max >= MAX_TRACKED_MIPS
        serde_json::json!({
            "budget_bytes": MIN_STREAMING_BUDGET_BYTES,
            "resident_bytes": 0,
            "evicted_bytes_total": 0,
            "io_queue_cap": 1,
            "in_flight_io": 0,
            "mip_min": 0,
            "mip_max": MAX_TRACKED_MIPS,
            "current_mip": 0,
            "residency_mask": 0
        }),
        // current_mip outside [mip_min, mip_max]
        serde_json::json!({
            "budget_bytes": MIN_STREAMING_BUDGET_BYTES,
            "resident_bytes": 0,
            "evicted_bytes_total": 0,
            "io_queue_cap": 1,
            "in_flight_io": 0,
            "mip_min": 2,
            "mip_max": 4,
            "current_mip": 1,
            "residency_mask": 0
        }),
    ];

    for case in corrupt_cases {
        assert!(
            serde_json::from_value::<StreamingResidencyBudgetGuard>(case.clone()).is_err(),
            "expected corrupt guard payload to fail deserialization: {case}"
        );
    }
}
