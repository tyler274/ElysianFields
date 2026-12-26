//! Fixed 48-byte `FrameStatGpu` ring buffer telemetry and arena conservation audit.
//!
//! Records are 16-byte aligned (`48 % 16 == 0`), serialized in deterministic little-endian byte
//! order, and read back only in bulk at shutdown or explicit capture. Memory conservation across
//! multi-frame swarm soaks is audited directly through `ef_gpu_arena_verifier::GpuArenaAllocator`.

use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind, align_up_checked};
use serde::{Deserialize, Serialize};

use crate::SwarmError;

/// Exact byte size of one `FrameStatGpu` ring record (`12 x u32 = 48`, 16-byte aligned).
pub const FRAME_STAT_GPU_BYTES: usize = 48;

/// Required byte alignment for `FrameStatGpu` buffers inside GPU arenas.
pub const FRAME_STAT_GPU_ALIGN: u64 = 16;

/// Flag bit set when ping-pong compaction ran during the frame.
pub const FRAME_STAT_FLAG_COMPACTED: u32 = 1 << 0;

/// Flag bit set when an explicit `sync` reconciliation barrier ran during the frame.
pub const FRAME_STAT_FLAG_SYNC_BARRIER: u32 = 1 << 1;

/// Flag bit set on shutdown/capture bulk read-back records.
pub const FRAME_STAT_FLAG_CAPTURE_READY: u32 = 1 << 2;

/// Fixed 48-byte GPU telemetry record written into [`FrameStatRing`] without mid-frame read-back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameStatGpu {
    /// Offset 0: Frame index.
    pub frame_index: u32,
    /// Offset 4: Live `TokenSwarm` count after compaction.
    pub token_live: u32,
    /// Offset 8: Live `VfxAuraParticle` count after compaction.
    pub vfx_live: u32,
    /// Offset 12: Live `FoilBurstShard` count after compaction.
    pub foil_live: u32,
    /// Offset 16: Live `StrandProxy` count after compaction.
    pub strand_live: u32,
    /// Offset 20: Entities spawned during this frame.
    pub spawned_count: u32,
    /// Offset 24: Logically deleted entities reclaimed during compaction.
    pub reclaimed_count: u32,
    /// Offset 28: Total indirect compute workgroups dispatched.
    pub dispatched_groups: u32,
    /// Offset 32: Zero-population stages skipped.
    pub skipped_dispatches: u32,
    /// Offset 36: Host CPU overhead in basis points (`500` bps = `5.0%`).
    pub cpu_overhead_bps: u32,
    /// Offset 40: Current `sync` barrier epoch.
    pub sync_epoch: u32,
    /// Offset 44: Bitfield flags (`FRAME_STAT_FLAG_*`).
    pub flags: u32,
}

impl FrameStatGpu {
    /// Sum of live entities across all 4 archetype counters.
    #[must_use]
    pub const fn total_live(self) -> u64 {
        (self.token_live as u64)
            + (self.vfx_live as u64)
            + (self.foil_live as u64)
            + (self.strand_live as u64)
    }

    /// Encode this record as an exact 48-byte deterministic little-endian payload.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; FRAME_STAT_GPU_BYTES] {
        let mut out = [0_u8; FRAME_STAT_GPU_BYTES];
        out[0..4].copy_from_slice(&self.frame_index.to_le_bytes());
        out[4..8].copy_from_slice(&self.token_live.to_le_bytes());
        out[8..12].copy_from_slice(&self.vfx_live.to_le_bytes());
        out[12..16].copy_from_slice(&self.foil_live.to_le_bytes());
        out[16..20].copy_from_slice(&self.strand_live.to_le_bytes());
        out[20..24].copy_from_slice(&self.spawned_count.to_le_bytes());
        out[24..28].copy_from_slice(&self.reclaimed_count.to_le_bytes());
        out[28..32].copy_from_slice(&self.dispatched_groups.to_le_bytes());
        out[32..36].copy_from_slice(&self.skipped_dispatches.to_le_bytes());
        out[36..40].copy_from_slice(&self.cpu_overhead_bps.to_le_bytes());
        out[40..44].copy_from_slice(&self.sync_epoch.to_le_bytes());
        out[44..48].copy_from_slice(&self.flags.to_le_bytes());
        out
    }

    /// Decode a 48-byte little-endian payload back into [`FrameStatGpu`].
    #[must_use]
    pub fn from_le_bytes(bytes: [u8; FRAME_STAT_GPU_BYTES]) -> Self {
        let read = |offset: usize| -> u32 {
            u32::from_le_bytes([
                bytes[offset],
                bytes[offset + 1],
                bytes[offset + 2],
                bytes[offset + 3],
            ])
        };
        Self {
            frame_index: read(0),
            token_live: read(4),
            vfx_live: read(8),
            foil_live: read(12),
            strand_live: read(16),
            spawned_count: read(20),
            reclaimed_count: read(24),
            dispatched_groups: read(28),
            skipped_dispatches: read(32),
            cpu_overhead_bps: read(36),
            sync_epoch: read(40),
            flags: read(44),
        }
    }
}

