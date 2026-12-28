#![forbid(unsafe_code)]
//! GPU-driven virtual texturing, cross-platform async I/O traits, strict
//! per-frame upload budgets, fence-pinned LRU eviction, and formal verification
//! readiness hooks.

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod budget;
pub mod eviction;
pub mod fv_hooks;
pub mod io_backends;
pub mod streaming_budget_and_mip_residency_bounds;
pub mod virtual_texture;

use ef_render_viewport_plan::PlatformRenderTarget;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    AdvanceGpuFenceEvent, AssetResidencyTelemetry, AssetStreamingBevyPlugin,
    AssetStreamingBudgetResource, AssetStreamingConfig, AssetStreamingState,
    AssetStreamingSystemSet, EnqueuePageUploadEvent, ScheduleAsyncIoProbeEvent,
};

pub use budget::{
    BudgetDrainResult, DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME, FrameUploadBudget,
    MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME, UploadPriorityQueue, UploadRequest,
    max_upload_bytes_for_target,
};
pub use eviction::{EvictedSlot, FencePinnedLruPool, SlotState};
pub use fv_hooks::{
    BudgetConservationProof, FvReadinessReport, PageLifecycleEvent, PageLifecycleState,
    check_slot_index_bounds, check_upload_budget_conservation, run_fv_hook_suite,
    transition_page_state, verify_fence_ordering_model, verify_lifecycle_trace,
};
pub use io_backends::{
    AsyncPageIoBackend, DeterministicPlatformIoModel, IoBackendDescriptor, IoBackendKind,
    OfflinePackArchive, PageIoCompletion, PageIoRequest, all_backend_descriptors,
    default_backend_for_target, fnv1a_64,
};
pub use streaming_budget_and_mip_residency_bounds::{
    MAX_IN_FLIGHT_IO_QUEUE_CAP, MAX_STREAMING_BUDGET_BYTES, MIN_IN_FLIGHT_IO_QUEUE_CAP,
    MIN_STREAMING_BUDGET_BYTES, STREAMING_BOUNDS_KANI_HARNESS_COUNT, StreamingBoundsError,
    StreamingResidencyBudgetGuard, clamp_io_queue_cap_pure, clamp_mip_target_pure,
    clamp_streaming_budget_bytes_pure, complete_io_pure, enqueue_io_pure,
    try_reserve_residency_pure,
};
pub use virtual_texture::{
    FEEDBACK_RECORD_WORDS, FeedbackEntry, MAX_TRACKED_MIPS, MIN_ANISO_BORDER_PX_8X_16X,
    MIN_TILE_SIZE_PX, MipResidencyMask, PageKey, PhysicalSlot, SparsePageTable, VirtualTextureDesc,
    decode_feedback_buffer, encode_feedback_word_triple, required_anisotropic_border_px,
    validate_anisotropic_border,
};

