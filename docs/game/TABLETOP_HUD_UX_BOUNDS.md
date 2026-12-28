# Tabletop HUD UX Layout & Containment Bounds

Module: `ef_tabletop_hud_ux::hud_layout_and_containment_bounds`

## Invariants

1. **Viewport safe-area clamping**:
   - Reuses `odds_overlay::{PixelRect, ViewportSize}` directly.
   - `clamp_hud_viewport_pure` clamps viewport dimensions into `320..=7_680`.
   - `compute_safe_area_rect_pure` subtracts insets with saturating arithmetic so inner bounds always stay inside the viewport with zero underflow or overflow.
2. **HUD scale basis-point bounds (`5_000..=20_000`)**:
   - `clamp_hud_scale_bps_pure` idempotently clamps scales into `0.50x..=2.00x` (`DEFAULT_HUD_SCALE_BPS = 10_000`).
   - `scale_dimension_bps_pure` performs overflow-free `u64` scaling.
3. **Fail-closed panel-inside-viewport containment**:
   - `validate_panel_in_viewport_pure` rejects zero-size panels, `u32` coordinate overflow, and any edge past `vp.width`/`vp.height`.
   - `clamp_panel_in_viewport_pure` guarantees `x + width <= vp.width` and `y + height <= vp.height`.

## Verification

- Integration tests cover `VIEWPORT_1280X720`, `u32::MAX` overflow guards, collapsed safe areas, scale clamping, and panel containment.
- `HUD_LAYOUT_BOUNDS_KANI_HARNESS_COUNT = 2` unconditional zero-escape `#[cfg(kani)]` harnesses verify safe-area/scale bounds and panel containment.
- The module enforces `#![forbid(unsafe_code)]`, pure integer math, zero unordered maps, zero clocks or randomness, and `wasm32-unknown-unknown` compatibility.
