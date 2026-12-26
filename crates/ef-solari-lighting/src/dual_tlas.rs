//! Dual-TLAS (`current` + `previous`) arena budget & lifecycle auditor.
//!
//! Backs double-buffered top-level acceleration-structure instance buffers with
//! `ef_gpu_arena_verifier::GpuArenaAllocator` (`GpuArenaKind::TlasInstances`) and
//! records explicit upstream Solari 0.20 compute-pass hook descriptors.

use ef_gpu_arena_verifier::{
    GpuArenaAllocator, GpuArenaKind, GpuResourceHandle, align_up_checked, high_water_ratio_bps,
};
use serde::{Deserialize, Serialize};

use crate::SolariError;

/// Byte footprint per TLAS instance entry in the double-buffered instance arena.
pub const UPSTREAM_TLAS_INSTANCE_ENTRY_BYTES: u64 = 64;

/// Required byte alignment matching `GpuArenaKind::TlasInstances`.
pub const TLAS_ALIGNMENT_BYTES: u64 = GpuArenaKind::TlasInstances.default_alignment();

/// Upstream Solari 0.20 pipeline hook referenced by the dual-TLAS contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UpstreamSolariHookKind {
    /// GPU compute pass that populates per-frame TLAS instance buffers.
    SetupTlasInstances,
    /// Temporal multiple-importance sampling over current and previous TLAS snapshots.
    DualTlasTemporalMis,
    /// Sparse atomic GPU buffer compaction contract.
    AtomicSparseBufferVec,
}

/// Declarative descriptor for an upstream Solari 0.20 compute/resource hook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpstreamHookDescriptor {
    /// Hook category.
    pub kind: UpstreamSolariHookKind,
    /// Canonical upstream pass or resource name.
    pub pass_name: String,
    /// Minimum buffer alignment required by the hook in bytes.
    pub required_alignment_bytes: u64,
    /// Whether this hook is active for the current frame.
    pub active: bool,
}

/// Live allocation record for one half of the double-buffered TLAS ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TlasFrameSlot {
    /// Generation-tagged arena handle inside `GpuArenaKind::TlasInstances`.
    pub handle: GpuResourceHandle,
    /// Number of TLAS instances written into this slot.
    pub instance_count: u32,
    /// Logical byte span populated by `instance_count` entries.
    pub byte_len: u64,
    /// Fixed slot reservation inside the double-buffered arena (prevents fragmentation).
    pub reserved_bytes: u64,
    /// Monotonic frame index that produced this snapshot.
    pub frame_index: u64,
}

/// Deterministic lifecycle and memory audit emitted after a dual-TLAS frame swap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DualTlasBudgetAudit {
    /// Frame index represented by this audit snapshot.
    pub frame_index: u64,
    /// Live bytes held by the current-frame TLAS buffer.
    pub current_bytes: u64,
    /// Live bytes held by the previous-frame TLAS buffer.
    pub previous_bytes: u64,
    /// Combined live bytes inside the backing arena.
    pub total_live_bytes: u64,
    /// Fixed capacity of the backing arena in bytes.
    pub arena_capacity_bytes: u64,
    /// Peak arena utilization ratio in basis points (`0..=10_000`).
    pub high_water_ratio_bps: u32,
    /// Whether the swap preserved valid disjoint current/previous slots.
    pub swapped_cleanly: bool,
    /// Whether all retired slots were reclaimed with zero leaked bytes.
    pub zero_leak_verified: bool,
    /// Whether `live_bytes + free_bytes == capacity_bytes` passed.
    pub conservation_verified: bool,
    /// Upstream Solari 0.20 hook descriptors attached to this frame.
    pub hooks: Vec<UpstreamHookDescriptor>,
}

/// Double-buffered TLAS instance arena enforcing deterministic swap/retire semantics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DualTlasArena {
    allocator: GpuArenaAllocator,
    current: Option<TlasFrameSlot>,
    previous: Option<TlasFrameSlot>,
    frame_index: u64,
    max_instances_per_frame: u32,
    per_frame_reserved_bytes: u64,
}

