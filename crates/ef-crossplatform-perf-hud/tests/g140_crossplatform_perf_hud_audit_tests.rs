#![forbid(unsafe_code)]

//! Targeted audit regression tests for `ef-crossplatform-perf-hud`.
//!
//! Covers:
//! - `parse_hex_rgb` rejects signed-hex and non-hex ASCII inputs cleanly.
//! - `FocusRingState::focus_next` / `focus_prev` handle deserialized out-of-range
//!   `active_index` (including `usize::MAX`) without overflow panics.
//! - `nearest_rank_percentile` returns `0` cleanly on an empty slice.
//! - `FrameProfiler` and `GpuArenaTelemetry` enforce window and underflow bounds.

use ef_crossplatform_perf_hud::{
    AdaptiveQualityController, FRAME_WINDOW_LEN, FocusRingState, FrameProfiler, FrameSample,
    GpuArenaTelemetry, MobileGraphicsApi, PlatformCapabilities, ThermalState,
    nearest_rank_percentile, parse_hex_rgb,
};

#[test]
fn parse_hex_rgb_rejects_signed_and_non_hex_ascii() {
    assert_eq!(parse_hex_rgb("#FF00AA"), Some((255, 0, 170)));
    assert_eq!(parse_hex_rgb("001122"), Some((0, 17, 34)));

    for bad in [
        "#+1+2+3",
        "#-10000",
        "#+a+b+c",
        "#GG0000",
        "#12345",
        "#1234567",
        "#\u{00e9}abcd",
    ] {
        assert_eq!(parse_hex_rgb(bad), None, "expected None for {bad:?}");
    }
}

#[test]
fn focus_ring_handles_out_of_range_active_index_without_overflow() {
    let mut ring = FocusRingState::new(vec!["a".to_owned(), "b".to_owned(), "c".to_owned()]);
    ring.active_index = usize::MAX;
    assert!(ring.focus_next().is_some());
    assert!(ring.active_index < 3);

    ring.active_index = usize::MAX;
    assert!(ring.focus_prev().is_some());
    assert!(ring.active_index < 3);

    let mut empty = FocusRingState::new(Vec::new());
    empty.active_index = usize::MAX;
    assert_eq!(empty.focus_next(), None);
    assert_eq!(empty.focus_prev(), None);
}

#[test]
fn nearest_rank_percentile_empty_slice_returns_zero() {
    assert_eq!(nearest_rank_percentile(&[], 50), 0);
    assert_eq!(nearest_rank_percentile(&[], 95), 0);
    assert_eq!(nearest_rank_percentile(&[100, 200, 300], 50), 200);
}

#[test]
fn profiler_capacity_and_arena_underflow_guards() {
    let mut profiler = FrameProfiler::new(usize::MAX);
    assert_eq!(profiler.capacity(), FRAME_WINDOW_LEN);
    for i in 0..(FRAME_WINDOW_LEN * 2) {
        profiler.push(FrameSample {
            frame_us: (i as u64) * 100,
            draw_calls: 10,
            hologram_summons: 1,
            network_rtt_ms: 20,
        });
    }
    assert_eq!(profiler.len(), FRAME_WINDOW_LEN);
    assert!(
        profiler
            .as_sorted_us_slice()
            .windows(2)
            .all(|w| w[0] <= w[1])
    );

    let mut arena = GpuArenaTelemetry::new(0);
    arena.record_alloc(128);
    assert_eq!(arena.usage_pct(), 100);
    assert!(!arena.record_free(256));
    assert!(arena.record_free(128));
    assert!(arena.zero_leak_assert().is_ok());

    let mut ctrl = AdaptiveQualityController::new(PlatformCapabilities::Mobile {
        graphics_api: MobileGraphicsApi::Vulkan,
        thermal_state: ThermalState::Nominal,
        battery_percent: 250,
        on_battery_saver: false,
    });
    let ev = ctrl.set_battery_state(20, false);
    assert!(ev.changed);
}
