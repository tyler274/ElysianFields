//! Verus unbounded inductive specifications for lock-free SPSC ring buffers,
//! async cancellation permit reclamation, and generation-tagged async asset
//! handles (ABA safety).
//!
//! Proves:
//! 1. SPSC ring modular head/tail distance conservation (`len = tail - head <= cap`)
//!    and exact modular index equivalence for arbitrary `cap > 0`.
//! 2. Producer push and consumer pop preservation of bounds, FIFO values, and
//!    live slot index uniqueness.
//! 3. Async cancellation permit pool conservation
//!    (`permits_in_flight + permits_available == total_permits`) across acquire,
//!    cancel, single reclaim, and batch drain.
//! 4. Generation-tagged async asset handle ABA safety: strict monotonic
//!    generation allocation ensures stale handles never match recycled slots.

use vstd::prelude::*;

verus! {

// ---------------------------------------------------------------------------
// 1. Lock-free SPSC ring buffer (unbounded capacity `cap > 0`)
// ---------------------------------------------------------------------------

pub struct SpscRingSpec {
    pub cap: nat,
    pub head_seq: nat,
    pub tail_seq: nat,
    pub head_mod: nat,
    pub tail_mod: nat,
    pub slots: Map<nat, nat>,
}

pub open spec fn spsc_len(r: SpscRingSpec) -> nat {
    (r.tail_seq - r.head_seq) as nat
}

pub open spec fn spsc_mod_dist(head_mod: nat, tail_mod: nat, cap: nat) -> nat {
    if tail_mod >= head_mod {
        (tail_mod - head_mod) as nat
    } else {
        (cap + tail_mod - head_mod) as nat
    }
}

pub open spec fn spsc_inv(r: SpscRingSpec) -> bool {
    &&& r.cap > 0
    &&& r.head_seq <= r.tail_seq
    &&& r.tail_seq - r.head_seq <= r.cap
    &&& r.head_mod == r.head_seq % r.cap
    &&& r.tail_mod == r.tail_seq % r.cap
    &&& r.head_mod < r.cap
    &&& r.tail_mod < r.cap
    &&& forall|seq: nat| r.head_seq <= seq && seq < r.tail_seq ==>
            #[trigger] r.slots.dom().contains(seq % r.cap)
}

pub open spec fn spsc_init(cap: nat) -> SpscRingSpec {
    SpscRingSpec {
        cap,
        head_seq: 0,
        tail_seq: 0,
        head_mod: 0,
        tail_mod: 0,
        slots: Map::empty(),
    }
}

pub open spec fn spsc_push(r: SpscRingSpec, val: nat) -> SpscRingSpec {
    let write_idx = r.tail_seq % r.cap;
    let next_tail_seq = r.tail_seq + 1;
    let next_tail_mod = if r.tail_mod + 1 == r.cap { 0 } else { r.tail_mod + 1 };
    SpscRingSpec {
        cap: r.cap,
        head_seq: r.head_seq,
        tail_seq: next_tail_seq,
        head_mod: r.head_mod,
        tail_mod: next_tail_mod,
        slots: r.slots.insert(write_idx, val),
    }
}

pub open spec fn spsc_pop(r: SpscRingSpec) -> SpscRingSpec {
    let next_head_seq = r.head_seq + 1;
    let next_head_mod = if r.head_mod + 1 == r.cap { 0 } else { r.head_mod + 1 };
    SpscRingSpec {
        cap: r.cap,
        head_seq: next_head_seq,
        tail_seq: r.tail_seq,
        head_mod: next_head_mod,
        tail_mod: r.tail_mod,
        slots: r.slots,
    }
}

pub proof fn lemma_mod_succ(x: nat, cap: nat)
    requires
        cap > 0,
    ensures
        (x + 1) % cap == (if (x % cap) + 1 == cap { 0 } else { (x % cap) + 1 }),
{
    let r = x % cap;
    let q = x / cap;
    let r2 = (x + 1) % cap;
    let q2 = (x + 1) / cap;
    assert(x == q * cap + r) by (nonlinear_arith)
        requires cap > 0, r == x % cap, q == x / cap;
    assert(x + 1 == q2 * cap + r2) by (nonlinear_arith)
        requires cap > 0, r2 == (x + 1) % cap, q2 == (x + 1) / cap;
    assert(r < cap);
    assert(r2 < cap);
    if r + 1 == cap {
        assert((q + 1 - q2) * cap == r2) by (nonlinear_arith)
            requires x == q * cap + r, r + 1 == cap, x + 1 == q2 * cap + r2;
        if q + 1 > q2 {
            assert((q + 1 - q2) * cap >= cap) by (nonlinear_arith)
                requires q + 1 > q2, cap > 0;
            assert(false);
        }
        if q + 1 < q2 {
            assert((q + 1 - q2) * cap < 0) by (nonlinear_arith)
                requires q + 1 < q2, cap > 0;
            assert(false);
        }
        assert(q2 == q + 1);
        assert((q + 1 - q2) * cap == 0) by (nonlinear_arith)
            requires q2 == q + 1;
        assert(r2 == 0);
    } else {
        assert(r + 1 < cap);
        assert((q - q2) * cap == r2 - (r + 1)) by (nonlinear_arith)
            requires x == q * cap + r, x + 1 == q2 * cap + r2;
        if q > q2 {
            assert((q - q2) * cap >= cap) by (nonlinear_arith)
                requires q > q2, cap > 0;
            assert(false);
        }
        if q < q2 {
            assert((q - q2) * cap <= -cap) by (nonlinear_arith)
                requires q < q2, cap > 0;
            assert(false);
        }
        assert(q2 == q);
        assert((q - q2) * cap == 0) by (nonlinear_arith)
            requires q2 == q;
        assert(r2 == r + 1);
    }
}

pub proof fn lemma_spsc_slot_indices_unique(
    head_seq: nat,
    tail_seq: nat,
    cap: nat,
    i: nat,
    j: nat,
)
    requires
        cap > 0,
        head_seq <= i,
        i < j,
        j < tail_seq,
        tail_seq - head_seq <= cap,
    ensures
        (i % cap) != (j % cap),
{
    let diff = (j - i) as nat;
    assert(0 < diff && diff < cap);
    let qi = i / cap;
    let ri = i % cap;
    let qj = j / cap;
    let rj = j % cap;
    assert(i == qi * cap + ri) by (nonlinear_arith)
        requires cap > 0, qi == i / cap, ri == i % cap;
    assert(j == qj * cap + rj) by (nonlinear_arith)
        requires cap > 0, qj == j / cap, rj == j % cap;
    if ri == rj {
        assert((qj - qi) * cap == diff) by (nonlinear_arith)
            requires i == qi * cap + ri, j == qj * cap + rj, ri == rj, diff == j - i;
        assert(qj > qi) by (nonlinear_arith)
            requires (qj - qi) * cap == diff, diff > 0, cap > 0;
        assert((qj - qi) * cap >= cap) by (nonlinear_arith)
            requires qj > qi, cap > 0;
        assert(false);
    }
}

pub proof fn lemma_spsc_init_inv(cap: nat)
    requires
        cap > 0,
    ensures
        spsc_inv(spsc_init(cap)),
        spsc_len(spsc_init(cap)) == 0,
        spsc_mod_dist(spsc_init(cap).head_mod, spsc_init(cap).tail_mod, cap) == 0,
{
    assert(0nat % cap == 0) by (nonlinear_arith)
        requires cap > 0;
}

pub proof fn lemma_spsc_modular_distance_exact(r: SpscRingSpec)
    requires
        spsc_inv(r),
        spsc_len(r) < r.cap,
    ensures
        spsc_mod_dist(r.head_mod, r.tail_mod, r.cap) == spsc_len(r),
        spsc_mod_dist(r.head_mod, r.tail_mod, r.cap) < r.cap,
{
    let len = spsc_len(r);
    let qh = r.head_seq / r.cap;
    let qt = r.tail_seq / r.cap;
    assert(r.tail_seq == r.head_seq + len);
    assert(r.head_seq == qh * r.cap + r.head_mod) by (nonlinear_arith)
        requires r.cap > 0, qh == r.head_seq / r.cap, r.head_mod == r.head_seq % r.cap;
    assert(r.tail_seq == qt * r.cap + r.tail_mod) by (nonlinear_arith)
        requires r.cap > 0, qt == r.tail_seq / r.cap, r.tail_mod == r.tail_seq % r.cap;

    if r.tail_mod >= r.head_mod {
        assert((qt - qh) * r.cap + (r.tail_mod - r.head_mod) == len) by (nonlinear_arith)
            requires
                r.tail_seq == r.head_seq + len,
                r.head_seq == qh * r.cap + r.head_mod,
                r.tail_seq == qt * r.cap + r.tail_mod;
        assert(qt >= qh) by (nonlinear_arith)
            requires
                (qt - qh) * r.cap + (r.tail_mod - r.head_mod) == len,
                r.tail_mod >= r.head_mod,
                r.tail_mod < r.cap,
                len >= 0,
                r.cap > 0;
        if qt > qh {
            assert((qt - qh) * r.cap >= r.cap) by (nonlinear_arith)
                requires qt > qh, r.cap > 0;
            assert(false);
        }
        assert(qt == qh);
        assert((r.tail_mod - r.head_mod) == len);
    } else {
        assert((qt - qh - 1) * r.cap + (r.cap + r.tail_mod - r.head_mod) == len) by (nonlinear_arith)
            requires
                r.tail_seq == r.head_seq + len,
                r.head_seq == qh * r.cap + r.head_mod,
                r.tail_seq == qt * r.cap + r.tail_mod;
        assert(r.cap + r.tail_mod - r.head_mod > 0);
        assert(r.cap + r.tail_mod - r.head_mod < r.cap);
        if qt > qh + 1 {
            assert((qt - qh - 1) * r.cap >= r.cap) by (nonlinear_arith)
                requires qt > qh + 1, r.cap > 0;
            assert(false);
        }
        if qt <= qh {
            assert((qt - qh - 1) * r.cap <= -r.cap) by (nonlinear_arith)
                requires qt <= qh, r.cap > 0;
            assert(false);
        }
        assert(qt == qh + 1);
        assert((qt - qh - 1) * r.cap == 0) by (nonlinear_arith)
            requires qt == qh + 1;
        assert((r.cap + r.tail_mod - r.head_mod) == len);
    }
}

pub proof fn lemma_spsc_push_preserves_inv(r: SpscRingSpec, val: nat)
    requires
        spsc_inv(r),
        spsc_len(r) < r.cap,
    ensures
        spsc_inv(spsc_push(r, val)),
        spsc_len(spsc_push(r, val)) == spsc_len(r) + 1,
        spsc_push(r, val).slots.index(r.tail_seq % r.cap) == val,
        forall|seq: nat| r.head_seq <= seq && seq < r.tail_seq ==>
            spsc_push(r, val).slots.index(seq % r.cap) == #[trigger] r.slots.index(seq % r.cap),
        forall|i: nat, j: nat|
            spsc_push(r, val).head_seq <= i && i < j && j < spsc_push(r, val).tail_seq ==>
                #[trigger] (i % r.cap) != #[trigger] (j % r.cap),
{
    let r2 = spsc_push(r, val);
    lemma_mod_succ(r.tail_seq, r.cap);
    assert(r2.tail_mod == r2.tail_seq % r.cap);
    assert(r2.tail_mod < r.cap);
    assert(r2.slots.dom().contains(r.tail_seq % r.cap));
    assert forall|seq: nat| r2.head_seq <= seq && seq < r2.tail_seq implies
        #[trigger] r2.slots.dom().contains(seq % r.cap)
    by {
        if seq < r.tail_seq {
            assert(r.slots.dom().contains(seq % r.cap));
        } else {
            assert(seq == r.tail_seq);
        }
    }
    assert forall|seq: nat| r.head_seq <= seq && seq < r.tail_seq implies
        r2.slots.index(seq % r.cap) == #[trigger] r.slots.index(seq % r.cap)
    by {
        lemma_spsc_slot_indices_unique(r.head_seq, r.tail_seq + 1, r.cap, seq, r.tail_seq);
        assert(seq % r.cap != r.tail_seq % r.cap);
    }
    assert forall|i: nat, j: nat|
        r2.head_seq <= i && i < j && j < r2.tail_seq implies
            #[trigger] (i % r.cap) != #[trigger] (j % r.cap)
    by {
        lemma_spsc_slot_indices_unique(r2.head_seq, r2.tail_seq, r2.cap, i, j);
    }
}

pub proof fn lemma_spsc_pop_preserves_inv(r: SpscRingSpec)
    requires
        spsc_inv(r),
        spsc_len(r) > 0,
    ensures
        spsc_inv(spsc_pop(r)),
        spsc_len(spsc_pop(r)) == spsc_len(r) - 1,
        r.slots.dom().contains(r.head_seq % r.cap),
        forall|seq: nat| spsc_pop(r).head_seq <= seq && seq < spsc_pop(r).tail_seq ==>
            spsc_pop(r).slots.index(seq % r.cap) == #[trigger] r.slots.index(seq % r.cap),
        forall|i: nat, j: nat|
            spsc_pop(r).head_seq <= i && i < j && j < spsc_pop(r).tail_seq ==>
                #[trigger] (i % r.cap) != #[trigger] (j % r.cap),
{
    let r2 = spsc_pop(r);
    lemma_mod_succ(r.head_seq, r.cap);
    assert(r2.head_mod == r2.head_seq % r.cap);
    assert(r2.head_mod < r.cap);
    assert(r.slots.dom().contains(r.head_seq % r.cap));
    assert forall|i: nat, j: nat|
        r2.head_seq <= i && i < j && j < r2.tail_seq implies
            #[trigger] (i % r.cap) != #[trigger] (j % r.cap)
    by {
        lemma_spsc_slot_indices_unique(r2.head_seq, r2.tail_seq, r2.cap, i, j);
    }
}

// ---------------------------------------------------------------------------
// 2. Async cancellation permit reclamation
// ---------------------------------------------------------------------------

pub struct PermitPoolSpec {
    pub total_permits: nat,
    pub permits_available: nat,
    pub permits_in_flight: nat,
    pub cancelled_pending: nat,
}

pub open spec fn permit_inv(p: PermitPoolSpec) -> bool {
    &&& p.permits_in_flight + p.permits_available == p.total_permits
    &&& p.cancelled_pending <= p.permits_in_flight
}

pub open spec fn permit_init(total_permits: nat) -> PermitPoolSpec {
    PermitPoolSpec {
        total_permits,
        permits_available: total_permits,
        permits_in_flight: 0,
        cancelled_pending: 0,
    }
}

pub open spec fn permit_acquire(p: PermitPoolSpec) -> PermitPoolSpec {
    PermitPoolSpec {
        total_permits: p.total_permits,
        permits_available: (p.permits_available - 1) as nat,
        permits_in_flight: p.permits_in_flight + 1,
        cancelled_pending: p.cancelled_pending,
    }
}

pub open spec fn permit_cancel(p: PermitPoolSpec) -> PermitPoolSpec {
    PermitPoolSpec {
        total_permits: p.total_permits,
        permits_available: p.permits_available,
        permits_in_flight: p.permits_in_flight,
        cancelled_pending: p.cancelled_pending + 1,
    }
}

pub open spec fn permit_reclaim_cancelled(p: PermitPoolSpec, count: nat) -> PermitPoolSpec {
    PermitPoolSpec {
        total_permits: p.total_permits,
        permits_available: p.permits_available + count,
        permits_in_flight: (p.permits_in_flight - count) as nat,
        cancelled_pending: (p.cancelled_pending - count) as nat,
    }
}

pub proof fn lemma_permit_acquire_conserves(p: PermitPoolSpec)
    requires
        permit_inv(p),
        p.permits_available > 0,
    ensures
        permit_inv(permit_acquire(p)),
        permit_acquire(p).permits_in_flight + permit_acquire(p).permits_available
            == p.total_permits,
{
}

pub proof fn lemma_permit_cancel_and_reclaim_conserves(p: PermitPoolSpec)
    requires
        permit_inv(p),
        p.cancelled_pending < p.permits_in_flight,
    ensures
        permit_inv(permit_cancel(p)),
        permit_inv(permit_reclaim_cancelled(permit_cancel(p), 1)),
        permit_reclaim_cancelled(permit_cancel(p), 1).permits_available
            == p.permits_available + 1,
        permit_reclaim_cancelled(permit_cancel(p), 1).permits_in_flight
            == p.permits_in_flight - 1,
        permit_reclaim_cancelled(permit_cancel(p), 1).cancelled_pending
            == p.cancelled_pending,
{
}

pub proof fn lemma_permit_batch_drain_conserves(p: PermitPoolSpec, count: nat)
    requires
        permit_inv(p),
        count <= p.cancelled_pending,
    ensures
        permit_inv(permit_reclaim_cancelled(p, count)),
        permit_reclaim_cancelled(p, count).permits_in_flight
            + permit_reclaim_cancelled(p, count).permits_available
            == p.total_permits,
        permit_reclaim_cancelled(p, count).permits_in_flight == 0 ==>
            permit_reclaim_cancelled(p, count).permits_available == p.total_permits,
{
}

// ---------------------------------------------------------------------------
// 3. Generation-tagged async asset handles (ABA safety)
// ---------------------------------------------------------------------------

pub struct AsyncAssetSlotSpec {
    pub occupied: bool,
    pub generation: nat,
    pub asset_id: nat,
}

pub struct AsyncHandleSpec {
    pub slot_index: nat,
    pub generation: nat,
}

pub struct AsyncAssetTableSpec {
    pub slots: Map<nat, AsyncAssetSlotSpec>,
    pub next_gen: nat,
}

pub open spec fn asset_table_inv(t: AsyncAssetTableSpec) -> bool {
    &&& t.next_gen >= 1
    &&& forall|idx: nat| t.slots.dom().contains(idx) ==>
            #[trigger] t.slots.index(idx).generation < t.next_gen
}

pub open spec fn handle_matches(t: AsyncAssetTableSpec, h: AsyncHandleSpec) -> bool {
    t.slots.dom().contains(h.slot_index)
        && t.slots.index(h.slot_index).occupied
        && t.slots.index(h.slot_index).generation == h.generation
}

pub open spec fn asset_alloc(
    t: AsyncAssetTableSpec,
    slot_idx: nat,
    asset_id: nat,
) -> (AsyncAssetTableSpec, AsyncHandleSpec) {
    let gen = t.next_gen;
    let slot = AsyncAssetSlotSpec {
        occupied: true,
        generation: gen,
        asset_id,
    };
    let next_table = AsyncAssetTableSpec {
        slots: t.slots.insert(slot_idx, slot),
        next_gen: gen + 1,
    };
    let handle = AsyncHandleSpec {
        slot_index: slot_idx,
        generation: gen,
    };
    (next_table, handle)
}

pub open spec fn asset_release(t: AsyncAssetTableSpec, slot_idx: nat) -> AsyncAssetTableSpec {
    let gen = t.next_gen;
    let slot = AsyncAssetSlotSpec {
        occupied: false,
        generation: gen,
        asset_id: 0,
    };
    AsyncAssetTableSpec {
        slots: t.slots.insert(slot_idx, slot),
        next_gen: gen + 1,
    }
}

pub proof fn lemma_asset_handle_alloc_strict_mono(
    t: AsyncAssetTableSpec,
    slot_idx: nat,
    asset_id: nat,
)
    requires
        asset_table_inv(t),
    ensures
        asset_table_inv(asset_alloc(t, slot_idx, asset_id).0),
        handle_matches(
            asset_alloc(t, slot_idx, asset_id).0,
            asset_alloc(t, slot_idx, asset_id).1,
        ),
        asset_alloc(t, slot_idx, asset_id).0.next_gen == t.next_gen + 1,
        forall|idx: nat| t.slots.dom().contains(idx) ==>
            #[trigger] t.slots.index(idx).generation
                < asset_alloc(t, slot_idx, asset_id).1.generation,
{
}

pub proof fn lemma_asset_handle_release_invalidates(
    t: AsyncAssetTableSpec,
    h: AsyncHandleSpec,
)
    requires
        asset_table_inv(t),
        handle_matches(t, h),
    ensures
        asset_table_inv(asset_release(t, h.slot_index)),
        !handle_matches(asset_release(t, h.slot_index), h),
        forall|other: AsyncHandleSpec|
            other.slot_index != h.slot_index ==>
                handle_matches(asset_release(t, h.slot_index), other)
                    == #[trigger] handle_matches(t, other),
{
}

pub proof fn lemma_asset_handle_recycle_rejects_stale_aba(
    t: AsyncAssetTableSpec,
    stale: AsyncHandleSpec,
    new_asset_id: nat,
)
    requires
        asset_table_inv(t),
        handle_matches(t, stale),
    ensures
        asset_table_inv(
            asset_alloc(asset_release(t, stale.slot_index), stale.slot_index, new_asset_id).0
        ),
        handle_matches(
            asset_alloc(asset_release(t, stale.slot_index), stale.slot_index, new_asset_id).0,
            asset_alloc(asset_release(t, stale.slot_index), stale.slot_index, new_asset_id).1,
        ),
        !handle_matches(
            asset_alloc(asset_release(t, stale.slot_index), stale.slot_index, new_asset_id).0,
            stale,
        ),
        asset_alloc(asset_release(t, stale.slot_index), stale.slot_index, new_asset_id).1.generation
            > stale.generation,
{
    let released = asset_release(t, stale.slot_index);
    let (reallocated, fresh) = asset_alloc(released, stale.slot_index, new_asset_id);
    assert(stale.generation < t.next_gen);
    assert(fresh.generation == t.next_gen + 1);
    assert(fresh.generation > stale.generation);
    assert(reallocated.slots.index(stale.slot_index).generation == fresh.generation);
}

} // verus!