impl DualTlasArena {
    /// Construct a double-buffered TLAS arena sized for `max_instances_per_frame` per snapshot.
    pub fn new(max_instances_per_frame: u32) -> Result<Self, SolariError> {
        if max_instances_per_frame == 0 {
            return Err(SolariError::TlasCapacityExceeded {
                requested_instances: 0,
                max_instances: 0,
            });
        }
        let per_frame_raw = (max_instances_per_frame as u64)
            .checked_mul(UPSTREAM_TLAS_INSTANCE_ENTRY_BYTES)
            .ok_or(SolariError::ArithmeticOverflow("tlas per-frame bytes"))?;
        let per_frame_reserved_bytes = align_up_checked(per_frame_raw, TLAS_ALIGNMENT_BYTES)
            .ok_or(SolariError::ArithmeticOverflow("tlas aligned bytes"))?;
        let capacity_bytes = per_frame_reserved_bytes
            .checked_mul(2)
            .ok_or(SolariError::ArithmeticOverflow("dual-tlas capacity"))?;

        let allocator = GpuArenaAllocator::new(GpuArenaKind::TlasInstances, capacity_bytes, 4)?;
        Ok(Self {
            allocator,
            current: None,
            previous: None,
            frame_index: 0,
            max_instances_per_frame,
            per_frame_reserved_bytes,
        })
    }

    /// Fixed byte capacity of the backing `TlasInstances` arena.
    #[must_use]
    pub const fn capacity_bytes(&self) -> u64 {
        self.allocator.capacity_bytes()
    }

    /// Currently live bytes across both `current` and `previous` snapshots.
    #[must_use]
    pub const fn live_bytes(&self) -> u64 {
        self.allocator.live_bytes()
    }

    /// Maximum TLAS instances allowed in a single frame snapshot.
    #[must_use]
    pub const fn max_instances_per_frame(&self) -> u32 {
        self.max_instances_per_frame
    }

    /// Monotonic frame counter incremented on each completed swap.
    #[must_use]
    pub const fn current_frame_index(&self) -> u64 {
        self.frame_index
    }

    /// Active current-frame snapshot slot, if populated.
    #[must_use]
    pub const fn current_slot(&self) -> Option<TlasFrameSlot> {
        self.current
    }

    /// Active previous-frame snapshot slot retained for temporal MIS, if populated.
    #[must_use]
    pub const fn previous_slot(&self) -> Option<TlasFrameSlot> {
        self.previous
    }

    /// Canonical upstream Solari 0.20 hook descriptors for this dual-TLAS arena.
    #[must_use]
    pub fn upstream_hooks(active: bool) -> Vec<UpstreamHookDescriptor> {
        vec![
            UpstreamHookDescriptor {
                kind: UpstreamSolariHookKind::SetupTlasInstances,
                pass_name: "setup_tlas_instances".to_string(),
                required_alignment_bytes: TLAS_ALIGNMENT_BYTES,
                active,
            },
            UpstreamHookDescriptor {
                kind: UpstreamSolariHookKind::DualTlasTemporalMis,
                pass_name: "dual_tlas_temporal_mis".to_string(),
                required_alignment_bytes: TLAS_ALIGNMENT_BYTES,
                active,
            },
            UpstreamHookDescriptor {
                kind: UpstreamSolariHookKind::AtomicSparseBufferVec,
                pass_name: "atomic_sparse_buffer_vec".to_string(),
                required_alignment_bytes: 16,
                active,
            },
        ]
    }

