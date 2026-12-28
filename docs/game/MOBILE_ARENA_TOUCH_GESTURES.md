# Mobile Arena Touch Gestures, Swipe-to-Cast & Compact Stack Drawer

## Overview

`crates/ef-mobile-touch-shell/src/arena_mobile_gestures.rs` implements the
pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean mobile
Arena touch UX subsystems layered on top of existing safe-area and digest
primitives (`compute_safe_rect`, `classify_breakpoint`, `json_digest`).

## Subsystems

1. **Long-Press Card Zoom & Nested-Keyword Inspection (`MobileInspectFsm`)**
   - Transitions: `Idle -> Pressing -> CardZoomed -> KeywordStack`.
   - Cancels pending holds when drag exceeds `drag_slop_px` (default `16 px`).
   - Promotes to `CardZoomed` once elapsed hold time reaches `long_press_ms`
     (default `280 ms`).
   - Bounds nested keyword stack depth to `MAX_NESTED_EXPLAINER_DEPTH` (`3`)
     with clean `PopNestedKeyword` and `Dismiss` transitions.
2. **Swipe-Up-to-Cast Arc with Cancel-Zone Hysteresis (`SwipeCastArcController`)**
   - Pure-integer quadratic Bezier sampling (`sample_arc`) from card anchor to
     pointer with configurable vertical loft.
   - Sanitized hysteresis thresholds enforce
     `0 <= cancel_enter_px <= cancel_exit_px <= arm_distance_px` (defaults:
     `84 <= 112 <= 120 px`), preventing jitter oscillation at the boundary.
   - Single-shot `cast_dispatched` latch guarantees at most one cast emission
     per swipe lifecycle and forbids committing inside `CancelZone`.
3. **Safe-Area-Clamped Pinch/Pan Camera (`SafeAreaBattlefieldCamera`)**
   - Clamps zoom inside `[SAFE_CAM_MIN_ZOOM_BPS, SAFE_CAM_MAX_ZOOM_BPS]`
     (`8_000..=24_000`, i.e., `0.80x..=2.40x`).
   - Derives symmetric pan bounds directly from `compute_safe_rect(viewport)`
     expanded by `(zoom_bps - 10_000) / 10_000`, preventing battlefield drift
     outside hardware insets on portrait/landscape phones and tablets.
4. **Compact Collapsible LIFO Stack Drawer (`CompactStackDrawerState`)**
   - Detents: `Collapsed` (badge), `Peek` (top spell preview), `Expanded`
     (up to 5 visible LIFO rows with `overflow_count`).
   - Always anchored inside `safe_rect` opposite the dominant thumb so it
     never occludes the auto-pass toggle or hardware cutouts.
5. **Thumb-Reach Auto-Pass Toggle Geometry (`ThumbAutoPassGeometry`)**
   - Ergonomic corner placement (`BottomRight` / `BottomLeft` by `Handedness`)
     for `PhonePortrait`, `PhoneLandscape`, `Tablet`, and `FoldableUnfolded`.
   - Enforces a `44 px` minimum tap target floor (clamped only on tiny
     viewports so `button_rect.is_within(safe_rect)` always holds).
6. **Deterministic Digest (`arena_mobile_gestures_digest`)**
   - Reuses `crate::digest::json_digest` (`ef_core::digest::fnv1a_64`).

## Formal Kani Harnesses (`ARENA_MOBILE_GESTURES_KANI_HARNESS_COUNT = 2`)

Both harnesses are unconditional (zero assumption-escape primitives):

1. `proof_safe_area_camera_zoom_and_pan_always_bounded`
   - Verifies arbitrary viewport sizes, insets, pinch ratios, and pan deltas
     always remain strictly inside computed zoom and pan bounds.
2. `proof_swipe_cast_cancel_hysteresis_never_double_fires`
   - Verifies arbitrary drag/release sequences never commit a cast more than
     once and never commit while leaving `cast_dispatched` unset.

## Verification

Offline verification covers:

- `cargo fmt -p ef-mobile-touch-shell -- --check`
- `cargo clippy --offline -j 2 -p ef-mobile-touch-shell --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-mobile-touch-shell`
- `cargo test --offline -j 2 -p ef-mobile-touch-shell -- --nocapture`
- `python3 scripts/check_wall.py`
- Clean-room pure-ASCII scan (zero `U+2014`, zero absolute home-dir paths, zero AI attribution).
