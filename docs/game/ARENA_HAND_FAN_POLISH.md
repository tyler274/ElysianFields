# Arena Hand-Fan Arc Polish

This document specifies the pure-integer, `wasm32`-clean hand-fan polish layer
added in `crates/ef-tabletop-hand-layout/src/arena_fan_polish.rs` (default
features only, zero Bevy dependency).

## 1. Quadratic Bezier Hand-Fan Arc (`0..=15` Cards)

- `FanViewportPreset`: `Desktop`, `Tablet`, and `Mobile` presets tuned in
  basis points (`0..=10_000`).
- `eval_quad_bezier_clamped(p0, p1, p2, t_bps)` evaluates quadratic Bezier
  curves strictly in `i64` integer arithmetic with zero floating-point values
  (zero NaN/Inf).
- `compute_clamped_spacing_bps` clamps horizontal card spacing inside
  `[min_spacing_bps, max_spacing_bps]` and caps it at `span_bps`.

## 2. Playable-Card Legality Halo Taxonomy

`PlayableHaloKind` exposes deterministic priority and RGBA hex tints:

- `None` (`#00000000`, priority `0`)
- `LandDrop` (`#38D399FF`, priority `1`)
- `Castable` (`#4DC9F6FF`, priority `2`)
- `InstantSpeed` (`#FFD166FF`, priority `3`)
- `CommanderCast` (`#C084FCFF`, priority `4`)

## 3. Smart Auto-Pass Dimming & Interrupt Overrides

- `AutoPassDimmingMode::Normal`: `0` bps dimming across all cards.
- `AutoPassDimmingMode::AutoPassActive`: `AUTOPASS_DIM_BPS` (`4_500`) across
  all cards while auto-pass is engaged.
- `AutoPassDimmingMode::InterruptOverride`: forces `0` bps dim on all playable
  cards while softening unplayable cards to `INTERRUPT_UNPLAYABLE_DIM_BPS`
  (`2_200`) so legal responses stand out immediately.

## 4. Hover-Peek Lift & Symmetric Neighbor Push

Hovering slot `h` raises `h` upward by `hover_lift_bps`, flattens tilt to `0`,
scales to `hover_scale_bps`, elevates `z_index` to `100`, and pushes neighbors
symmetrically outward by `neighbor_push_bps / |idx - h|`.

## 5. Formal Harnesses (`#[cfg(kani)]`)

Two unconditional (zero assumption-escape) harnesses live in
`crates/ef-tabletop-hand-layout/src/arena_fan_polish.rs`:

1. `prove_bezier_arc_bounds_and_monotonic_x`: proves coordinates stay inside
   `0..=10_000` with monotonic X ordering when `p0_x <= p2_x`.
2. `prove_clamped_spacing_and_dimming_bounds`: proves spacing stays inside
   `[0, span_bps]` and dimming stays in `0..=10_000` with `interrupt_override`
   clearing dim on every playable card.