    /// Advance one frame: retire old `previous`, rotate `current` -> `previous`, and
    /// allocate a fresh `current` TLAS buffer of `instance_count` entries.
    pub fn swap_frame(&mut self, instance_count: u32) -> Result<DualTlasBudgetAudit, SolariError> {
        if instance_count > self.max_instances_per_frame {
            return Err(SolariError::TlasCapacityExceeded {
                requested_instances: instance_count,
                max_instances: self.max_instances_per_frame,
            });
        }

        self.allocator.begin_frame()?;

        if let Some(old_prev) = self.previous.take() {
            self.allocator.free(old_prev.handle)?;
        }
        self.previous = self.current.take();

        if instance_count > 0 {
            let byte_len = (instance_count as u64)
                .checked_mul(UPSTREAM_TLAS_INSTANCE_ENTRY_BYTES)
                .ok_or(SolariError::ArithmeticOverflow("tlas instance span"))?;
            // Reserve the fixed half-buffer span so variable-sized frames ping-pong cleanly
            // with zero external fragmentation inside the 2x arena.
            let handle =
                self.allocator
                    .alloc(self.per_frame_reserved_bytes, TLAS_ALIGNMENT_BYTES, false)?;
            self.current = Some(TlasFrameSlot {
                handle,
                instance_count,
                byte_len,
                reserved_bytes: self.per_frame_reserved_bytes,
                frame_index: self.frame_index,
            });
        }

        if let Some(cur) = self.current {
            self.allocator.verify_handle_live(cur.handle)?;
        }
        if let Some(prev) = self.previous {
            self.allocator.verify_handle_live(prev.handle)?;
        }

        let current_bytes = self.current.map_or(0, |slot| slot.byte_len);
        let previous_bytes = self.previous.map_or(0, |slot| slot.byte_len);
        let current_reserved = self.current.map_or(0, |slot| slot.reserved_bytes);
        let previous_reserved = self.previous.map_or(0, |slot| slot.reserved_bytes);
        let total_live_bytes = self.allocator.live_bytes();
        let conservation_verified = self.allocator.check_conservation().is_ok();
        let zero_leak_verified = total_live_bytes == current_reserved + previous_reserved
            && current_bytes <= current_reserved
            && previous_bytes <= previous_reserved;

        let swapped_cleanly = match (self.current, self.previous) {
            (Some(c), Some(p)) => c.handle.byte_offset != p.handle.byte_offset,
            _ => true,
        };

        self.allocator.end_frame()?;
        let frame_index = self.frame_index;
        self.frame_index = self
            .frame_index
            .checked_add(1)
            .ok_or(SolariError::ArithmeticOverflow("tlas frame index"))?;

        Ok(DualTlasBudgetAudit {
            frame_index,
            current_bytes,
            previous_bytes,
            total_live_bytes,
            arena_capacity_bytes: self.allocator.capacity_bytes(),
            high_water_ratio_bps: high_water_ratio_bps(
                self.allocator.peak_live_bytes(),
                self.allocator.capacity_bytes(),
            ),
            swapped_cleanly,
            zero_leak_verified,
            conservation_verified,
            hooks: Self::upstream_hooks(true),
        })
    }

    /// Retire both `current` and `previous` snapshots and prove exact zero-leak reclamation.
    pub fn retire_all(&mut self) -> Result<(), SolariError> {
        if let Some(cur) = self.current.take() {
            self.allocator.free(cur.handle)?;
        }
        if let Some(prev) = self.previous.take() {
            self.allocator.free(prev.handle)?;
        }
        self.allocator.check_conservation()?;
        if self.allocator.live_bytes() != 0 {
            return Err(SolariError::TlasLeakDetected {
                leaked_bytes: self.allocator.live_bytes(),
            });
        }
        Ok(())
    }

    /// Run a deterministic multi-frame swap soak and verify zero leaks on shutdown.
    pub fn audit_soak(
        max_instances_per_frame: u32,
        frame_count: u32,
        instances_per_frame: u32,
    ) -> Result<DualTlasBudgetAudit, SolariError> {
        let mut arena = Self::new(max_instances_per_frame)?;
        let mut last = DualTlasBudgetAudit {
            frame_index: 0,
            current_bytes: 0,
            previous_bytes: 0,
            total_live_bytes: 0,
            arena_capacity_bytes: arena.capacity_bytes(),
            high_water_ratio_bps: 0,
            swapped_cleanly: true,
            zero_leak_verified: true,
            conservation_verified: true,
            hooks: Self::upstream_hooks(false),
        };
        for frame in 0..frame_count {
            let count = if frame % 5 == 0 {
                instances_per_frame
                    .saturating_sub(instances_per_frame / 4)
                    .max(1)
            } else {
                instances_per_frame
            };
            last = arena.swap_frame(count)?;
        }
        arena.retire_all()?;
        last.zero_leak_verified = last.zero_leak_verified && arena.live_bytes() == 0;
        Ok(last)
    }
}
