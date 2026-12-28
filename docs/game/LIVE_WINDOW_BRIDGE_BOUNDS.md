# Live Window Bridge Event-Queue and Resize Bounds

Pure-integer, zero-float, `wasm32`-clean bounds module added to
`crates/ef-live-window-bridge/src/event_queue_and_resize_bounds.rs`.

## Scope and Constants

- Reuses `DEFAULT_MAX_RETAINED_INTENTS` (`256`) as `DEFAULT_EVENT_QUEUE_CAPACITY`.
- Event-queue capacity: `MIN_EVENT_QUEUE_CAPACITY = 1`, `MAX_EVENT_QUEUE_CAPACITY = 4_096`.
- Logical window dimensions: `MIN_WINDOW_DIMENSION_PX = 320`, `MAX_WINDOW_DIMENSION_PX = 7_680` (defaults `1_280 x 720`).
- DPI scale factor (basis points): `MIN_DPI_SCALE_BPS = 5_000` (`0.50x`), `DEFAULT_DPI_SCALE_BPS = 10_000` (`1.00x`), `MAX_DPI_SCALE_BPS = 40_000` (`4.00x`).
- Zero floating-point math, zero unordered maps, zero wall-clock APIs, zero PRNG, `#![forbid(unsafe_code)]`.

## Guarantees

1. **Event-Queue Admission Conservation** (`admit_events_bounded_pure`):
   - Clamps `capacity` into `[1, 4_096]` and `prior_len` into `[0, capacity]`.
   - Always satisfies `accepted + dropped == requested`, `prior_len + accepted == new_len`, and `new_len <= capacity`.
2. **Window Resize & DPI Scaling Bounds** (`clamp_window_resize_pure`, `validate_window_resize`, `scaled_pixel_dimension_pure`):
   - Enforces `[320, 7_680]` on both logical axes and `[5_000, 40_000]` bps on DPI scale.
   - Computes rounded physical pixel dimensions using overflow-free `u64` half-up integer math.
   - Fail-closed `validate_*` helpers return typed `WindowBridgeBoundsError` on any out-of-range input.

## Kani Harnesses

Two unconditional, zero-escape `#[cfg(kani)]` proof harnesses:

- `proof_event_queue_capacity_and_admission_conservation`
- `proof_window_resize_and_dpi_scale_bps_bounds`