/// Fixed-capacity ring buffer storing packed 48-byte [`FrameStatGpu`] records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameStatRing {
    capacity_records: u32,
    bytes: Vec<u8>,
    write_cursor: u32,
    total_written: u64,
    bulk_readback_calls: u64,
}

impl FrameStatRing {
    /// Allocate a fixed ring holding up to `capacity_records` packed 48-byte records.
    pub fn new(capacity_records: u32) -> Result<Self, SwarmError> {
        if capacity_records == 0 {
            return Err(SwarmError::InvalidCapacity {
                detail: "FrameStatRing capacity must be greater than zero",
            });
        }
        let byte_len = usize::try_from(capacity_records)
            .ok()
            .and_then(|n| n.checked_mul(FRAME_STAT_GPU_BYTES))
            .ok_or(SwarmError::ArithmeticOverflow {
                context: "FrameStatRing byte buffer size",
            })?;
        Ok(Self {
            capacity_records,
            bytes: vec![0_u8; byte_len],
            write_cursor: 0,
            total_written: 0,
            bulk_readback_calls: 0,
        })
    }

    /// Fixed record capacity.
    #[must_use]
    pub const fn capacity(&self) -> u32 {
        self.capacity_records
    }

    /// Number of populated records currently stored (clamped to `capacity`).
    #[must_use]
    pub fn len(&self) -> usize {
        self.total_written.min(u64::from(self.capacity_records)) as usize
    }

    /// Return `true` when zero records have been written.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.total_written == 0
    }

    /// Fixed byte size of the backing ring buffer.
    #[must_use]
    pub fn byte_len(&self) -> usize {
        self.bytes.len()
    }

    /// Total records appended since ring creation (including wrapped overwrites).
    #[must_use]
    pub const fn total_written(&self) -> u64 {
        self.total_written
    }

    /// Number of explicit bulk read-back captures executed on this ring.
    #[must_use]
    pub const fn bulk_readback_calls(&self) -> u64 {
        self.bulk_readback_calls
    }

    /// Write one 48-byte record into the next ring slot without allocating or reading back.
    /// Returns the written slot index.
    pub fn push(&mut self, stat: FrameStatGpu) -> u32 {
        let slot = self.write_cursor;
        let offset = (slot as usize) * FRAME_STAT_GPU_BYTES;
        let encoded = stat.to_le_bytes();
        self.bytes[offset..offset + FRAME_STAT_GPU_BYTES].copy_from_slice(&encoded);
        self.write_cursor = (slot + 1) % self.capacity_records;
        self.total_written = self.total_written.saturating_add(1);
        slot
    }

    /// Perform an explicit bulk read-back at shutdown or capture, returning retained records in
    /// chronological order (oldest to newest).
    pub fn bulk_readback_at_capture(&mut self) -> Vec<FrameStatGpu> {
        self.bulk_readback_calls = self.bulk_readback_calls.saturating_add(1);
        let count = self.len();
        let cap = self.capacity_records as usize;
        let start = if self.total_written >= u64::from(self.capacity_records) {
            self.write_cursor as usize
        } else {
            0
        };
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let slot = (start + i) % cap;
            let offset = slot * FRAME_STAT_GPU_BYTES;
            let mut raw = [0_u8; FRAME_STAT_GPU_BYTES];
            raw.copy_from_slice(&self.bytes[offset..offset + FRAME_STAT_GPU_BYTES]);
            let mut record = FrameStatGpu::from_le_bytes(raw);
            record.flags |= FRAME_STAT_FLAG_CAPTURE_READY;
            out.push(record);
        }
        out
    }

    /// Deterministic FNV-1a 64-bit digest covering the ring's raw byte payload and cursor state.
    #[must_use]
    pub fn digest(&self) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for &byte in &self.bytes {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3_u64);
        }
        for byte in self.total_written.to_le_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3_u64);
        }
        hash
    }
}