/// Typed errors emitted by virtual texturing, async I/O, upload budgeting,
/// fence-pinned LRU eviction, and lifecycle verification checks.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum StreamingError {
    /// Virtual texture or pool configuration violated validity constraints.
    #[error("invalid streaming configuration: {reason}")]
    InvalidTextureConfig {
        /// Human-readable validation failure detail.
        reason: String,
    },
    /// Mip level exceeded the texture's configured mip count.
    #[error("texture {texture_id} mip {mip} out of range (mip_count={mip_count})")]
    InvalidMipLevel {
        /// Virtual texture identifier.
        texture_id: u32,
        /// Invalid mip index.
        mip: u8,
        /// Configured mip count.
        mip_count: u8,
    },
    /// Tile coordinates fell outside the mip level dimensions.
    #[error(
        "texture {texture_id} mip {mip} tile ({tile_x}, {tile_y}) out of bounds ({tiles_x}x{tiles_y})"
    )]
    TileOutOfBounds {
        /// Virtual texture identifier.
        texture_id: u32,
        /// Mip level.
        mip: u8,
        /// Requested tile X coordinate.
        tile_x: u16,
        /// Requested tile Y coordinate.
        tile_y: u16,
        /// Available tile width at `mip`.
        tiles_x: u16,
        /// Available tile height at `mip`.
        tiles_y: u16,
    },
    /// Anisotropic filtering ratio was zero, > 16, or non-power-of-two.
    #[error("invalid anisotropic filtering level {max_anisotropy} (expected 1, 2, 4, 8, or 16)")]
    InvalidAnisotropy {
        /// Invalid anisotropy factor.
        max_anisotropy: u8,
    },
    /// Tile border padding was too small for the requested anisotropic filtering level.
    #[error(
        "insufficient anisotropic border padding for {max_anisotropy}x: got {border_px}px, need >= {required_border_px}px"
    )]
    InsufficientAnisoBorder {
        /// Requested anisotropy factor.
        max_anisotropy: u8,
        /// Configured border padding in texels per side.
        border_px: u16,
        /// Minimum safe border padding in texels per side.
        required_border_px: u16,
    },
    /// Feedback buffer word length was not a multiple of [`FEEDBACK_RECORD_WORDS`].
    #[error("malformed feedback buffer length {len}: not a multiple of {stride}")]
    FeedbackBufferMalformed {
        /// Total word count in the feedback buffer.
        len: usize,
        /// Expected words per record.
        stride: usize,
    },
    /// Checked integer arithmetic overflowed.
    #[error("arithmetic overflow in {context}")]
    ArithmeticOverflow {
        /// Operation label where overflow occurred.
        context: String,
    },
    /// Async I/O submission queue reached its bounded capacity.
    #[error("I/O queue full on backend {backend:?} (capacity={capacity})")]
    IoQueueFull {
        /// Backend whose queue refused the submission.
        backend: IoBackendKind,
        /// Maximum allowed in-flight requests.
        capacity: usize,
    },
    /// Requested page was absent from the backend archive.
    #[error("page {page:?} not found on backend {backend:?}")]
    IoPageNotFound {
        /// Backend reporting the missing page.
        backend: IoBackendKind,
        /// Missing virtual page key.
        page: PageKey,
    },
    /// Requested byte range was misaligned or exceeded available payload length.
    #[error(
        "I/O range out of bounds on backend {backend:?} for page {page:?}: offset={offset} len={len} available={available}"
    )]
    IoRangeOutOfBounds {
        /// Backend reporting the range violation.
        backend: IoBackendKind,
        /// Target virtual page key.
        page: PageKey,
        /// Requested byte offset.
        offset: u64,
        /// Requested byte length.
        len: u32,
        /// Available payload length.
        available: u64,
    },
    /// Archive or completion checksum failed verification.
    #[error(
        "checksum mismatch on backend {backend:?} for page {page:?}: expected={expected:#018x} actual={actual:#018x}"
    )]
    ChecksumMismatch {
        /// Backend reporting the mismatch.
        backend: IoBackendKind,
        /// Corrupted virtual page key.
        page: PageKey,
        /// Expected FNV-1a 64-bit checksum.
        expected: u64,
        /// Observed FNV-1a 64-bit checksum.
        actual: u64,
    },
    /// Upload reservation exceeded the active per-frame byte budget.
    #[error(
        "upload budget exceeded: requested {requested_bytes} bytes, remaining {remaining_bytes} / {limit_bytes} bytes"
    )]
    UploadBudgetExceeded {
        /// Attempted reservation size in bytes.
        requested_bytes: u64,
        /// Remaining frame budget before rejection.
        remaining_bytes: u64,
        /// Configured frame budget limit.
        limit_bytes: u64,
    },
    /// Physical tile pool could not satisfy an allocation or eviction request without touching pinned slots.
    #[error(
        "physical slot pool exhausted at fence {completed_fence}: needed={needed_slots} free={free_slots} evictable={evictable_slots} pinned={pinned_slots}"
    )]
    PoolExhausted {
        /// Slots requested.
        needed_slots: usize,
        /// Currently free slots.
        free_slots: usize,
        /// Occupied slots eligible for eviction at `completed_fence`.
        evictable_slots: usize,
        /// Occupied slots still pinned beyond `completed_fence`.
        pinned_slots: usize,
        /// GPU fence value supplied by the caller.
        completed_fence: u64,
    },
    /// Physical slot index fell outside pool capacity.
    #[error("slot index {slot_index} out of bounds for pool capacity {capacity}")]
    SlotOutOfBounds {
        /// Invalid slot index.
        slot_index: u32,
        /// Pool capacity.
        capacity: u32,
    },
    /// Slot handle carried an outdated generation tag after eviction.
    #[error(
        "stale slot generation for slot {slot_index}: handle_gen={handle_generation} current_gen={current_generation}"
    )]
    StaleSlotGeneration {
        /// Physical slot index.
        slot_index: u32,
        /// Generation presented by the caller.
        handle_generation: u32,
        /// Current generation owned by the pool.
        current_generation: u32,
    },
    /// Slot operation targeted an unoccupied `Free` slot.
    #[error("physical slot {slot_index} is not occupied")]
    SlotNotOccupied {
        /// Physical slot index.
        slot_index: u32,
    },
    /// Two slots attempted to claim residency for the same virtual page.
    #[error(
        "duplicate resident page {page:?} mapped to slots {existing_slot} and {duplicate_slot}"
    )]
    DuplicateResidentPage {
        /// Duplicated virtual page key.
        page: PageKey,
        /// Existing resident slot index.
        existing_slot: u32,
        /// Conflicting slot index.
        duplicate_slot: u32,
    },
    /// Pool or fence invariant audit detected a potential use-after-free condition.
    #[error("use-after-free invariant violated: {detail}")]
    UseAfterFreeDetected {
        /// Diagnostic detail.
        detail: String,
    },
    /// Lifecycle state machine rejected an illegal transition.
    #[error("invalid lifecycle transition {from} + {event}: {reason}")]
    InvalidLifecycleTransition {
        /// Source state label.
        from: String,
        /// Event label.
        event: String,
        /// Rejection reason.
        reason: String,
    },
    /// Internal conservation or structural invariant failed.
    #[error("streaming invariant violated: {detail}")]
    InvariantViolation {
        /// Diagnostic detail.
        detail: String,
    },
}

