//! G146.44 E2E QA suite for `ef-asset-streaming`:
//! - VRAM residency budget overflow/underflow fail-closed guards
//! - Per-frame upload budget checked arithmetic and virtual texture geometry validation

#![forbid(unsafe_code)]

use ef_asset_streaming::{
    FrameUploadBudget, MIN_STREAMING_BUDGET_BYTES, StreamingBoundsError,
    StreamingResidencyBudgetGuard, VirtualTextureDesc,
};

#[test]
fn residency_budget_eviction_and_upload_caps_fail_closed() {
    let mut guard = StreamingResidencyBudgetGuard::new(MIN_STREAMING_BUDGET_BYTES, 2, 0, 5)
        .expect("valid guard");
    assert_eq!(
        guard.try_allocate_bytes(0),
        Err(StreamingBoundsError::ZeroAllocationBytes)
    );
    assert_eq!(
        guard.try_allocate_bytes(512 * 1024).expect("alloc"),
        512 * 1024
    );
    assert!(matches!(
        guard.try_allocate_bytes(u64::MAX),
        Err(StreamingBoundsError::ResidencyOverflow { .. })
    ));
    assert!(matches!(
        guard.evict_bytes(1024 * 1024),
        Err(StreamingBoundsError::EvictionUnderflow { .. })
    ));
    assert_eq!(guard.evict_bytes(256 * 1024).expect("evict"), 256 * 1024);
    assert!(guard.is_budget_conserved());

    assert_eq!(guard.set_target_mip(u8::MAX), 5);
    let _ = guard.enqueue_io().expect("io 1");
    let _ = guard.enqueue_io().expect("io 2");
    assert!(matches!(
        guard.enqueue_io(),
        Err(StreamingBoundsError::IoQueueFull {
            in_flight: 2,
            cap: 2
        })
    ));

    let mut upload = FrameUploadBudget::new(1_024).expect("valid upload budget");
    assert!(upload.try_reserve(u64::MAX).is_err());
    assert_eq!(upload.uploaded_bytes(), 0);

    let bad_vt = VirtualTextureDesc {
        texture_id: 1,
        width_px: 0,
        height_px: 1_024,
        mip_count: 1,
        tile_size_px: 128,
        border_px: 4,
        bytes_per_texel: 1,
        max_anisotropy: 4,
    };
    assert!(bad_vt.validate().is_err());
}
