# Mobile Touch UX and 4 GB SoC Preset Bridge

This document specifies the pure-integer, `wasm32`-clean mobile Arena extensions
added in `crates/ef-mobile-touch-shell/src/arena_touch_controls.rs` (default
features only, zero Bevy dependency).

## 1. Responsive Card-Anatomy & Nested Mechanics-Explainer Drawer

- `ExplainerDrawerState`: `Closed`, `Peek`, `Half`, `Expanded`.
- `compute_explainer_drawer_layout(viewport, state, raw_zoom_bps, nested_count)`:
  - Portrait (`height_px >= width_px`): bottom-anchored sheet spanning full safe
    width (`22%` / `52%` / `86%` of safe height).
  - Landscape (`width_px > height_px`): right-anchored side sheet (`30%` / `44%`
    / `58%` of safe width) so the battlefield remains playable.
  - Zoom is clamped to `MIN_DRAWER_ZOOM_BPS..=MAX_DRAWER_ZOOM_BPS`
    (`10_000..=25_000` bps, 1.0x to 2.5x).
  - Nested mechanics-explainer card slots are bounded by
    `MAX_NESTED_EXPLAINER_DEPTH = 3`.
  - Every non-closed `drawer_rect` stays strictly inside `safe_rect` computed
    via `SafeAreaInsets::clamped_to`.
- `ExplainerDrawerController`: deterministic FSM handling long-press open,
  pinch zoom, vertical detent drag, and dismiss.

## 2. One-Thumb Bottom Phase Ring + Tactile Auto-Pass Toggles

- `TouchAutoPassMode` mirrors `ef-commander-lobby`'s `AutoPassPolicy`:
  - `SmartAutoPassNoLegalMoves` (`"SMART PASS"`, 12 ms haptic)
  - `YieldUntilEndOfTurn` (`"YIELD TURN"`, 24 ms haptic)
  - `HoldFullControl` (`"FULL CTRL"`, 40 ms haptic)
- `ArenaThumbRingLayout` pairs the existing radial `PhaseRingLayout` with three
  ergonomic toggle pills placed on the matching `Handedness` side.
- `ArenaAutoPassToggleState`:
  - Short tap on ActionHub cycles `SmartAutoPassNoLegalMoves` <->
    `YieldUntilEndOfTurn`.
  - Long press (`>= 350 ms`) toggles `HoldFullControl`.
  - `notify_new_stack_item()` interrupts `YieldUntilEndOfTurn` back to
    `SmartAutoPassNoLegalMoves`.
  - `begin_new_turn()` clears `YieldUntilEndOfTurn` while preserving
    `HoldFullControl`.

## 3. Swipe-to-Cast / Drag-to-Target Deadzone FSM

- `CastDragController` operates strictly in integer pixel squared-distances:
  - `PendingDeadzone`: ignores jitter within `deadzone_px` (default `24 px`).
  - `Dragging`: exited deadzone below `cast_commit_up_px` (default `120 px`).
  - `Targeting`: cleared `cast_commit_up_px`; snaps deterministically to the
    closest `TargetAnchor` within `target_snap_radius_px` (default `64 px`).
  - `CommittedCast` on release above `cast_commit_up_px`; `Cancelled` when
    released inside deadzone, pulled back down, or system-cancelled.

## 4. 4 GB Mobile SoC Thermal/VRAM Adaptive Budget Profile

`compute_mobile_4gb_soc_budget(thermal_state, power)` enforces:

| Condition | Mode | Target FPS | VRAM Ceiling | Render Scale | Shadow Atlas |
| --- | --- | --- | --- | --- | --- |
| `Nominal` (normal power) | `Balanced60` | `60` | `1,848 MiB` | `90%` | `1024 px` |
| `Fair` (normal power) | `Balanced60` | `60` | `1,536 MiB` | `82%` | `1024 px` |
| `Serious` or low battery/low power | `BatterySaver30` | `30` | `1,280 MiB` | `75%` | `512 px` |
| `Critical` | `BatterySaver30` | `30` | `992 MiB` | `65%` | `512 px` |

## 5. Formal Bounds Harnesses (`#[cfg(kani)]`)

Two unconditional (zero assumption-escape) harnesses in
`crates/ef-mobile-touch-shell/src/arena_touch_controls.rs`:

1. `prove_explainer_drawer_stays_within_safe_bounds`: verifies drawer and
   card-anatomy rects stay inside `safe_rect` and `zoom_bps` remains clamped
   across arbitrary viewports, insets, detents, and zoom values.
2. `prove_mobile_4gb_soc_budget_bounds`: verifies `vram_budget_mib <= 1_848`,
   `target_fps` is strictly `30` or `60`, and thermal/low-power triggers
   always step down to `30 FPS` / `<= 1,280 MiB`.
