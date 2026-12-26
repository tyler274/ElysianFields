//! Verus inductive specification for fixed-budget GPU slab and ring arenas.
//!
//! Proves:
//! 1. Slab byte conservation: `live + free == capacity` across init, alloc, free.
//! 2. Generation handle monotonicity across slot recycling (no ABA handle aliasing).
//! 3. Zero transient byte leak across frame-boundary ring resets.

use vstd::prelude::*;

verus! {

pub struct SlabArenaSpec {
    pub capacity: nat,
    pub live: nat,
    pub free: nat,
    pub next_gen: nat,
}

pub open spec fn slab_inv(s: SlabArenaSpec) -> bool {
    s.live + s.free == s.capacity && s.next_gen >= 1
}

pub open spec fn slab_init(capacity: nat) -> SlabArenaSpec {
    SlabArenaSpec {
        capacity,
        live: 0,
        free: capacity,
        next_gen: 1,
    }
}

pub open spec fn slab_alloc(s: SlabArenaSpec, size: nat) -> SlabArenaSpec {
    SlabArenaSpec {
        capacity: s.capacity,
        live: s.live + size,
        free: (s.free - size) as nat,
        next_gen: s.next_gen + 1,
    }
}

pub open spec fn slab_free(s: SlabArenaSpec, size: nat) -> SlabArenaSpec {
    SlabArenaSpec {
        capacity: s.capacity,
        live: (s.live - size) as nat,
        free: s.free + size,
        next_gen: s.next_gen + 1,
    }
}

pub proof fn lemma_slab_init_conserves(capacity: nat)
    ensures
        slab_inv(slab_init(capacity)),
        slab_init(capacity).live == 0,
{
}

pub proof fn lemma_slab_alloc_conserves(s: SlabArenaSpec, size: nat)
    requires
        slab_inv(s),
        size <= s.free,
    ensures
        slab_inv(slab_alloc(s, size)),
        slab_alloc(s, size).live == s.live + size,
        slab_alloc(s, size).next_gen > s.next_gen,
{
}

pub proof fn lemma_slab_free_conserves(s: SlabArenaSpec, size: nat)
    requires
        slab_inv(s),
        size <= s.live,
    ensures
        slab_inv(slab_free(s, size)),
        slab_free(s, size).free == s.free + size,
        slab_free(s, size).next_gen > s.next_gen,
{
}

pub struct FrameRingSpec {
    pub capacity: nat,
    pub transient_bytes: nat,
    pub frame_epoch: nat,
}

pub open spec fn ring_inv(r: FrameRingSpec) -> bool {
    r.transient_bytes <= r.capacity
}

pub open spec fn ring_push(r: FrameRingSpec, size: nat) -> FrameRingSpec {
    FrameRingSpec {
        capacity: r.capacity,
        transient_bytes: r.transient_bytes + size,
        frame_epoch: r.frame_epoch,
    }
}

pub open spec fn ring_end_frame(r: FrameRingSpec) -> FrameRingSpec {
    FrameRingSpec {
        capacity: r.capacity,
        transient_bytes: 0,
        frame_epoch: r.frame_epoch + 1,
    }
}

pub proof fn lemma_frame_ring_push_and_reset(r: FrameRingSpec, size: nat)
    requires
        ring_inv(r),
        r.transient_bytes + size <= r.capacity,
    ensures
        ring_inv(ring_push(r, size)),
        ring_inv(ring_end_frame(ring_push(r, size))),
        ring_end_frame(ring_push(r, size)).transient_bytes == 0,
        ring_end_frame(ring_push(r, size)).frame_epoch == r.frame_epoch + 1,
{
}

} // verus!
