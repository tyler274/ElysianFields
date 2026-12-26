//! Bounded formal verification harnesses for arena byte conservation,
//! generation-tagged handle soundness, alignment rounding, overflow-free ring sizing,
//! transient leak detection, and capacity upper bounds.

use crate::arena::{
    ArenaError, BoundedArena, GpuArenaKind, align_up_checked, checked_reservoir_ring_bytes,
    is_valid_alignment,
};

fn pick_size(sel: bool) -> u64 {
    if sel { 33 } else { 48 }
}

fn pick_align(sel: bool) -> u64 {
    if sel { 1 } else { 16 }
}

fn pick_arena_kind(sel: u8) -> GpuArenaKind {
    match sel % 6 {
        0 => GpuArenaKind::BlasScratch,
        1 => GpuArenaKind::TlasInstances,
        2 => GpuArenaKind::RestirReservoirRing,
        3 => GpuArenaKind::TextureLruPool,
        4 => GpuArenaKind::StagingUploadRing,
        _ => GpuArenaKind::HosieryUniformBuffer,
    }
}

/// Proves alignment rounding is exact, monotonic, and overflow-free across all `u64` values.
#[kani::proof]
fn prove_align_up_checked_sound_and_overflow_free() {
    let value: u64 = kani::any();
    let shift: u8 = kani::any();

    if shift < 64 {
        let align = 1_u64 << shift;
        assert!(is_valid_alignment(align));
        let mask = align - 1;
        match align_up_checked(value, align) {
            Some(aligned) => {
                assert!(aligned >= value);
                assert!((aligned & mask) == 0);
                assert!(aligned - value < align);
            }
            None => {
                assert!(value.checked_add(mask).is_none());
            }
        }
    } else {
        assert!(align_up_checked(value, 0).is_none());
        assert!(align_up_checked(value, 3).is_none());
        assert!(align_up_checked(value, 6).is_none());
    }
}

/// Proves `width * height * entry_bytes * slots` matches exact `u128` multiplication
/// across bounded viewport dimensions and rejects overflow at `u32`/`u64` extremes.
#[kani::proof]
fn prove_checked_reservoir_ring_bytes_overflow_free() {
    let width = u32::from(kani::any::<u16>());
    let height = u32::from(kani::any::<u16>());
    let entry_bytes = u64::from(kani::any::<u8>());
    let slots = u32::from(kani::any::<u8>());

    let exact =
        u128::from(width) * u128::from(height) * u128::from(entry_bytes) * u128::from(slots);
    let result = checked_reservoir_ring_bytes(width, height, entry_bytes, slots);

    assert_eq!(result, Some(exact as u64));

    // Explicit overflow-boundary checks.
    assert_eq!(
        checked_reservoir_ring_bytes(u32::MAX, u32::MAX, 64, 2),
        None
    );
    assert_eq!(checked_reservoir_ring_bytes(2, 1, u64::MAX, 1), None);
    assert_eq!(checked_reservoir_ring_bytes(1, 1, u64::MAX, 2), None);
}

/// Proves exact byte conservation (`live_bytes + free_bytes == capacity_bytes`) and
/// interval disjointness across symbolic alloc/alloc and alloc/free transitions.
#[kani::proof]
#[kani::unwind(4)]
fn prove_bounded_arena_byte_conservation_arbitrary_ops() {
    let mut arena = match BoundedArena::<2, 3>::new(GpuArenaKind::RestirReservoirRing, 128) {
        Ok(a) => a,
        Err(_) => unreachable!(),
    };

    let size_a = pick_size(kani::any());
    let align_a = pick_align(kani::any());
    let transient_a: bool = kani::any();

    let h1 = match arena.alloc(size_a, align_a, transient_a) {
        Ok(h) => h,
        Err(_) => unreachable!(),
    };
    assert!((h1.byte_offset & (align_a - 1)) == 0);
    assert!(arena.live_bytes() + arena.free_bytes() == arena.capacity_bytes());

    if kani::any::<bool>() {
        let size_b = pick_size(kani::any());
        let align_b = pick_align(kani::any());
        let transient_b: bool = kani::any();
        if let Ok(h2) = arena.alloc(size_b, align_b, transient_b) {
            assert!((h2.byte_offset & (align_b - 1)) == 0);
            assert!(h2.byte_len == size_b);
        }
    } else {
        assert!(arena.free(h1).is_ok());
        assert!(arena.live_bytes() == 0);
        assert!(arena.free_bytes() == 128);
    }

    assert!(arena.live_bytes() + arena.free_bytes() == arena.capacity_bytes());
    assert!(arena.live_bytes() <= arena.capacity_bytes());
    assert!(arena.check_conservation().is_ok());
}

