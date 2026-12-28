//! Fixed-budget GPU slab/ring allocators, generation-tagged resource handles,
//! exact byte-conservation checks, and overflow-free alignment/ring helpers.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Canonical bounded GPU memory arenas audited across target hardware tiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GpuArenaKind {
    /// Bottom-level acceleration structure build and refit scratch arena.
    BlasScratch,
    /// Top-level acceleration structure instance buffer arena.
    TlasInstances,
    /// Spatiotemporal ReSTIR reservoir ring buffer arena.
    RestirReservoirRing,
    /// LRU-managed texture and compressed material atlas pool.
    TextureLruPool,
    /// Transient host-to-device staging upload ring buffer.
    StagingUploadRing,
    /// 16-byte-aligned hosiery and lace uniform parameter buffer arena.
    HosieryUniformBuffer,
}

impl GpuArenaKind {
    /// Ordered list of every tracked GPU memory arena.
    pub const ALL: [Self; 6] = [
        Self::BlasScratch,
        Self::TlasInstances,
        Self::RestirReservoirRing,
        Self::TextureLruPool,
        Self::StagingUploadRing,
        Self::HosieryUniformBuffer,
    ];

    /// Stable lowercase label for deterministic digests and diagnostics.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::BlasScratch => "blas_scratch",
            Self::TlasInstances => "tlas_instances",
            Self::RestirReservoirRing => "restir_reservoir_ring",
            Self::TextureLruPool => "texture_lru_pool",
            Self::StagingUploadRing => "staging_upload_ring",
            Self::HosieryUniformBuffer => "hosiery_uniform_buffer",
        }
    }

    /// Default power-of-two byte alignment required for allocations in this arena.
    #[must_use]
    pub const fn default_alignment(self) -> u64 {
        match self {
            Self::BlasScratch | Self::StagingUploadRing | Self::TextureLruPool => 256,
            Self::TlasInstances | Self::RestirReservoirRing | Self::HosieryUniformBuffer => 16,
        }
    }
}

/// Generation-tagged handle referencing a live sub-allocation inside one arena.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GpuResourceHandle {
    /// Owning GPU arena kind.
    pub arena_kind: GpuArenaKind,
    /// Slot index inside the owning arena table.
    pub slot_index: u32,
    /// Monotonic generation tag distinguishing recycled slots.
    pub generation: u32,
    /// Start byte offset within the owning arena.
    pub byte_offset: u64,
    /// Exact requested byte length of the live allocation.
    pub byte_len: u64,
}

/// Typed errors emitted by bounded GPU arena allocation, lifetime, and budget checks.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ArenaError {
    /// Arena lacked sufficient aligned contiguous space or free slot capacity.
    #[error(
        "arena '{arena}' out of capacity: requested {requested} bytes, available {available} bytes",
        arena = .arena.label()
    )]
    OutOfCapacity {
        /// Arena that could not satisfy the allocation.
        arena: GpuArenaKind,
        /// Requested byte length.
        requested: u64,
        /// Total currently free bytes in the arena.
        available: u64,
    },
    /// Caller attempted to allocate zero bytes.
    #[error("arena '{arena}' rejected zero-length allocation", arena = .arena.label())]
    ZeroLengthAllocation {
        /// Arena that rejected the zero-length request.
        arena: GpuArenaKind,
    },
    /// Caller supplied a zero or non-power-of-two byte alignment.
    #[error(
        "arena '{arena}' rejected invalid alignment {align} (must be non-zero power of two)",
        arena = .arena.label()
    )]
    UnalignedAllocation {
        /// Arena that rejected the alignment.
        arena: GpuArenaKind,
        /// Invalid alignment value.
        align: u64,
    },
    /// Caller attempted to free a handle whose generation was most recently released.
    #[error(
        "double free detected in arena '{arena}' slot {slot_index} (gen {generation})",
        arena = .arena.label()
    )]
    DoubleFree {
        /// Arena owning the slot.
        arena: GpuArenaKind,
        /// Slot index referenced by the handle.
        slot_index: u32,
        /// Generation value presented twice.
        generation: u32,
    },
    /// Caller presented a stale, forged, out-of-range, or mismatched handle.
    #[error(
        "use-after-free or invalid handle in arena '{arena}' slot {slot_index} (handle gen {handle_generation}, current gen {current_generation})",
        arena = .arena.label()
    )]
    UseAfterFree {
        /// Arena receiving the stale handle.
        arena: GpuArenaKind,
        /// Slot index referenced by the handle.
        slot_index: u32,
        /// Generation embedded in the rejected handle.
        handle_generation: u32,
        /// Current authoritative generation stored by the slot (0 when out of range).
        current_generation: u32,
    },
    /// Caller presented a handle belonging to a different arena.
    #[error(
        "handle arena mismatch: expected '{expected}', got '{actual}'",
        expected = .expected.label(),
        actual = .actual.label()
    )]
    WrongArena {
        /// Owning arena expected by the method receiver.
        expected: GpuArenaKind,
        /// Arena recorded inside the handle.
        actual: GpuArenaKind,
    },
    /// Frame boundary closed while one or more transient allocations remained live.
    #[error(
        "transient leak detected in arena '{arena}': {live_transient_count} live allocation(s) totaling {leaked_bytes} bytes",
        arena = .arena.label()
    )]
    TransientLeakDetected {
        /// Arena holding leaked frame-transient allocations.
        arena: GpuArenaKind,
        /// Count of live transient allocations still unreleased.
        live_transient_count: usize,
        /// Total bytes pinned by leaked transient allocations.
        leaked_bytes: u64,
    },
    /// Observed or configured arena footprint exceeded the target tier byte limit.
    #[error(
        "VRAM tier '{profile}' exceeded for arena '{arena}': observed {observed_bytes} bytes > limit {limit_bytes} bytes",
        arena = .arena.label()
    )]
    VramTierExceeded {
        /// Target profile label whose budget was exceeded.
        profile: &'static str,
        /// Arena exceeding its budget cap.
        arena: GpuArenaKind,
        /// Observed byte count.
        observed_bytes: u64,
        /// Hard maximum permitted byte count.
        limit_bytes: u64,
    },
    /// Internal byte conservation or range-disjointness invariant failed.
    #[error(
        "conservation broken in arena '{arena}': live {live_bytes} + free {free_bytes} != capacity {capacity_bytes}",
        arena = .arena.label()
    )]
    ConservationBroken {
        /// Arena failing the conservation check.
        arena: GpuArenaKind,
        /// Observed live byte total.
        live_bytes: u64,
        /// Observed free byte total.
        free_bytes: u64,
        /// Configured total capacity.
        capacity_bytes: u64,
    },
    /// Invalid frame lifecycle transition (nested begin or unmatched end).
    #[error("frame state violation: {detail}")]
    FrameStateViolation {
        /// Description of the illegal frame transition.
        detail: &'static str,
    },
    /// Arena construction requested zero slots or capacity overflow.
    #[error(
        "invalid capacity for arena '{arena}': {capacity_bytes} bytes, {max_slots} max slots",
        arena = .arena.label()
    )]
    InvalidCapacity {
        /// Arena being constructed.
        arena: GpuArenaKind,
        /// Requested byte capacity.
        capacity_bytes: u64,
        /// Requested maximum slot count.
        max_slots: usize,
    },
    /// Checked integer arithmetic prevented overflow.
    #[error("arithmetic overflow prevented: {context}")]
    ArithmeticOverflow {
        /// Operation that would have overflowed.
        context: &'static str,
    },
}