/// Consolidated deterministic showcase summary for tooling and MCP reporting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetStreamingReport {
    /// Registered backend descriptors covering all 5 platform/CI targets.
    pub backends: Vec<IoBackendDescriptor>,
    /// Number of unique virtual pages decoded from the showcase feedback buffer.
    pub decoded_feedback_pages: usize,
    /// Mip residency bitmask observed after mapping initial showcase pages.
    pub mip_residency_bits: u16,
    /// Whether anisotropic 16x border validation (`border_px >= 4`) passed.
    pub aniso_16x_border_valid: bool,
    /// Desktop budget bytes reserved during the showcase burst test.
    pub desktop_uploaded_bytes: u64,
    /// Mobile/WebGPU budget bytes reserved during the showcase burst test.
    pub mobile_webgpu_uploaded_bytes: u64,
    /// Number of pages verified end-to-end through `OfflinePackArchive`.
    pub archive_verified_pages: u64,
    /// Whether fence-pinned LRU eviction safely rejected pinned slots and passed UAF audit.
    pub eviction_safety_verified: bool,
    /// Formal verification readiness suite summary.
    pub fv_readiness: FvReadinessReport,
    /// Deterministic FNV-1a 64-bit digest summarizing the full report.
    pub report_digest: u64,
}

/// Execute a deterministic end-to-end asset streaming showcase across virtual
/// texturing, all 5 I/O backend descriptors, desktop + mobile/WebGPU budgets,
/// checksum-verified `OfflinePackArchive`, fence-pinned LRU eviction, and FV hooks.
#[must_use]
pub fn run_asset_streaming_showcase() -> AssetStreamingReport {
    let backends = all_backend_descriptors();

    let desc = VirtualTextureDesc {
        texture_id: 1001,
        width_px: 4096,
        height_px: 4096,
        mip_count: 6,
        tile_size_px: 128,
        border_px: MIN_ANISO_BORDER_PX_8X_16X,
        bytes_per_texel: 1,
        max_anisotropy: 16,
    };
    let aniso_16x_border_valid = desc.validate().is_ok();

    let mut page_table = SparsePageTable::new();
    let _ = page_table.register_texture(desc);

    let p0 = PageKey::new(1001, 0, 0, 0);
    let p1 = PageKey::new(1001, 1, 1, 0);
    let p2 = PageKey::new(1001, 3, 0, 0);

    let mut feedback_words = Vec::new();
    feedback_words.extend_from_slice(&encode_feedback_word_triple(p0, 9600));
    feedback_words.extend_from_slice(&encode_feedback_word_triple(p0, 4800));
    feedback_words.extend_from_slice(&encode_feedback_word_triple(p1, 4200));
    feedback_words.extend_from_slice(&encode_feedback_word_triple(p2, 900));
    let decoded = decode_feedback_buffer(&feedback_words).unwrap_or_default();

    let mut pool = FencePinnedLruPool::new(2).unwrap_or_else(|_err| unreachable!());
    let s0 = pool
        .allocate_slot(p0, 1, 10)
        .unwrap_or_else(|_err| unreachable!());
    let s1 = pool
        .allocate_slot(p1, 1, 10)
        .unwrap_or_else(|_err| unreachable!());
    let _ = page_table.map_page(p0, s0);
    let _ = page_table.map_page(p1, s1);
    let mip_residency_bits = page_table.mip_residency_mask(1001).bits();

    let blocked_while_pinned = matches!(
        pool.evict_lru(9, 1),
        Err(StreamingError::PoolExhausted { .. })
    );
    let evicted_after_fence = pool.evict_lru(10, 1).is_ok();
    let eviction_safety_verified =
        blocked_while_pinned && evicted_after_fence && pool.verify_no_use_after_free().is_ok();

    let mut desktop_budget = FrameUploadBudget::for_target(PlatformRenderTarget::DesktopHardwareRt);
    let mut mobile_budget = FrameUploadBudget::for_target(PlatformRenderTarget::BrowserWebGpuPbr);
    let mut desktop_queue = UploadPriorityQueue::new();
    let mut mobile_queue = UploadPriorityQueue::new();
    let tile_bytes = 512 * 1024;
    for i in 0..10_u16 {
        let key = PageKey::new(1001, 0, i, 0);
        let _ = desktop_queue.push(key, tile_bytes, 10_000 - u32::from(i) * 100, 10, 1);
        let _ = mobile_queue.push(key, tile_bytes, 10_000 - u32::from(i) * 100, 10, 1);
    }
    let desktop_drain = desktop_queue.drain_within_budget(&mut desktop_budget);
    let mobile_drain = mobile_queue.drain_within_budget(&mut mobile_budget);

    let mut archive = OfflinePackArchive::new();
    let payload = vec![0x5a_u8; 64];
    let checksum = archive.insert_page(p0, payload);
    let _ = archive.submit(PageIoRequest {
        request_id: 0,
        page: p0,
        byte_offset: 0,
        byte_len: 64,
        expected_checksum: Some(checksum),
        priority: 1,
    });
    let _ = archive.poll_completed(4);
    let archive_verified_pages = archive.completed_count();

    let fv_readiness = run_fv_hook_suite();

    let mut digest_bytes = Vec::new();
    for b in &backends {
        digest_bytes.extend_from_slice(b.kind.label().as_bytes());
        digest_bytes.extend_from_slice(&(b.max_queue_depth as u64).to_le_bytes());
    }
    digest_bytes.extend_from_slice(&(decoded.len() as u64).to_le_bytes());
    digest_bytes.extend_from_slice(&mip_residency_bits.to_le_bytes());
    digest_bytes.extend_from_slice(&desktop_drain.scheduled_bytes.to_le_bytes());
    digest_bytes.extend_from_slice(&mobile_drain.scheduled_bytes.to_le_bytes());
    digest_bytes.extend_from_slice(&archive_verified_pages.to_le_bytes());
    digest_bytes.extend_from_slice(&fv_readiness.checks_passed.to_le_bytes());
    let report_digest = fnv1a_64(&digest_bytes);

    AssetStreamingReport {
        backends,
        decoded_feedback_pages: decoded.len(),
        mip_residency_bits,
        aniso_16x_border_valid,
        desktop_uploaded_bytes: desktop_drain.scheduled_bytes,
        mobile_webgpu_uploaded_bytes: mobile_drain.scheduled_bytes,
        archive_verified_pages,
        eviction_safety_verified,
        fv_readiness,
        report_digest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_vt_desc(border_px: u16, max_anisotropy: u8) -> VirtualTextureDesc {
        VirtualTextureDesc {
            texture_id: 42,
            width_px: 2048,
            height_px: 1024,
            mip_count: 5,
            tile_size_px: 128,
            border_px,
            bytes_per_texel: 1,
            max_anisotropy,
        }
    }

    #[test]
    fn anisotropic_border_validation_enforces_4px_for_8x_and_16x() {
        assert!(validate_anisotropic_border(1, 0).is_ok());
        assert!(validate_anisotropic_border(2, 1).is_ok());
        assert!(validate_anisotropic_border(4, 2).is_ok());
        assert!(validate_anisotropic_border(8, 4).is_ok());
        assert!(validate_anisotropic_border(16, 4).is_ok());
        assert!(matches!(
            validate_anisotropic_border(8, 3),
            Err(StreamingError::InsufficientAnisoBorder {
                max_anisotropy: 8,
                border_px: 3,
                required_border_px: 4,
            })
        ));
        assert!(matches!(
            validate_anisotropic_border(16, 2),
            Err(StreamingError::InsufficientAnisoBorder {
                max_anisotropy: 16,
                border_px: 2,
                required_border_px: 4,
            })
        ));
        assert!(matches!(
            validate_anisotropic_border(0, 4),
            Err(StreamingError::InvalidAnisotropy { max_anisotropy: 0 })
        ));
        assert!(matches!(
            validate_anisotropic_border(6, 4),
            Err(StreamingError::InvalidAnisotropy { max_anisotropy: 6 })
        ));
    }

    #[test]
    fn virtual_texture_desc_computes_padded_tile_bytes_and_mip_bounds() {
        let desc = sample_vt_desc(4, 16);
        assert!(desc.validate().is_ok());
        assert_eq!(desc.padded_tile_dim_px().expect("dim"), 136);
        assert_eq!(desc.padded_tile_bytes().expect("bytes"), 136 * 136);
        assert_eq!(desc.tiles_at_mip(0).expect("mip 0"), (16, 8));
        assert_eq!(desc.tiles_at_mip(4).expect("mip 4"), (1, 1));
        assert!(matches!(
            desc.tiles_at_mip(5),
            Err(StreamingError::InvalidMipLevel { mip: 5, .. })
        ));
        assert!(matches!(
            desc.validate_page(PageKey::new(42, 0, 16, 0)),
            Err(StreamingError::TileOutOfBounds { tile_x: 16, .. })
        ));
    }

    #[test]
    fn virtual_texture_desc_rejects_bad_tile_size_and_insufficient_border() {
        let mut bad_tile = sample_vt_desc(4, 8);
        bad_tile.tile_size_px = 100;
        assert!(matches!(
            bad_tile.validate(),
            Err(StreamingError::InvalidTextureConfig { .. })
        ));

        let bad_border = sample_vt_desc(2, 8);
        assert!(matches!(
            bad_border.validate(),
            Err(StreamingError::InsufficientAnisoBorder { .. })
        ));
    }

    #[test]
    fn feedback_buffer_decoder_deduplicates_sorts_and_handles_high_tile_y() {
        let p_high = PageKey::new(7, 0, 512, 1025);
        let p_low = PageKey::new(7, 2, 1, 3);
        let mut words = Vec::new();
        words.extend_from_slice(&encode_feedback_word_triple(p_low, 500));
        words.extend_from_slice(&encode_feedback_word_triple(p_high, 1200));
        words.extend_from_slice(&encode_feedback_word_triple(p_high, 3400));

        let decoded = decode_feedback_buffer(&words).expect("decode ok");
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0].page, p_high);
        assert_eq!(decoded[0].screen_coverage_px, 3400);
        assert_eq!(decoded[0].hit_count, 2);
        assert_eq!(decoded[1].page, p_low);
        assert_eq!(decoded[1].hit_count, 1);

        assert!(matches!(
            decode_feedback_buffer(&[1, 2]),
            Err(StreamingError::FeedbackBufferMalformed { len: 2, stride: 3 })
        ));
    }

    #[test]
    fn sparse_page_table_tracks_mip_residency_bitmask_accurately() {
        let mut table = SparsePageTable::new();
        table
            .register_texture(sample_vt_desc(4, 16))
            .expect("register");

        let k0a = PageKey::new(42, 0, 0, 0);
        let k0b = PageKey::new(42, 0, 1, 0);
        let k2 = PageKey::new(42, 2, 0, 0);
        table
            .map_page(k0a, PhysicalSlot::new(0, 1))
            .expect("map 0a");
        table
            .map_page(k0b, PhysicalSlot::new(1, 1))
            .expect("map 0b");
        table.map_page(k2, PhysicalSlot::new(2, 1)).expect("map 2");

        assert_eq!(table.mapped_page_count(), 3);
        assert_eq!(table.lookup(k0a), Some(PhysicalSlot::new(0, 1)));
        let mask = table.mip_residency_mask(42);
        assert!(mask.is_resident(0));
        assert!(!mask.is_resident(1));
        assert!(mask.is_resident(2));
        assert_eq!(mask.finest_resident_mip(), Some(0));

        assert_eq!(table.unmap_page(k0a), Some(PhysicalSlot::new(0, 1)));
        assert!(table.mip_residency_mask(42).is_resident(0));
        assert_eq!(table.unmap_page(k0b), Some(PhysicalSlot::new(1, 1)));
        assert!(!table.mip_residency_mask(42).is_resident(0));
        assert_eq!(table.mip_residency_mask(42).finest_resident_mip(), Some(2));
    }

    #[test]
    fn all_five_io_backends_expose_valid_descriptors_and_target_mapping() {
        let descs = all_backend_descriptors();
        assert_eq!(descs.len(), 5);
        assert_eq!(
            descs.iter().map(|d| d.kind).collect::<Vec<_>>(),
            vec![
                IoBackendKind::NvmeIoUring,
                IoBackendKind::DirectStorageGpuDecomp,
                IoBackendKind::MetalFastResourceLoad,
                IoBackendKind::WebFetchRangeOpfs,
                IoBackendKind::OfflinePackArchive,
            ]
        );
        assert!(descs[1].supports_gpu_decompression);
        assert!(descs[2].supports_gpu_decompression);
        assert!(descs[3].supports_http_range_fetch);
        assert!(descs[4].offline_capable);
        assert_eq!(
            default_backend_for_target(PlatformRenderTarget::DesktopHardwareRt),
            IoBackendKind::DirectStorageGpuDecomp
        );
        assert_eq!(
            default_backend_for_target(PlatformRenderTarget::MobileHybridRt),
            IoBackendKind::MetalFastResourceLoad
        );
        assert_eq!(
            default_backend_for_target(PlatformRenderTarget::BrowserWebGpuPbr),
            IoBackendKind::WebFetchRangeOpfs
        );
    }

    #[test]
    fn offline_pack_archive_roundtrips_range_reads_and_cancels() {
        let mut archive = OfflinePackArchive::with_queue_depth(2);
        let page = PageKey::new(9, 1, 2, 3);
        let data = b"deterministic-virtual-texture-tile-payload".to_vec();
        let full_hash = archive.insert_page(page, data.clone());
        assert_eq!(archive.stored_checksum(page), Some(full_hash));

        let slice_hash = fnv1a_64(&data[14..21]);
        let id1 = archive
            .submit(PageIoRequest {
                request_id: 0,
                page,
                byte_offset: 14,
                byte_len: 7,
                expected_checksum: Some(slice_hash),
                priority: 10,
            })
            .expect("submit 1");
        let id2 = archive
            .submit(PageIoRequest {
                request_id: 0,
                page,
                byte_offset: 0,
                byte_len: 4,
                expected_checksum: None,
                priority: 1,
            })
            .expect("submit 2");
        assert!(matches!(
            archive.submit(PageIoRequest {
                request_id: 0,
                page,
                byte_offset: 0,
                byte_len: 4,
                expected_checksum: None,
                priority: 1,
            }),
            Err(StreamingError::IoQueueFull { capacity: 2, .. })
        ));
        assert!(archive.cancel(id2));
        assert!(!archive.cancel(id2));
        assert_eq!(archive.pending_count(), 1);

        let completed = archive.poll_completed(4).expect("poll ok");
        assert_eq!(completed.len(), 1);
        assert_eq!(completed[0].request_id, id1);
        assert_eq!(completed[0].data, b"virtual");
        assert_eq!(completed[0].checksum, slice_hash);
        assert_eq!(archive.completed_count(), 1);
        assert_eq!(archive.bytes_served(), 7);
    }

    #[test]
    fn offline_pack_archive_rejects_corrupted_data_missing_page_and_oob_range() {
        let mut archive = OfflinePackArchive::new();
        let page = PageKey::new(3, 0, 0, 0);
        let missing = PageKey::new(3, 0, 9, 9);
        let _ = archive.insert_page(page, vec![1, 2, 3, 4, 5, 6, 7, 8]);

        let _ = archive.submit(PageIoRequest {
            request_id: 0,
            page: missing,
            byte_offset: 0,
            byte_len: 4,
            expected_checksum: None,
            priority: 1,
        });
        assert!(matches!(
            archive.poll_completed(1),
            Err(StreamingError::IoPageNotFound { .. })
        ));

        let _ = archive.submit(PageIoRequest {
            request_id: 0,
            page,
            byte_offset: 4,
            byte_len: 8,
            expected_checksum: None,
            priority: 1,
        });
        assert!(matches!(
            archive.poll_completed(1),
            Err(StreamingError::IoRangeOutOfBounds { available: 8, .. })
        ));

        assert!(archive.corrupt_page_byte_for_test(page, 2));
        let _ = archive.submit(PageIoRequest {
            request_id: 0,
            page,
            byte_offset: 0,
            byte_len: 4,
            expected_checksum: None,
            priority: 1,
        });
        assert!(matches!(
            archive.poll_completed(1),
            Err(StreamingError::ChecksumMismatch { .. })
        ));
    }

    #[test]
    fn platform_io_models_enforce_alignment_and_deterministic_payloads() {
        for kind in [
            IoBackendKind::NvmeIoUring,
            IoBackendKind::DirectStorageGpuDecomp,
            IoBackendKind::MetalFastResourceLoad,
            IoBackendKind::WebFetchRangeOpfs,
        ] {
            let mut model_a = DeterministicPlatformIoModel::new(kind);
            let mut model_b = DeterministicPlatformIoModel::new(kind);
            let align = kind.descriptor().alignment_bytes;
            let page = PageKey::new(5, 3, 1, 2);

            assert!(matches!(
                model_a.submit(PageIoRequest {
                    request_id: 0,
                    page,
                    byte_offset: 1,
                    byte_len: 32,
                    expected_checksum: None,
                    priority: 5,
                }),
                Err(StreamingError::IoRangeOutOfBounds { .. })
            ));

            let req = PageIoRequest {
                request_id: 0,
                page,
                byte_offset: align * 2,
                byte_len: 32,
                expected_checksum: None,
                priority: 5,
            };
            let _ = model_a.submit(req).expect("submit a");
            let _ = model_b.submit(req).expect("submit b");
            let ca = model_a.poll_completed(1).expect("poll a");
            let cb = model_b.poll_completed(1).expect("poll b");
            assert_eq!(ca, cb);
            if kind == IoBackendKind::WebFetchRangeOpfs {
                assert_eq!(model_a.opfs_cache_hits(), 1);
            }
        }
    }

    #[test]
    fn budget_constants_and_target_caps_match_specification() {
        assert_eq!(DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME, 4 * 1024 * 1024);
        assert_eq!(MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME, 1536 * 1024);
        assert_eq!(
            max_upload_bytes_for_target(PlatformRenderTarget::DesktopHardwareRt),
            DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME
        );
        assert_eq!(
            max_upload_bytes_for_target(PlatformRenderTarget::MobileHybridRt),
            MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME
        );
        assert_eq!(
            max_upload_bytes_for_target(PlatformRenderTarget::BrowserWebGpuPbr),
            MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME
        );
    }

    #[test]
    fn upload_budget_never_overflows_on_burst_and_prioritizes_deterministically() {
        let mut budget = FrameUploadBudget::for_target(PlatformRenderTarget::MobileHybridRt);
        let mut queue = UploadPriorityQueue::new();

        // Low urgency large page (deferred) + high urgency pages + oversized page (rejected).
        let _ = queue
            .push(PageKey::new(1, 0, 0, 0), 1024 * 1024, 500, 1, 0)
            .expect("q1");
        let _ = queue
            .push(PageKey::new(1, 0, 1, 0), 1024 * 1024, 9000, 10, 0)
            .expect("q2");
        let _ = queue
            .push(PageKey::new(1, 1, 0, 0), 512 * 1024, 8000, 10, 0)
            .expect("q3");
        let _ = queue
            .push(PageKey::new(1, 2, 0, 0), 2 * 1024 * 1024, 9999, 99, 0)
            .expect("q4");
        let _ = queue
            .push(PageKey::new(1, 3, 0, 0), 256 * 1024, 100, 1, 0)
            .expect("q5");

        let drain = queue.drain_within_budget(&mut budget);
        assert_eq!(drain.oversized_rejected.len(), 1);
        assert_eq!(drain.oversized_rejected[0].page, PageKey::new(1, 2, 0, 0));
        assert_eq!(drain.scheduled.len(), 2);
        assert_eq!(drain.scheduled[0].page, PageKey::new(1, 0, 1, 0));
        assert_eq!(drain.scheduled[1].page, PageKey::new(1, 1, 0, 0));
        assert_eq!(
            drain.scheduled_bytes,
            MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME
        );
        assert_eq!(budget.remaining_bytes(), 0);
        assert_eq!(budget.utilization_bps(), 10_000);
        assert!(budget.check_conservation().is_ok());
        assert_eq!(drain.deferred_count, 2);

        budget.advance_frame();
        assert_eq!(budget.frame_index(), 1);
        let drain2 = queue.drain_within_budget(&mut budget);
        assert_eq!(drain2.scheduled.len(), 2);
        assert_eq!(drain2.scheduled_bytes, 1280 * 1024);
        assert!(queue.is_empty());
        assert!(budget.check_conservation().is_ok());
    }

    #[test]
    fn upload_budget_rejects_arithmetic_overflow_and_zero_limit() {
        assert!(matches!(
            FrameUploadBudget::new(0),
            Err(StreamingError::InvalidTextureConfig { .. })
        ));
        let mut budget = FrameUploadBudget::new(1024).expect("budget");
        budget.try_reserve(512).expect("reserve 512");
        assert!(matches!(
            budget.try_reserve(u64::MAX),
            Err(StreamingError::ArithmeticOverflow { .. })
        ));
        assert_eq!(budget.uploaded_bytes(), 512);
        assert!(matches!(
            budget.try_reserve(513),
            Err(StreamingError::UploadBudgetExceeded {
                requested_bytes: 513,
                remaining_bytes: 512,
                limit_bytes: 1024,
            })
        ));
        assert_eq!(budget.deferred_requests(), 1);
    }

    #[test]
    fn lru_pool_never_evicts_pinned_slots_and_fails_closed_atomically() {
        let mut pool = FencePinnedLruPool::new(3).expect("pool");
        let p0 = PageKey::new(1, 0, 0, 0);
        let p1 = PageKey::new(1, 0, 1, 0);
        let p2 = PageKey::new(1, 0, 2, 0);

        let s0 = pool.allocate_slot(p0, 1, 10).expect("s0");
        let s1 = pool.allocate_slot(p1, 2, 12).expect("s1");
        let s2 = pool.allocate_slot(p2, 3, 15).expect("s2");

        // All slots pinned beyond fence 9 -> PoolExhausted without mutation.
        assert!(matches!(
            pool.evict_lru(9, 1),
            Err(StreamingError::PoolExhausted {
                needed_slots: 1,
                free_slots: 0,
                evictable_slots: 0,
                pinned_slots: 3,
                completed_fence: 9,
            })
        ));
        assert_eq!(pool.occupied_count(), 3);

        // Requesting 2 slots when only 1 is evictable fails closed atomically.
        assert!(matches!(
            pool.evict_lru(10, 2),
            Err(StreamingError::PoolExhausted {
                needed_slots: 2,
                evictable_slots: 1,
                pinned_slots: 2,
                completed_fence: 10,
                ..
            })
        ));
        assert_eq!(pool.occupied_count(), 3);
        assert!(pool.verify_slot_live(s0).is_ok());

        // Touch s0 so s1 becomes LRU once fence 12 completes.
        pool.touch_slot(s0, 5).expect("touch s0");
        let evicted = pool.evict_lru(12, 1).expect("evict s1");
        assert_eq!(evicted.len(), 1);
        assert_eq!(evicted[0].page, p1);
        assert_eq!(evicted[0].slot_index, s1.slot_index);

        // Stale handle to s1 must fail closed.
        assert!(matches!(
            pool.verify_slot_live(s1),
            Err(StreamingError::StaleSlotGeneration {
                handle_generation: 1,
                current_generation: 2,
                ..
            })
        ));
        assert!(pool.verify_slot_live(s0).is_ok());
        assert!(pool.verify_slot_live(s2).is_ok());
        assert!(pool.verify_no_use_after_free().is_ok());
    }

    #[test]
    fn lru_pool_pin_extension_is_monotonic_and_rejects_duplicate_pages() {
        let mut pool = FencePinnedLruPool::new(2).expect("pool");
        let p0 = PageKey::new(2, 0, 0, 0);
        let s0 = pool.allocate_slot(p0, 1, 20).expect("s0");
        assert_eq!(pool.pin_slot(s0, 10).expect("pin lower"), 20);
        assert_eq!(pool.pin_slot(s0, 35).expect("pin higher"), 35);
        assert_eq!(pool.slot_pinned_fence(s0).expect("read pin"), 35);

        assert!(matches!(
            pool.allocate_slot(p0, 2, 20),
            Err(StreamingError::DuplicateResidentPage { .. })
        ));
        assert!(matches!(
            pool.verify_slot_live(PhysicalSlot::new(99, 1)),
            Err(StreamingError::SlotOutOfBounds {
                slot_index: 99,
                capacity: 2,
            })
        ));
        assert!(pool.verify_no_use_after_free().is_ok());
    }

    #[test]
    fn fv_hooks_validate_full_lifecycle_and_reject_illegal_transitions() {
        let final_state = verify_lifecycle_trace(
            PageLifecycleState::Requested,
            &[
                PageLifecycleEvent::DispatchIo,
                PageLifecycleEvent::IoComplete,
                PageLifecycleEvent::Pin { fence: 4 },
                PageLifecycleEvent::Pin { fence: 8 },
                PageLifecycleEvent::FenceCompleted { completed_fence: 8 },
                PageLifecycleEvent::Evict,
                PageLifecycleEvent::ReRequest,
            ],
        )
        .expect("valid trace");
        assert_eq!(final_state, PageLifecycleState::Requested);

        assert!(matches!(
            transition_page_state(
                PageLifecycleState::Requested,
                PageLifecycleEvent::IoComplete,
            ),
            Err(StreamingError::InvalidLifecycleTransition { .. })
        ));
        assert!(matches!(
            transition_page_state(
                PageLifecycleState::Pinned { until_fence: 10 },
                PageLifecycleEvent::FenceCompleted { completed_fence: 9 },
            ),
            Err(StreamingError::InvalidLifecycleTransition { .. })
        ));
        assert!(matches!(
            transition_page_state(
                PageLifecycleState::Pinned { until_fence: 10 },
                PageLifecycleEvent::Evict,
            ),
            Err(StreamingError::InvalidLifecycleTransition { .. })
        ));
        assert!(run_fv_hook_suite().all_passed);
    }

    #[test]
    fn showcase_report_is_deterministic_and_serde_roundtrips() {
        let first = run_asset_streaming_showcase();
        let second = run_asset_streaming_showcase();
        assert_eq!(first, second);
        assert_ne!(first.report_digest, 0);
        assert_eq!(first.backends.len(), 5);
        assert_eq!(first.decoded_feedback_pages, 3);
        assert!(first.aniso_16x_border_valid);
        assert_eq!(
            first.desktop_uploaded_bytes,
            DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME
        );
        assert_eq!(
            first.mobile_webgpu_uploaded_bytes,
            MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME
        );
        assert_eq!(first.archive_verified_pages, 1);
        assert!(first.eviction_safety_verified);
        assert!(first.fv_readiness.all_passed);

        let json = serde_json::to_string(&first).expect("serialize");
        let restored: AssetStreamingReport = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(first, restored);
    }

    #[test]
    fn fv_bounds_and_conservation_helpers_handle_boundaries_and_overflow() {
        assert_eq!(check_slot_index_bounds(3, 4), Ok(3));
        assert!(matches!(
            check_slot_index_bounds(4, 4),
            Err(StreamingError::SlotOutOfBounds {
                slot_index: 4,
                capacity: 4,
            })
        ));
        let proof = check_upload_budget_conservation(1024, &[256, 512]).expect("conserved");
        assert_eq!(proof.scheduled_bytes, 768);
        assert_eq!(proof.remaining_bytes, 256);
        assert_eq!(proof.upload_count, 2);
        assert!(matches!(
            check_upload_budget_conservation(1024, &[u64::MAX, 1]),
            Err(StreamingError::UploadBudgetExceeded { .. })
        ));
        assert!(matches!(
            check_upload_budget_conservation(u64::MAX, &[u64::MAX, 1]),
            Err(StreamingError::ArithmeticOverflow { .. })
        ));
        assert!(matches!(
            verify_fence_ordering_model(10, &[(9, true), (11, true)]),
            Err(StreamingError::UseAfterFreeDetected { .. })
        ));
    }

    #[test]
    fn lru_pool_zero_evict_is_noop_and_mip_mask_tracks_all_levels() {
        let mut pool = FencePinnedLruPool::new(1).expect("pool");
        assert!(pool.evict_lru(0, 0).expect("noop").is_empty());
        assert!(matches!(
            FencePinnedLruPool::new(0),
            Err(StreamingError::InvalidTextureConfig { .. })
        ));

        let mut mask = MipResidencyMask::EMPTY;
        assert_eq!(mask.finest_resident_mip(), None);
        mask.set(15);
        mask.set(3);
        mask.set(16); // out of range ignored safely
        assert_eq!(mask.resident_count(), 2);
        assert_eq!(mask.finest_resident_mip(), Some(3));
        mask.clear(3);
        assert_eq!(mask.finest_resident_mip(), Some(15));
    }
}