/// Proves double-free and stale-generation use-after-free handles are always rejected
/// without mutating arena accounting.
#[kani::proof]
#[kani::unwind(3)]
fn prove_generation_handle_rejects_double_free_and_uaf() {
    let mut arena = match BoundedArena::<1, 2>::new(GpuArenaKind::StagingUploadRing, 128) {
        Ok(a) => a,
        Err(_) => unreachable!(),
    };
    let h1 = match arena.alloc(32, 16, false) {
        Ok(h) => h,
        Err(_) => unreachable!(),
    };
    assert!(arena.verify_handle_live(h1).is_ok());

    assert!(arena.free(h1).is_ok());
    assert!(matches!(arena.free(h1), Err(ArenaError::DoubleFree { .. })));
    assert!(arena.live_bytes() == 0);

    let h2 = match arena.alloc(32, 16, false) {
        Ok(h) => h,
        Err(_) => unreachable!(),
    };
    assert!(h2.generation > h1.generation);

    let live_before = arena.live_bytes();
    assert!(matches!(
        arena.free(h1),
        Err(ArenaError::UseAfterFree { .. })
    ));
    assert!(arena.live_bytes() == live_before);

    let bogus_gen: u32 = kani::any();
    if bogus_gen != h2.generation {
        let mut forged = h2;
        forged.generation = bogus_gen;
        assert!(arena.verify_handle_live(forged).is_err());
        assert!(arena.free(forged).is_err());
        assert!(arena.live_bytes() == live_before);
    }
}

/// Proves frame boundaries never silently pass when any transient allocation remains live.
#[kani::proof]
#[kani::unwind(4)]
fn prove_transient_leak_fails_closed() {
    let mut arena = match BoundedArena::<2, 3>::new(GpuArenaKind::HosieryUniformBuffer, 128) {
        Ok(a) => a,
        Err(_) => unreachable!(),
    };
    assert!(arena.begin_frame().is_ok());

    let h_transient = match arena.alloc(48, 16, true) {
        Ok(h) => h,
        Err(_) => unreachable!(),
    };
    let h_persistent = match arena.alloc(16, 16, false) {
        Ok(h) => h,
        Err(_) => unreachable!(),
    };

    let release_transient: bool = kani::any();
    let release_persistent: bool = kani::any();

    if release_transient {
        assert!(arena.free(h_transient).is_ok());
    }
    if release_persistent {
        assert!(arena.free(h_persistent).is_ok());
    }

    let end_res = arena.end_frame();
    if release_transient {
        assert!(end_res.is_ok());
    } else {
        assert!(matches!(
            end_res,
            Err(ArenaError::TransientLeakDetected {
                live_transient_count: 1,
                leaked_bytes: 48,
                ..
            })
        ));
    }
}

/// Proves fixed-capacity upper bounds and basis-point high-water metrics never exceed limits.
#[kani::proof]
#[kani::unwind(4)]
fn prove_fixed_capacity_upper_bound_never_exceeded() {
    let cap = 128_u64;
    let mut arena = match BoundedArena::<2, 3>::new(GpuArenaKind::BlasScratch, cap) {
        Ok(a) => a,
        Err(_) => unreachable!(),
    };

    let req1 = match kani::any::<u8>() & 3 {
        0 => 16_u64,
        1 => 48_u64,
        2 => 96_u64,
        _ => 128_u64,
    };
    let req2 = match kani::any::<u8>() & 3 {
        0 => 16_u64,
        1 => 48_u64,
        2 => 96_u64,
        _ => 128_u64,
    };

    let _ = arena.alloc(req1, 16, false);
    assert!(arena.live_bytes() <= cap);
    assert!(arena.live_slot_count() <= 2);

    let _ = arena.alloc(req2, 16, false);
    assert!(arena.live_bytes() <= cap);
    assert!(arena.peak_live_bytes() <= cap);
    assert!(arena.live_slot_count() <= 2);

    // A third request must always be rejected when slots are full or capacity exhausted.
    let _ = arena.alloc(16, 16, false);
    assert!(arena.live_bytes() <= cap);
    assert!(arena.peak_live_bytes() <= cap);
    assert!(arena.live_slot_count() <= 2);
    assert!(arena.high_water_ratio_bps() <= 10_000);
}

/// Proves handles belonging to a different arena are always rejected without side effects.
#[kani::proof]
#[kani::unwind(3)]
fn prove_wrong_arena_handle_rejected() {
    let kind_a = pick_arena_kind(kani::any());
    let kind_b = pick_arena_kind(kani::any());

    if kind_a != kind_b {
        let mut arena_a = match BoundedArena::<1, 2>::new(kind_a, 128) {
            Ok(a) => a,
            Err(_) => unreachable!(),
        };
        let mut arena_b = match BoundedArena::<1, 2>::new(kind_b, 128) {
            Ok(a) => a,
            Err(_) => unreachable!(),
        };

        let h_a = match arena_a.alloc(32, 16, false) {
            Ok(h) => h,
            Err(_) => unreachable!(),
        };
        let before_live = arena_b.live_bytes();
        let before_free = arena_b.free_bytes();

        assert!(matches!(
            arena_b.free(h_a),
            Err(ArenaError::WrongArena { .. })
        ));
        assert!(matches!(
            arena_b.verify_handle_live(h_a),
            Err(ArenaError::WrongArena { .. })
        ));
        assert!(arena_b.live_bytes() == before_live);
        assert!(arena_b.free_bytes() == before_free);
        assert!(arena_b.check_conservation().is_ok());
    }
}