/// Return `true` when `align` is non-zero and an exact power of two.
#[must_use]
pub const fn is_valid_alignment(align: u64) -> bool {
    align != 0 && align.is_power_of_two()
}

/// Round `value` upward to the next multiple of `align` without overflow.
/// Returns `None` if `align` is not a non-zero power of two or if rounding overflows `u64`.
#[must_use]
pub const fn align_up_checked(value: u64, align: u64) -> Option<u64> {
    if !is_valid_alignment(align) {
        return None;
    }
    let mask = align - 1;
    let Some(sum) = value.checked_add(mask) else {
        return None;
    };
    Some(sum & !mask)
}

/// Compute `offset + len` with checked `u64` arithmetic.
#[must_use]
pub const fn range_end_checked(offset: u64, len: u64) -> Option<u64> {
    offset.checked_add(len)
}

/// Return `true` if half-open byte intervals `[a_start, a_start + a_len)` and
/// `[b_start, b_start + b_len)` overlap (treating overflow as overlapping to fail closed).
#[must_use]
pub const fn ranges_overlap(a_start: u64, a_len: u64, b_start: u64, b_len: u64) -> bool {
    if a_len == 0 || b_len == 0 {
        return false;
    }
    let Some(a_end) = a_start.checked_add(a_len) else {
        return true;
    };
    let Some(b_end) = b_start.checked_add(b_len) else {
        return true;
    };
    a_start < b_end && b_start < a_end
}

/// Compute exact byte footprint for a ReSTIR reservoir ring:
/// `width * height * entry_bytes * slots`, returning `None` on overflow.
#[must_use]
pub const fn checked_reservoir_ring_bytes(
    width: u32,
    height: u32,
    entry_bytes: u64,
    slots: u32,
) -> Option<u64> {
    let Some(pixels) = (width as u64).checked_mul(height as u64) else {
        return None;
    };
    let Some(per_slot) = pixels.checked_mul(entry_bytes) else {
        return None;
    };
    per_slot.checked_mul(slots as u64)
}

/// Compute high-water utilization ratio in basis points (`0..=10_000`), clamping safely.
#[must_use]
pub const fn high_water_ratio_bps(peak_live_bytes: u64, capacity_bytes: u64) -> u32 {
    if capacity_bytes == 0 {
        return 0;
    }
    if peak_live_bytes >= capacity_bytes {
        return 10_000;
    }
    if let Some(scaled) = peak_live_bytes.checked_mul(10_000) {
        return (scaled / capacity_bytes) as u32;
    }
    let num = (peak_live_bytes as u128) * 10_000_u128;
    (num / (capacity_bytes as u128)) as u32
}

