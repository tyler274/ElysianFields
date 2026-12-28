# G140.179 Tabletop Hand Layout QA

## Scope

Adds integration QA coverage in
`crates/ef-tabletop-hand-layout/tests/g140_tabletop_hand_layout_qa_tests.rs`
(`#![forbid(unsafe_code)]`, pure ASCII, reusing the existing public API):

- **Arc symmetry & viewport bounds** (`arc_symmetry_and_viewport_bounds_clamping_hold`):
  - Across `Desktop`, `Tablet`, and `Mobile` presets, mirrored slots share exact Y elevation and opposite tilt signs within `1` centidegree (`0.01 deg` integer truncation rounding) while center tilt is `0`.
  - All slot coordinates clamp strictly inside `[VIEWPORT_MIN_BPS, VIEWPORT_MAX_BPS]`; `eval_quad_bezier_clamped` clamps `t_bps` into `[0, 10_000]` keeping outputs within control-point bounds.
- **Hover lift, zoom offsets & hand-size guards** (`hover_lift_zoom_offsets_and_empty_oversized_hand_safety`):
  - Empty polish layouts stay safe; `compute_hand_fan_bounds` rejects `0` (`ZeroCards`) and `> MAX_FAN_CARD_COUNT` (`TooManyCards`) fail-closed.
  - Hovering lifts the card, flattens tilt to `0`, applies `hover_scale_bps`, raises `z_index`, and pushes immediate neighbors symmetrically.
  - Desktop (`1318x768`) and mobile (`390x844`) hit-bounds stay clipped inside the viewport with disjoint horizontal hitboxes matching `hit_test_fan_bounds`.
- **Digest & showcase determinism** (`showcase_layout_and_json_digest_are_deterministic_and_ascii`):
  - `fan_layout_bounds_digest` is reproducible and sensitive to hover changes.
  - Repeated `showcase_tabletop_hand_layout()` and `showcase_tabletop_hand_layout_json()` outputs are byte-identical and pure ASCII.