/// Result of auditing swarm SoA, dense index, telemetry ring, and transient frame allocations
/// inside `ef_gpu_arena_verifier::GpuArenaAllocator`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaConservationAudit {
    /// Number of frame boundaries verified under the arena allocator.
    pub frames_audited: u32,
    /// Fixed arena capacity in bytes.
    pub capacity_bytes: u64,
    /// Peak concurrent live bytes recorded across the soak.
    pub peak_live_bytes: u64,
    /// Remaining live bytes after shutdown frees (must be `0`).
    pub end_live_bytes: u64,
    /// Leaked bytes detected (`0` when clean).
    pub leaked_bytes: u64,
    /// Peak utilization ratio in basis points (`0..=10_000`).
    pub high_water_ratio_bps: u32,
    /// Total allocations issued.
    pub total_allocs: u64,
    /// Total allocations cleanly released.
    pub total_frees: u64,
    /// `true` when exact conservation held at every frame boundary and shutdown reached zero live bytes.
    pub conservation_verified: bool,
}

/// Audit persistent and transient swarm allocations across `frame_count` frames via
/// `ef_gpu_arena_verifier::GpuArenaAllocator`, enforcing exact byte conservation and zero leaks.
pub fn audit_swarm_arena_conservation(
    sub_ecs_soa_bytes: u64,
    entity_index_bytes: u64,
    ring_capacity_records: u32,
    frame_count: u32,
) -> Result<ArenaConservationAudit, SwarmError> {
    if ring_capacity_records == 0 || frame_count == 0 {
        return Err(SwarmError::InvalidCapacity {
            detail: "ring_capacity_records and frame_count must be greater than zero",
        });
    }

    let aligned_soa = align_up_checked(
        sub_ecs_soa_bytes.max(FRAME_STAT_GPU_ALIGN),
        FRAME_STAT_GPU_ALIGN,
    )
    .ok_or(SwarmError::ArithmeticOverflow {
        context: "align SoA buffer bytes",
    })?;
    let aligned_index = align_up_checked(
        entity_index_bytes.max(FRAME_STAT_GPU_ALIGN),
        FRAME_STAT_GPU_ALIGN,
    )
    .ok_or(SwarmError::ArithmeticOverflow {
        context: "align dense entity index bytes",
    })?;
    let ring_bytes = u64::from(ring_capacity_records)
        .checked_mul(FRAME_STAT_GPU_BYTES as u64)
        .ok_or(SwarmError::ArithmeticOverflow {
            context: "FrameStatRing arena allocation size",
        })?;
    let aligned_ring = align_up_checked(ring_bytes, FRAME_STAT_GPU_ALIGN).ok_or(
        SwarmError::ArithmeticOverflow {
            context: "align FrameStatRing bytes",
        },
    )?;

    let transient_indirect_bytes: u64 = 64;
    let transient_command_bytes: u64 = 256;

    let capacity_bytes = aligned_soa
        .checked_add(aligned_index)
        .and_then(|s| s.checked_add(aligned_ring))
        .and_then(|s| s.checked_add(transient_indirect_bytes))
        .and_then(|s| s.checked_add(transient_command_bytes))
        .and_then(|s| s.checked_add(1024))
        .ok_or(SwarmError::ArithmeticOverflow {
            context: "swarm arena capacity sum",
        })?;

    let mut arena = GpuArenaAllocator::new(GpuArenaKind::StagingUploadRing, capacity_bytes, 32)?;
    let mut total_allocs = 0_u64;
    let mut total_frees = 0_u64;

    let h_soa = arena.alloc(aligned_soa, FRAME_STAT_GPU_ALIGN, false)?;
    let h_index = arena.alloc(aligned_index, FRAME_STAT_GPU_ALIGN, false)?;
    let h_ring = arena.alloc(aligned_ring, FRAME_STAT_GPU_ALIGN, false)?;
    total_allocs += 3;
    arena.check_conservation()?;

    for _ in 0..frame_count {
        arena.begin_frame()?;
        let h_indirect = arena.alloc(transient_indirect_bytes, FRAME_STAT_GPU_ALIGN, true)?;
        let h_cmd = arena.alloc(transient_command_bytes, FRAME_STAT_GPU_ALIGN, true)?;
        total_allocs += 2;
        arena.check_conservation()?;
        arena.free(h_cmd)?;
        arena.free(h_indirect)?;
        total_frees += 2;
        arena.end_frame()?;
    }

    arena.free(h_ring)?;
    arena.free(h_index)?;
    arena.free(h_soa)?;
    total_frees += 3;
    arena.check_conservation()?;

    let end_live_bytes = arena.live_bytes();
    let conservation_verified =
        end_live_bytes == 0 && arena.free_bytes() == capacity_bytes && total_allocs == total_frees;

    Ok(ArenaConservationAudit {
        frames_audited: frame_count,
        capacity_bytes,
        peak_live_bytes: arena.peak_live_bytes(),
        end_live_bytes,
        leaked_bytes: end_live_bytes,
        high_water_ratio_bps: arena.high_water_ratio_bps(),
        total_allocs,
        total_frees,
        conservation_verified,
    })
}