const fn next_generation_checked(current: u32) -> Option<u32> {
    current.checked_add(1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct FreeSpan {
    offset: u64,
    len: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum SlotState {
    Free,
    Live {
        offset: u64,
        len: u64,
        transient: bool,
        frame_id: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct SlotEntry {
    state: SlotState,
    generation: u32,
    last_freed_generation: Option<u32>,
}

impl SlotEntry {
    const fn fresh() -> Self {
        Self {
            state: SlotState::Free,
            generation: 1,
            last_freed_generation: None,
        }
    }
}

/// Shared validation helper returning the active span if `handle` matches `slot`.
fn validate_free_slot(
    arena_kind: GpuArenaKind,
    handle: GpuResourceHandle,
    slot: SlotEntry,
) -> Result<(u64, u64, bool), ArenaError> {
    match slot.state {
        SlotState::Free => {
            if slot.last_freed_generation == Some(handle.generation) {
                Err(ArenaError::DoubleFree {
                    arena: arena_kind,
                    slot_index: handle.slot_index,
                    generation: handle.generation,
                })
            } else {
                Err(ArenaError::UseAfterFree {
                    arena: arena_kind,
                    slot_index: handle.slot_index,
                    handle_generation: handle.generation,
                    current_generation: slot.generation,
                })
            }
        }
        SlotState::Live {
            offset,
            len,
            transient,
            ..
        } => {
            if handle.generation != slot.generation
                || handle.byte_offset != offset
                || handle.byte_len != len
            {
                Err(ArenaError::UseAfterFree {
                    arena: arena_kind,
                    slot_index: handle.slot_index,
                    handle_generation: handle.generation,
                    current_generation: slot.generation,
                })
            } else {
                Ok((offset, len, transient))
            }
        }
    }
}

/// Conservative upper bound on tracked slot entries per heap-backed arena to prevent OOM.
pub const MAX_ARENA_SLOTS: usize = 1_048_576;

/// Fixed-budget GPU slab/ring allocator tracking exact byte conservation,
/// alignment padding retention, generation-tagged handles, and frame-transient lifetimes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuArenaAllocator {
    kind: GpuArenaKind,
    capacity_bytes: u64,
    max_slots: usize,
    live_bytes: u64,
    free_bytes: u64,
    peak_live_bytes: u64,
    live_slot_count: usize,
    live_transient_count: usize,
    current_frame: u64,
    in_frame: bool,
    slots: Vec<SlotEntry>,
    free_spans: Vec<FreeSpan>,
}

impl GpuArenaAllocator {
    /// Construct a bounded allocator with `capacity_bytes` and at most `max_slots` live handles.
    pub fn new(
        kind: GpuArenaKind,
        capacity_bytes: u64,
        max_slots: usize,
    ) -> Result<Self, ArenaError> {
        if max_slots == 0 || max_slots > MAX_ARENA_SLOTS {
            return Err(ArenaError::InvalidCapacity {
                arena: kind,
                capacity_bytes,
                max_slots,
            });
        }

        let free_spans = if capacity_bytes == 0 {
            Vec::new()
        } else {
            vec![FreeSpan {
                offset: 0,
                len: capacity_bytes,
            }]
        };

        Ok(Self {
            kind,
            capacity_bytes,
            max_slots,
            live_bytes: 0,
            free_bytes: capacity_bytes,
            peak_live_bytes: 0,
            live_slot_count: 0,
            live_transient_count: 0,
            current_frame: 0,
            in_frame: false,
            slots: vec![SlotEntry::fresh(); max_slots],
            free_spans,
        })
    }

    /// Arena category owned by this allocator.
    #[must_use]
    pub const fn kind(&self) -> GpuArenaKind {
        self.kind
    }

    /// Fixed total byte capacity.
    #[must_use]
    pub const fn capacity_bytes(&self) -> u64 {
        self.capacity_bytes
    }

    /// Maximum number of concurrently tracked slot handles.
    #[must_use]
    pub const fn max_slots(&self) -> usize {
        self.max_slots
    }

    /// Bytes currently held by live allocations.
    #[must_use]
    pub const fn live_bytes(&self) -> u64 {
        self.live_bytes
    }

    /// Bytes currently available across free spans (including preserved alignment gaps).
    #[must_use]
    pub const fn free_bytes(&self) -> u64 {
        self.free_bytes
    }

    /// Peak concurrent live bytes observed since creation.
    #[must_use]
    pub const fn peak_live_bytes(&self) -> u64 {
        self.peak_live_bytes
    }

    /// Count of currently live allocations.
    #[must_use]
    pub const fn live_slot_count(&self) -> usize {
        self.live_slot_count
    }

    /// Count of currently live frame-transient allocations.
    #[must_use]
    pub const fn live_transient_count(&self) -> usize {
        self.live_transient_count
    }

    /// Completed frame index incremented on each clean [`Self::end_frame`].
    #[must_use]
    pub const fn current_frame(&self) -> u64 {
        self.current_frame
    }

    /// Whether a frame window opened by [`Self::begin_frame`] is currently active.
    #[must_use]
    pub const fn in_frame(&self) -> bool {
        self.in_frame
    }

    /// Peak utilization ratio in basis points (`0..=10_000`).
    #[must_use]
    pub const fn high_water_ratio_bps(&self) -> u32 {
        high_water_ratio_bps(self.peak_live_bytes, self.capacity_bytes)
    }

    /// Open a tracked frame boundary. Fails closed if a frame is already open.
    pub fn begin_frame(&mut self) -> Result<(), ArenaError> {
        if self.in_frame {
            return Err(ArenaError::FrameStateViolation {
                detail: "begin_frame called while a frame is already active",
            });
        }
        self.in_frame = true;
        Ok(())
    }

    /// Close the active frame boundary, failing closed if any transient allocation
    /// remains live or if byte conservation is violated.
    pub fn end_frame(&mut self) -> Result<(), ArenaError> {
        if !self.in_frame {
            return Err(ArenaError::FrameStateViolation {
                detail: "end_frame called without matching begin_frame",
            });
        }

        self.check_conservation()?;

        let mut leaked_count = 0_usize;
        let mut leaked_bytes = 0_u64;
        for slot in &self.slots {
            if let SlotState::Live {
                len,
                transient: true,
                ..
            } = slot.state
            {
                leaked_count = leaked_count.saturating_add(1);
                leaked_bytes = leaked_bytes.saturating_add(len);
            }
        }
        if leaked_count > 0 {
            return Err(ArenaError::TransientLeakDetected {
                arena: self.kind,
                live_transient_count: leaked_count,
                leaked_bytes,
            });
        }

        self.in_frame = false;
        self.current_frame = self.current_frame.saturating_add(1);
        Ok(())
    }

    /// Allocate `bytes` aligned to `align` from the fixed budget, preserving every
    /// alignment prefix gap in the free-span table so byte conservation stays exact.
    pub fn alloc(
        &mut self,
        bytes: u64,
        align: u64,
        transient: bool,
    ) -> Result<GpuResourceHandle, ArenaError> {
        if bytes == 0 {
            return Err(ArenaError::ZeroLengthAllocation { arena: self.kind });
        }
        if !is_valid_alignment(align) {
            return Err(ArenaError::UnalignedAllocation {
                arena: self.kind,
                align,
            });
        }

        let Some(slot_idx) = self
            .slots
            .iter()
            .position(|slot| matches!(slot.state, SlotState::Free))
        else {
            return Err(ArenaError::OutOfCapacity {
                arena: self.kind,
                requested: bytes,
                available: self.free_bytes,
            });
        };

        let mut chosen = None;
        for (span_idx, span) in self.free_spans.iter().enumerate() {
            let Some(aligned_start) = align_up_checked(span.offset, align) else {
                continue;
            };
            let Some(alloc_end) = range_end_checked(aligned_start, bytes) else {
                continue;
            };
            let Some(span_end) = range_end_checked(span.offset, span.len) else {
                continue;
            };
            if alloc_end <= span_end {
                chosen = Some((span_idx, aligned_start, alloc_end, span.offset, span_end));
                break;
            }
        }

        let Some((span_idx, aligned_start, alloc_end, span_start, span_end)) = chosen else {
            return Err(ArenaError::OutOfCapacity {
                arena: self.kind,
                requested: bytes,
                available: self.free_bytes,
            });
        };

        let new_live_bytes =
            self.live_bytes
                .checked_add(bytes)
                .ok_or(ArenaError::ArithmeticOverflow {
                    context: "live_bytes addition during alloc",
                })?;
        let new_free_bytes =
            self.free_bytes
                .checked_sub(bytes)
                .ok_or(ArenaError::ArithmeticOverflow {
                    context: "free_bytes subtraction during alloc",
                })?;

        let _ = self.free_spans.remove(span_idx);
        let mut insert_at = span_idx;
        if aligned_start > span_start {
            self.free_spans.insert(
                insert_at,
                FreeSpan {
                    offset: span_start,
                    len: aligned_start - span_start,
                },
            );
            insert_at += 1;
        }
        if alloc_end < span_end {
            self.free_spans.insert(
                insert_at,
                FreeSpan {
                    offset: alloc_end,
                    len: span_end - alloc_end,
                },
            );
        }

        let slot = &mut self.slots[slot_idx];
        let generation = slot.generation;
        slot.state = SlotState::Live {
            offset: aligned_start,
            len: bytes,
            transient,
            frame_id: self.current_frame,
        };

        self.live_bytes = new_live_bytes;
        self.free_bytes = new_free_bytes;
        if new_live_bytes > self.peak_live_bytes {
            self.peak_live_bytes = new_live_bytes;
        }
        self.live_slot_count = self.live_slot_count.saturating_add(1);
        if transient {
            self.live_transient_count = self.live_transient_count.saturating_add(1);
        }

        Ok(GpuResourceHandle {
            arena_kind: self.kind,
            slot_index: slot_idx as u32,
            generation,
            byte_offset: aligned_start,
            byte_len: bytes,
        })
    }

    /// Release a previously allocated handle, rejecting wrong-arena, double-free,
    /// and stale-generation use-after-free attempts without mutating allocator state.
    pub fn free(&mut self, handle: GpuResourceHandle) -> Result<(), ArenaError> {
        if handle.arena_kind != self.kind {
            return Err(ArenaError::WrongArena {
                expected: self.kind,
                actual: handle.arena_kind,
            });
        }

        let idx = handle.slot_index as usize;
        let Some(slot) = self.slots.get(idx).copied() else {
            return Err(ArenaError::UseAfterFree {
                arena: self.kind,
                slot_index: handle.slot_index,
                handle_generation: handle.generation,
                current_generation: 0,
            });
        };

        let (offset, len, transient) = validate_free_slot(self.kind, handle, slot)?;
        let next_gen =
            next_generation_checked(slot.generation).ok_or(ArenaError::ArithmeticOverflow {
                context: "slot generation exhausted",
            })?;
        let new_live_bytes =
            self.live_bytes
                .checked_sub(len)
                .ok_or(ArenaError::ArithmeticOverflow {
                    context: "live_bytes subtraction during free",
                })?;
        let new_free_bytes =
            self.free_bytes
                .checked_add(len)
                .ok_or(ArenaError::ArithmeticOverflow {
                    context: "free_bytes addition during free",
                })?;

        self.insert_and_coalesce(FreeSpan { offset, len });

        let target = &mut self.slots[idx];
        target.state = SlotState::Free;
        target.last_freed_generation = Some(slot.generation);
        target.generation = next_gen;

        self.live_bytes = new_live_bytes;
        self.free_bytes = new_free_bytes;
        self.live_slot_count = self.live_slot_count.saturating_sub(1);
        if transient {
            self.live_transient_count = self.live_transient_count.saturating_sub(1);
        }

        Ok(())
    }

    /// Check whether `handle` currently resolves to a live allocation in this arena.
    pub fn verify_handle_live(&self, handle: GpuResourceHandle) -> Result<(), ArenaError> {
        if handle.arena_kind != self.kind {
            return Err(ArenaError::WrongArena {
                expected: self.kind,
                actual: handle.arena_kind,
            });
        }
        let idx = handle.slot_index as usize;
        let Some(slot) = self.slots.get(idx).copied() else {
            return Err(ArenaError::UseAfterFree {
                arena: self.kind,
                slot_index: handle.slot_index,
                handle_generation: handle.generation,
                current_generation: 0,
            });
        };
        let _ = validate_free_slot(self.kind, handle, slot)?;
        Ok(())
    }

    /// Verify exact byte conservation (`live_bytes + free_bytes == capacity_bytes`),
    /// interval bounds, and pairwise disjointness across all live and free spans.
    pub fn check_conservation(&self) -> Result<(), ArenaError> {
        let mut sum_live = 0_u64;
        let mut count_live = 0_usize;
        let mut count_transient = 0_usize;

        for (i, slot) in self.slots.iter().enumerate() {
            let SlotState::Live {
                offset,
                len,
                transient,
                ..
            } = slot.state
            else {
                continue;
            };
            let Some(end) = range_end_checked(offset, len) else {
                return Err(ArenaError::ConservationBroken {
                    arena: self.kind,
                    live_bytes: sum_live,
                    free_bytes: self.free_bytes,
                    capacity_bytes: self.capacity_bytes,
                });
            };
            if len == 0 || end > self.capacity_bytes {
                return Err(ArenaError::ConservationBroken {
                    arena: self.kind,
                    live_bytes: sum_live,
                    free_bytes: self.free_bytes,
                    capacity_bytes: self.capacity_bytes,
                });
            }
            for other in &self.slots[(i + 1)..] {
                if let SlotState::Live {
                    offset: o_off,
                    len: o_len,
                    ..
                } = other.state
                    && ranges_overlap(offset, len, o_off, o_len)
                {
                    return Err(ArenaError::ConservationBroken {
                        arena: self.kind,
                        live_bytes: sum_live,
                        free_bytes: self.free_bytes,
                        capacity_bytes: self.capacity_bytes,
                    });
                }
            }
            for span in &self.free_spans {
                if ranges_overlap(offset, len, span.offset, span.len) {
                    return Err(ArenaError::ConservationBroken {
                        arena: self.kind,
                        live_bytes: sum_live,
                        free_bytes: self.free_bytes,
                        capacity_bytes: self.capacity_bytes,
                    });
                }
            }
            sum_live = sum_live
                .checked_add(len)
                .ok_or(ArenaError::ConservationBroken {
                    arena: self.kind,
                    live_bytes: sum_live,
                    free_bytes: self.free_bytes,
                    capacity_bytes: self.capacity_bytes,
                })?;
            count_live += 1;
            if transient {
                count_transient += 1;
            }
        }

        let mut sum_free = 0_u64;
        let mut prev_end = 0_u64;
        for (idx, span) in self.free_spans.iter().enumerate() {
            let Some(end) = range_end_checked(span.offset, span.len) else {
                return Err(ArenaError::ConservationBroken {
                    arena: self.kind,
                    live_bytes: sum_live,
                    free_bytes: sum_free,
                    capacity_bytes: self.capacity_bytes,
                });
            };
            if span.len == 0 || end > self.capacity_bytes || (idx > 0 && span.offset <= prev_end) {
                return Err(ArenaError::ConservationBroken {
                    arena: self.kind,
                    live_bytes: sum_live,
                    free_bytes: sum_free,
                    capacity_bytes: self.capacity_bytes,
                });
            }
            prev_end = end;
            sum_free = sum_free
                .checked_add(span.len)
                .ok_or(ArenaError::ConservationBroken {
                    arena: self.kind,
                    live_bytes: sum_live,
                    free_bytes: sum_free,
                    capacity_bytes: self.capacity_bytes,
                })?;
        }

        let total = sum_live.checked_add(sum_free);
        if total != Some(self.capacity_bytes)
            || sum_live != self.live_bytes
            || sum_free != self.free_bytes
            || count_live != self.live_slot_count
            || count_transient != self.live_transient_count
        {
            return Err(ArenaError::ConservationBroken {
                arena: self.kind,
                live_bytes: sum_live,
                free_bytes: sum_free,
                capacity_bytes: self.capacity_bytes,
            });
        }

        Ok(())
    }

    fn insert_and_coalesce(&mut self, incoming: FreeSpan) {
        let pos = self
            .free_spans
            .iter()
            .position(|span| span.offset > incoming.offset)
            .unwrap_or(self.free_spans.len());
        self.free_spans.insert(pos, incoming);

        if pos + 1 < self.free_spans.len()
            && let Some(cur_end) = self.free_spans[pos]
                .offset
                .checked_add(self.free_spans[pos].len)
            && cur_end == self.free_spans[pos + 1].offset
        {
            let next_len = self.free_spans[pos + 1].len;
            self.free_spans[pos].len = self.free_spans[pos].len.saturating_add(next_len);
            let _ = self.free_spans.remove(pos + 1);
        }

        if pos > 0
            && let Some(prev_end) = self.free_spans[pos - 1]
                .offset
                .checked_add(self.free_spans[pos - 1].len)
            && prev_end == self.free_spans[pos].offset
        {
            let cur_len = self.free_spans[pos].len;
            self.free_spans[pos - 1].len = self.free_spans[pos - 1].len.saturating_add(cur_len);
            let _ = self.free_spans.remove(pos);
        }
    }
}

/// Zero-heap, fixed-array bounded GPU arena sharing the exact invariants and helpers
/// of [`GpuArenaAllocator`] for stack-only verification and formal model checking.
/// Callers must choose `MAX_SPANS >= MAX_SLOTS + 1` so coalesced free-span storage
/// never overflows under worst-case fragmentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundedArena<const MAX_SLOTS: usize, const MAX_SPANS: usize> {
    kind: GpuArenaKind,
    capacity_bytes: u64,
    live_bytes: u64,
    free_bytes: u64,
    peak_live_bytes: u64,
    live_slot_count: usize,
    live_transient_count: usize,
    current_frame: u64,
    in_frame: bool,
    slots: [SlotEntry; MAX_SLOTS],
    free_spans: [FreeSpan; MAX_SPANS],
    free_span_len: usize,
}

impl<const MAX_SLOTS: usize, const MAX_SPANS: usize> BoundedArena<MAX_SLOTS, MAX_SPANS> {
    /// Construct a zero-heap bounded arena. Fails closed if `MAX_SLOTS == 0`
    /// or `MAX_SPANS < MAX_SLOTS + 1`.
    pub const fn new(kind: GpuArenaKind, capacity_bytes: u64) -> Result<Self, ArenaError> {
        if MAX_SLOTS == 0 || MAX_SPANS <= MAX_SLOTS {
            return Err(ArenaError::InvalidCapacity {
                arena: kind,
                capacity_bytes,
                max_slots: MAX_SLOTS,
            });
        }
        let mut free_spans = [FreeSpan { offset: 0, len: 0 }; MAX_SPANS];
        let free_span_len = if capacity_bytes == 0 {
            0
        } else {
            free_spans[0] = FreeSpan {
                offset: 0,
                len: capacity_bytes,
            };
            1
        };
        Ok(Self {
            kind,
            capacity_bytes,
            live_bytes: 0,
            free_bytes: capacity_bytes,
            peak_live_bytes: 0,
            live_slot_count: 0,
            live_transient_count: 0,
            current_frame: 0,
            in_frame: false,
            slots: [SlotEntry::fresh(); MAX_SLOTS],
            free_spans,
            free_span_len,
        })
    }

    /// Arena category owned by this instance.
    #[must_use]
    pub const fn kind(&self) -> GpuArenaKind {
        self.kind
    }

    /// Fixed total byte capacity.
    #[must_use]
    pub const fn capacity_bytes(&self) -> u64 {
        self.capacity_bytes
    }

    /// Currently live bytes.
    #[must_use]
    pub const fn live_bytes(&self) -> u64 {
        self.live_bytes
    }

    /// Currently free bytes.
    #[must_use]
    pub const fn free_bytes(&self) -> u64 {
        self.free_bytes
    }

    /// Peak concurrent live bytes.
    #[must_use]
    pub const fn peak_live_bytes(&self) -> u64 {
        self.peak_live_bytes
    }

    /// Number of currently live slots.
    #[must_use]
    pub const fn live_slot_count(&self) -> usize {
        self.live_slot_count
    }

    /// Number of currently live frame-transient allocations.
    #[must_use]
    pub const fn live_transient_count(&self) -> usize {
        self.live_transient_count
    }

    /// Peak utilization ratio in basis points (`0..=10_000`).
    #[must_use]
    pub const fn high_water_ratio_bps(&self) -> u32 {
        high_water_ratio_bps(self.peak_live_bytes, self.capacity_bytes)
    }

    /// Open a tracked frame boundary.
    pub fn begin_frame(&mut self) -> Result<(), ArenaError> {
        if self.in_frame {
            return Err(ArenaError::FrameStateViolation {
                detail: "begin_frame called while a frame is already active",
            });
        }
        self.in_frame = true;
        Ok(())
    }

    /// Close the active frame boundary, failing closed on any live transient allocation.
    pub fn end_frame(&mut self) -> Result<(), ArenaError> {
        if !self.in_frame {
            return Err(ArenaError::FrameStateViolation {
                detail: "end_frame called without matching begin_frame",
            });
        }
        self.check_conservation()?;

        let mut leaked_count = 0_usize;
        let mut leaked_bytes = 0_u64;
        let mut i = 0_usize;
        while i < MAX_SLOTS {
            if let SlotState::Live {
                len,
                transient: true,
                ..
            } = self.slots[i].state
            {
                leaked_count = leaked_count.saturating_add(1);
                leaked_bytes = leaked_bytes.saturating_add(len);
            }
            i += 1;
        }
        if leaked_count > 0 {
            return Err(ArenaError::TransientLeakDetected {
                arena: self.kind,
                live_transient_count: leaked_count,
                leaked_bytes,
            });
        }
        self.in_frame = false;
        self.current_frame = self.current_frame.saturating_add(1);
        Ok(())
    }

    /// Allocate `bytes` aligned to `align` from fixed stack storage.
    pub fn alloc(
        &mut self,
        bytes: u64,
        align: u64,
        transient: bool,
    ) -> Result<GpuResourceHandle, ArenaError> {
        if bytes == 0 {
            return Err(ArenaError::ZeroLengthAllocation { arena: self.kind });
        }
        if !is_valid_alignment(align) {
            return Err(ArenaError::UnalignedAllocation {
                arena: self.kind,
                align,
            });
        }

        let mut slot_idx = None;
        let mut s = 0_usize;
        while s < MAX_SLOTS {
            if matches!(self.slots[s].state, SlotState::Free) {
                slot_idx = Some(s);
                break;
            }
            s += 1;
        }
        let Some(slot_idx) = slot_idx else {
            return Err(ArenaError::OutOfCapacity {
                arena: self.kind,
                requested: bytes,
                available: self.free_bytes,
            });
        };

        let mut chosen = None;
        let mut f = 0_usize;
        while f < self.free_span_len {
            let span = self.free_spans[f];
            if let Some(aligned_start) = align_up_checked(span.offset, align)
                && let Some(alloc_end) = range_end_checked(aligned_start, bytes)
                && let Some(span_end) = range_end_checked(span.offset, span.len)
                && alloc_end <= span_end
            {
                chosen = Some((f, aligned_start, alloc_end, span.offset, span_end));
                break;
            }
            f += 1;
        }

        let Some((span_idx, aligned_start, alloc_end, span_start, span_end)) = chosen else {
            return Err(ArenaError::OutOfCapacity {
                arena: self.kind,
                requested: bytes,
                available: self.free_bytes,
            });
        };

        let has_prefix = aligned_start > span_start;
        let has_suffix = alloc_end < span_end;
        let delta = usize::from(has_prefix) + usize::from(has_suffix);
        if self.free_span_len - 1 + delta > MAX_SPANS {
            return Err(ArenaError::OutOfCapacity {
                arena: self.kind,
                requested: bytes,
                available: self.free_bytes,
            });
        }

        let new_live =
            self.live_bytes
                .checked_add(bytes)
                .ok_or(ArenaError::ArithmeticOverflow {
                    context: "bounded live_bytes addition",
                })?;
        let new_free =
            self.free_bytes
                .checked_sub(bytes)
                .ok_or(ArenaError::ArithmeticOverflow {
                    context: "bounded free_bytes subtraction",
                })?;

        self.remove_span_at(span_idx);
        let mut insert_at = span_idx;
        if has_prefix {
            self.insert_span_at(
                insert_at,
                FreeSpan {
                    offset: span_start,
                    len: aligned_start - span_start,
                },
            );
            insert_at += 1;
        }
        if has_suffix {
            self.insert_span_at(
                insert_at,
                FreeSpan {
                    offset: alloc_end,
                    len: span_end - alloc_end,
                },
            );
        }

        let generation = self.slots[slot_idx].generation;
        self.slots[slot_idx].state = SlotState::Live {
            offset: aligned_start,
            len: bytes,
            transient,
            frame_id: self.current_frame,
        };
        self.live_bytes = new_live;
        self.free_bytes = new_free;
        if new_live > self.peak_live_bytes {
            self.peak_live_bytes = new_live;
        }
        self.live_slot_count = self.live_slot_count.saturating_add(1);
        if transient {
            self.live_transient_count = self.live_transient_count.saturating_add(1);
        }

        Ok(GpuResourceHandle {
            arena_kind: self.kind,
            slot_index: slot_idx as u32,
            generation,
            byte_offset: aligned_start,
            byte_len: bytes,
        })
    }

    /// Release a handle, rejecting wrong-arena, double-free, and stale-generation attempts.
    pub fn free(&mut self, handle: GpuResourceHandle) -> Result<(), ArenaError> {
        if handle.arena_kind != self.kind {
            return Err(ArenaError::WrongArena {
                expected: self.kind,
                actual: handle.arena_kind,
            });
        }
        let idx = handle.slot_index as usize;
        if idx >= MAX_SLOTS {
            return Err(ArenaError::UseAfterFree {
                arena: self.kind,
                slot_index: handle.slot_index,
                handle_generation: handle.generation,
                current_generation: 0,
            });
        }
        let slot = self.slots[idx];
        let (offset, len, transient) = validate_free_slot(self.kind, handle, slot)?;
        let next_gen =
            next_generation_checked(slot.generation).ok_or(ArenaError::ArithmeticOverflow {
                context: "bounded slot generation exhausted",
            })?;
        let new_live = self
            .live_bytes
            .checked_sub(len)
            .ok_or(ArenaError::ArithmeticOverflow {
                context: "bounded live_bytes subtraction",
            })?;
        let new_free = self
            .free_bytes
            .checked_add(len)
            .ok_or(ArenaError::ArithmeticOverflow {
                context: "bounded free_bytes addition",
            })?;

        self.insert_and_coalesce(FreeSpan { offset, len })?;

        self.slots[idx].state = SlotState::Free;
        self.slots[idx].last_freed_generation = Some(slot.generation);
        self.slots[idx].generation = next_gen;
        self.live_bytes = new_live;
        self.free_bytes = new_free;
        self.live_slot_count = self.live_slot_count.saturating_sub(1);
        if transient {
            self.live_transient_count = self.live_transient_count.saturating_sub(1);
        }
        Ok(())
    }

    /// Check whether `handle` currently resolves to a live slot inside this arena.
    pub fn verify_handle_live(&self, handle: GpuResourceHandle) -> Result<(), ArenaError> {
        if handle.arena_kind != self.kind {
            return Err(ArenaError::WrongArena {
                expected: self.kind,
                actual: handle.arena_kind,
            });
        }
        let idx = handle.slot_index as usize;
        if idx >= MAX_SLOTS {
            return Err(ArenaError::UseAfterFree {
                arena: self.kind,
                slot_index: handle.slot_index,
                handle_generation: handle.generation,
                current_generation: 0,
            });
        }
        let _ = validate_free_slot(self.kind, handle, self.slots[idx])?;
        Ok(())
    }

    /// Verify exact byte conservation and pairwise range disjointness across all slots and spans.
    pub fn check_conservation(&self) -> Result<(), ArenaError> {
        let mut sum_live = 0_u64;
        let mut count_live = 0_usize;
        let mut count_transient = 0_usize;

        let mut i = 0_usize;
        while i < MAX_SLOTS {
            if let SlotState::Live {
                offset,
                len,
                transient,
                ..
            } = self.slots[i].state
            {
                let Some(end) = range_end_checked(offset, len) else {
                    return Err(ArenaError::ConservationBroken {
                        arena: self.kind,
                        live_bytes: sum_live,
                        free_bytes: self.free_bytes,
                        capacity_bytes: self.capacity_bytes,
                    });
                };
                if len == 0 || end > self.capacity_bytes {
                    return Err(ArenaError::ConservationBroken {
                        arena: self.kind,
                        live_bytes: sum_live,
                        free_bytes: self.free_bytes,
                        capacity_bytes: self.capacity_bytes,
                    });
                }
                let mut j = i + 1;
                while j < MAX_SLOTS {
                    if let SlotState::Live {
                        offset: o_off,
                        len: o_len,
                        ..
                    } = self.slots[j].state
                        && ranges_overlap(offset, len, o_off, o_len)
                    {
                        return Err(ArenaError::ConservationBroken {
                            arena: self.kind,
                            live_bytes: sum_live,
                            free_bytes: self.free_bytes,
                            capacity_bytes: self.capacity_bytes,
                        });
                    }
                    j += 1;
                }
                let mut f = 0_usize;
                while f < self.free_span_len {
                    let span = self.free_spans[f];
                    if ranges_overlap(offset, len, span.offset, span.len) {
                        return Err(ArenaError::ConservationBroken {
                            arena: self.kind,
                            live_bytes: sum_live,
                            free_bytes: self.free_bytes,
                            capacity_bytes: self.capacity_bytes,
                        });
                    }
                    f += 1;
                }
                let Some(next_live) = sum_live.checked_add(len) else {
                    return Err(ArenaError::ConservationBroken {
                        arena: self.kind,
                        live_bytes: sum_live,
                        free_bytes: self.free_bytes,
                        capacity_bytes: self.capacity_bytes,
                    });
                };
                sum_live = next_live;
                count_live += 1;
                if transient {
                    count_transient += 1;
                }
            }
            i += 1;
        }

        let mut sum_free = 0_u64;
        let mut prev_end = 0_u64;
        let mut f = 0_usize;
        while f < self.free_span_len {
            let span = self.free_spans[f];
            let Some(end) = range_end_checked(span.offset, span.len) else {
                return Err(ArenaError::ConservationBroken {
                    arena: self.kind,
                    live_bytes: sum_live,
                    free_bytes: sum_free,
                    capacity_bytes: self.capacity_bytes,
                });
            };
            if span.len == 0 || end > self.capacity_bytes || (f > 0 && span.offset <= prev_end) {
                return Err(ArenaError::ConservationBroken {
                    arena: self.kind,
                    live_bytes: sum_live,
                    free_bytes: sum_free,
                    capacity_bytes: self.capacity_bytes,
                });
            }
            prev_end = end;
            let Some(next_free) = sum_free.checked_add(span.len) else {
                return Err(ArenaError::ConservationBroken {
                    arena: self.kind,
                    live_bytes: sum_live,
                    free_bytes: sum_free,
                    capacity_bytes: self.capacity_bytes,
                });
            };
            sum_free = next_free;
            f += 1;
        }

        if sum_live.checked_add(sum_free) != Some(self.capacity_bytes)
            || sum_live != self.live_bytes
            || sum_free != self.free_bytes
            || count_live != self.live_slot_count
            || count_transient != self.live_transient_count
        {
            return Err(ArenaError::ConservationBroken {
                arena: self.kind,
                live_bytes: sum_live,
                free_bytes: sum_free,
                capacity_bytes: self.capacity_bytes,
            });
        }
        Ok(())
    }

    fn remove_span_at(&mut self, index: usize) {
        let mut i = index;
        while i + 1 < self.free_span_len {
            self.free_spans[i] = self.free_spans[i + 1];
            i += 1;
        }
        self.free_span_len -= 1;
        self.free_spans[self.free_span_len] = FreeSpan { offset: 0, len: 0 };
    }

    fn insert_span_at(&mut self, index: usize, span: FreeSpan) {
        let mut i = self.free_span_len;
        while i > index {
            self.free_spans[i] = self.free_spans[i - 1];
            i -= 1;
        }
        self.free_spans[index] = span;
        self.free_span_len += 1;
    }

    fn insert_and_coalesce(&mut self, incoming: FreeSpan) -> Result<(), ArenaError> {
        let mut pos = self.free_span_len;
        let mut i = 0_usize;
        while i < self.free_span_len {
            if self.free_spans[i].offset > incoming.offset {
                pos = i;
                break;
            }
            i += 1;
        }

        let merges_prev = pos > 0
            && matches!(
                self.free_spans[pos - 1]
                    .offset
                    .checked_add(self.free_spans[pos - 1].len),
                Some(end) if end == incoming.offset
            );
        let merges_next = pos < self.free_span_len
            && matches!(
                incoming.offset.checked_add(incoming.len),
                Some(end) if end == self.free_spans[pos].offset
            );

        if merges_prev && merges_next {
            let next_len = self.free_spans[pos].len;
            self.free_spans[pos - 1].len = self.free_spans[pos - 1]
                .len
                .saturating_add(incoming.len)
                .saturating_add(next_len);
            self.remove_span_at(pos);
            return Ok(());
        }
        if merges_prev {
            self.free_spans[pos - 1].len =
                self.free_spans[pos - 1].len.saturating_add(incoming.len);
            return Ok(());
        }
        if merges_next {
            self.free_spans[pos].offset = incoming.offset;
            self.free_spans[pos].len = self.free_spans[pos].len.saturating_add(incoming.len);
            return Ok(());
        }
        if self.free_span_len >= MAX_SPANS {
            return Err(ArenaError::ConservationBroken {
                arena: self.kind,
                live_bytes: self.live_bytes,
                free_bytes: self.free_bytes,
                capacity_bytes: self.capacity_bytes,
            });
        }
        self.insert_span_at(pos, incoming);
        Ok(())
    }
}
