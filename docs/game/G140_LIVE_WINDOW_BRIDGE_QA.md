# G140 Live Window Bridge Input Routing and Viewport Bounds QA

Integration test suite in
`crates/ef-live-window-bridge/tests/g140_live_window_bridge_qa_tests.rs`
covering cross-device input routing, event-queue conservation, viewport resize
and DPI scaling bounds, AccessKit HUD snapshots, and the 4-target platform
matrix.

## Coverage Summary

| Test | Scope | Verified Invariant |
| --- | --- | --- |
| `input_routing_cross_device_focus_wrap_pointer_hitbox_and_zero_ms_skip` | `BridgeInputRouter`, `PointerHitboxTable` | Keyboard focus wraparound, `FocusAction` clamp, hitbox selection, `NaN`/`Inf` pointer safety, wheel scroll, and `0ms` `InstantSkip` contract |
| `event_queue_capacity_admission_and_overflow_conservation` | `admit_events_bounded_pure`, `validate_event_queue_capacity` | Monotonic clamping, fail-closed bounds checks, `accepted + dropped == requested` and `new_len <= capacity` including `usize::MAX` |
| `viewport_resize_dpi_scaling_and_fail_closed_validation` | `WindowResizeBounds`, `scaled_pixel_dimension_pure`, `validate_window_resize` | Dimension `[320, 7_680]` and DPI `[5_000, 40_000]` bps bounds, half-up integer rounding, exact `u64` pixel count, typed errors |
| `headless_bridge_app_accesskit_snapshot_and_platform_matrix` | `target_platform_matrix`, `build_accesskit_hud_snapshot`, `build_headless_window_bridge_app` | 4 target platforms covered, pure-ASCII AccessKit HUD nodes, clean headless Bevy `0.20.1` frame ticks |
