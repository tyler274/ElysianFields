//! Dedicated single-test binary proving zero heap allocations in `process_block`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use bevy_binaural_dsp::{BinauralSpatialProcessor, EarlyTapDsp, SpatialDspParams};

struct CountingAllocator;

static COUNTING: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            let _ = ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[test]
fn steady_state_process_block_allocates_zero_bytes() {
    let mut proc = BinauralSpatialProcessor::new(48_000).expect("valid sample rate");
    let mut taps = Vec::with_capacity(16);
    for i in 0..16 {
        taps.push(EarlyTapDsp {
            delay_s: 0.01 + i as f32 * 0.008,
            direction_local: [((i as f32) * 0.7).sin(), 0.2, -((i as f32) * 0.7).cos()],
            gain: [0.3, 0.25, 0.2],
        });
    }
    let mut params = SpatialDspParams {
        direction_local: [0.6, 0.25, -0.75],
        direct_gain: [1.0, 0.9, 0.8],
        muffle_cutoff_hz: 6_500.0,
        propagation_delay_s: 0.02,
        doppler_ratio: 1.02,
        early_taps: taps,
        rt60_s: [1.2, 0.9, 0.6],
        room_volume_m3: 420.0,
        outdoor_factor: 0.0,
    };
    proc.set_params_immediate(&params);

    let mono = vec![0.25_f32; 256];
    let mut stereo = vec![[0.0_f32; 2]; 256];

    // Warm-up block.
    proc.process_block(&mono, &mut stereo);

    ALLOC_COUNT.store(0, Ordering::SeqCst);
    COUNTING.store(true, Ordering::SeqCst);

    for step in 0..128 {
        let angle = step as f32 * 0.08;
        params.direction_local = [angle.sin(), 0.1 * (angle * 2.0).sin(), -angle.cos()];
        proc.set_params(&params);
        proc.process_block(&mono, &mut stereo);
    }

    COUNTING.store(false, Ordering::SeqCst);
    let allocs = ALLOC_COUNT.load(Ordering::SeqCst);
    println!("Steady-state process_block + set_params (128 blocks x 256 samples): allocs={allocs}");
    assert_eq!(
        allocs, 0,
        "expected 0 heap allocations during steady-state DSP"
    );
}
