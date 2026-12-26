//! Verus deductive specification for:
//! 1. Static archetype ECS wave scheduling (`R ∩ D = ∅`, concurrent conflict freedom,
//!    and explicit wave sync barrier clearing the dirty set).
//! 2. Bounded GPU `u32` live counter conservation (no overflow/underflow, excess dropped).
//! 3. Dual-TLAS ping-pong half-buffer non-overlap and zero-leak frame-swap conservation.

use vstd::prelude::*;

verus! {

/// Effect summary for a single ECS system over archetype identifiers.
pub struct SystemEffectSpec {
    pub reads: Set<nat>,
    pub writes: Set<nat>,
    pub deferred_dirty: Set<nat>,
}

/// Dirty-set state across archetype scheduling waves.
pub struct WaveStateSpec {
    pub dirty: Set<nat>,
    pub pending_events: nat,
    pub wave_index: nat,
}

/// Residual-conflict freedom (`R ∩ D = ∅`).
pub open spec fn no_residual_conflict(sys: SystemEffectSpec, dirty: Set<nat>) -> bool {
    sys.reads.disjoint(dirty)
}

/// Concurrent read/write and write/write conflict freedom for a parallel wave pair.
pub open spec fn no_concurrent_conflict(a: SystemEffectSpec, b: SystemEffectSpec) -> bool {
    a.reads.disjoint(b.writes) && a.writes.disjoint(b.reads) && a.writes.disjoint(b.writes)
}

/// Record one system's deferred mutations into the current wave's dirty set.
pub open spec fn wave_record_system(
    st: WaveStateSpec,
    sys: SystemEffectSpec,
    emitted_events: nat,
) -> WaveStateSpec {
    WaveStateSpec {
        dirty: st.dirty.union(sys.deferred_dirty),
        pending_events: st.pending_events + emitted_events,
        wave_index: st.wave_index,
    }
}

/// Explicit `SyncBarrier` (`ApplyDeferred`): flushes queued events and clears `dirty`.
pub open spec fn wave_sync_barrier(st: WaveStateSpec) -> WaveStateSpec {
    WaveStateSpec {
        dirty: Set::<nat>::empty(),
        pending_events: 0,
        wave_index: st.wave_index + 1,
    }
}

/// Concurrent conflict freedom is symmetric and implies disjoint write sets.
pub proof fn lemma_parallel_wave_pair_symmetric(a: SystemEffectSpec, b: SystemEffectSpec)
    requires
        no_concurrent_conflict(a, b),
    ensures
        no_concurrent_conflict(b, a),
        a.writes.disjoint(b.writes),
{
    assert(b.reads.disjoint(a.writes));
    assert(b.writes.disjoint(a.reads));
    assert(b.writes.disjoint(a.writes));
}

/// Recording a system preserves `no_residual_conflict` for any archetype set
/// disjoint from both the prior dirty set and the newly emitted deferred set.
pub proof fn lemma_wave_run_preserves_disjoint_reads(
    st: WaveStateSpec,
    sys: SystemEffectSpec,
    next: SystemEffectSpec,
    emitted_events: nat,
)
    requires
        no_residual_conflict(sys, st.dirty),
        no_residual_conflict(next, st.dirty),
        next.reads.disjoint(sys.deferred_dirty),
    ensures
        no_residual_conflict(next, wave_record_system(st, sys, emitted_events).dirty),
        wave_record_system(st, sys, emitted_events).pending_events
            == st.pending_events + emitted_events,
{
    let after = wave_record_system(st, sys, emitted_events);
    assert forall|id: nat| next.reads.contains(id) implies !after.dirty.contains(id) by {
        assert(!st.dirty.contains(id));
        assert(!sys.deferred_dirty.contains(id));
    }
}

/// Wave sync barrier drains pending events, clears the dirty set, and restores
/// residual-conflict freedom for every downstream system.
pub proof fn lemma_wave_sync_clears_dirty(st: WaveStateSpec, next: SystemEffectSpec)
    ensures
        wave_sync_barrier(st).dirty == Set::<nat>::empty(),
        wave_sync_barrier(st).pending_events == 0,
        wave_sync_barrier(st).wave_index == st.wave_index + 1,
        no_residual_conflict(next, wave_sync_barrier(st).dirty),
{
    let synced = wave_sync_barrier(st);
    assert forall|id: nat| next.reads.contains(id) implies !synced.dirty.contains(id) by {
    }
}

/// If an archetype is both read by `sys` and present in `dirty`, residual conflict is
/// detected before the sync barrier and resolved immediately after the sync barrier.
pub proof fn lemma_residual_conflict_detected_then_resolved(
    st: WaveStateSpec,
    sys: SystemEffectSpec,
    shared_arch: nat,
)
    requires
        sys.reads.contains(shared_arch),
        st.dirty.contains(shared_arch),
    ensures
        !no_residual_conflict(sys, st.dirty),
        no_residual_conflict(sys, wave_sync_barrier(st).dirty),
{
    assert(sys.reads.contains(shared_arch) && st.dirty.contains(shared_arch));
    lemma_wave_sync_clears_dirty(st, sys);
}

/// Bounded GPU `u32` live-instance counter specification.
pub struct GpuLiveCounterSpec {
    pub live: u32,
    pub free: u32,
    pub capacity: u32,
    pub dropped: u64,
}

pub open spec fn gpu_counter_inv(c: GpuLiveCounterSpec) -> bool {
    (c.live as nat) + (c.free as nat) == (c.capacity as nat)
}

pub open spec fn gpu_counter_spawn(c: GpuLiveCounterSpec, count: u32) -> GpuLiveCounterSpec {
    if count <= c.free {
        GpuLiveCounterSpec {
            live: (c.live + count) as u32,
            free: (c.free - count) as u32,
            capacity: c.capacity,
            dropped: c.dropped,
        }
    } else {
        GpuLiveCounterSpec {
            live: c.capacity,
            free: 0,
            capacity: c.capacity,
            dropped: (c.dropped as nat + (count as nat - c.free as nat)) as u64,
        }
    }
}

pub open spec fn gpu_counter_despawn(c: GpuLiveCounterSpec, count: u32) -> GpuLiveCounterSpec {
    if count <= c.live {
        GpuLiveCounterSpec {
            live: (c.live - count) as u32,
            free: (c.free + count) as u32,
            capacity: c.capacity,
            dropped: c.dropped,
        }
    } else {
        GpuLiveCounterSpec {
            live: 0,
            free: c.capacity,
            capacity: c.capacity,
            dropped: c.dropped,
        }
    }
}

/// Bounded spawn within available capacity conserves `live + free == capacity` with no `u32` overflow.
pub proof fn lemma_gpu_counter_spawn_conserves(c: GpuLiveCounterSpec, count: u32)
    requires
        gpu_counter_inv(c),
        count <= c.free,
    ensures
        gpu_counter_inv(gpu_counter_spawn(c, count)),
        (c.live as nat) + (count as nat) <= (c.capacity as nat),
        (c.live as nat) + (count as nat) <= u32::MAX as nat,
        gpu_counter_spawn(c, count).live == c.live + count,
        gpu_counter_spawn(c, count).dropped == c.dropped,
{
}

/// Excess spawn beyond `free` saturates cleanly at `capacity` and conserves `live + free == capacity`.
pub proof fn lemma_gpu_counter_overflow_drop_safe(c: GpuLiveCounterSpec, count: u32)
    requires
        gpu_counter_inv(c),
        count > c.free,
    ensures
        gpu_counter_inv(gpu_counter_spawn(c, count)),
        gpu_counter_spawn(c, count).live == c.capacity,
        gpu_counter_spawn(c, count).free == 0,
{
}

/// Bounded despawn conserves `live + free == capacity` with no `u32` underflow or overflow.
pub proof fn lemma_gpu_counter_despawn_conserves(c: GpuLiveCounterSpec, count: u32)
    requires
        gpu_counter_inv(c),
    ensures
        gpu_counter_inv(gpu_counter_despawn(c, count)),
        gpu_counter_despawn(c, count).live <= c.live,
        gpu_counter_despawn(c, count).dropped == c.dropped,
{
}

/// Dual-TLAS ping-pong half-buffer arena specification.
pub struct DualTlasSpec {
    pub total_bytes: nat,
    pub half_cap: nat,
    pub active_slot: nat,
    pub read_bytes: nat,
    pub build_bytes: nat,
    pub epoch: nat,
}

pub open spec fn dual_tlas_inv(t: DualTlasSpec) -> bool {
    t.total_bytes == 2 * t.half_cap
        && t.active_slot < 2
        && t.read_bytes <= t.half_cap
        && t.build_bytes <= t.half_cap
}

pub open spec fn tlas_slot_start(t: DualTlasSpec, slot: nat) -> nat {
    slot * t.half_cap
}

pub open spec fn tlas_slot_end(t: DualTlasSpec, slot: nat) -> nat {
    (slot + 1) * t.half_cap
}

pub open spec fn tlas_back_slot(t: DualTlasSpec) -> nat {
    (1 - t.active_slot) as nat
}

pub open spec fn dual_tlas_build_record(t: DualTlasSpec, size: nat) -> DualTlasSpec {
    DualTlasSpec {
        total_bytes: t.total_bytes,
        half_cap: t.half_cap,
        active_slot: t.active_slot,
        read_bytes: t.read_bytes,
        build_bytes: t.build_bytes + size,
        epoch: t.epoch,
    }
}

pub open spec fn dual_tlas_swap(t: DualTlasSpec) -> DualTlasSpec {
    DualTlasSpec {
        total_bytes: t.total_bytes,
        half_cap: t.half_cap,
        active_slot: tlas_back_slot(t),
        read_bytes: t.build_bytes,
        build_bytes: 0,
        epoch: t.epoch + 1,
    }
}

/// Active read half and back build half are strictly disjoint and lie within `[0, total_bytes)`.
pub proof fn lemma_dual_tlas_halves_non_overlapping(t: DualTlasSpec)
    requires
        dual_tlas_inv(t),
    ensures
        tlas_back_slot(t) != t.active_slot,
        tlas_back_slot(t) < 2,
        tlas_slot_end(t, t.active_slot) <= tlas_slot_start(t, tlas_back_slot(t))
            || tlas_slot_end(t, tlas_back_slot(t)) <= tlas_slot_start(t, t.active_slot),
        tlas_slot_end(t, t.active_slot) <= t.total_bytes,
        tlas_slot_end(t, tlas_back_slot(t)) <= t.total_bytes,
{
    assert(tlas_slot_end(t, 0) == t.half_cap) by (nonlinear_arith);
    assert(tlas_slot_start(t, 1) == t.half_cap) by (nonlinear_arith);
    assert(tlas_slot_end(t, 1) == 2 * t.half_cap) by (nonlinear_arith);
    if t.active_slot == 0 {
        assert(tlas_back_slot(t) == 1);
    } else {
        assert(t.active_slot == 1);
        assert(tlas_back_slot(t) == 0);
    }
}

/// Recording into the back build half and swapping flips slots cleanly with zero byte leak.
pub proof fn lemma_dual_tlas_record_and_swap_zero_leak(t: DualTlasSpec, size: nat)
    requires
        dual_tlas_inv(t),
        t.build_bytes + size <= t.half_cap,
    ensures
        dual_tlas_inv(dual_tlas_build_record(t, size)),
        dual_tlas_inv(dual_tlas_swap(dual_tlas_build_record(t, size))),
        dual_tlas_swap(dual_tlas_build_record(t, size)).build_bytes == 0,
        dual_tlas_swap(dual_tlas_build_record(t, size)).read_bytes == t.build_bytes + size,
        dual_tlas_swap(dual_tlas_build_record(t, size)).epoch == t.epoch + 1,
        dual_tlas_swap(dual_tlas_build_record(t, size)).active_slot != t.active_slot,
{
}

/// Two consecutive swaps restore the original active slot with zero residual build bytes.
pub proof fn lemma_dual_tlas_double_swap_restores_slot(t: DualTlasSpec)
    requires
        dual_tlas_inv(t),
    ensures
        dual_tlas_swap(dual_tlas_swap(t)).active_slot == t.active_slot,
        dual_tlas_swap(dual_tlas_swap(t)).build_bytes == 0,
        dual_tlas_swap(dual_tlas_swap(t)).read_bytes == 0,
        dual_tlas_swap(dual_tlas_swap(t)).epoch == t.epoch + 2,
{
}

} // verus!
