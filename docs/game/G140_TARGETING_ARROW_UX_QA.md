# G140 Targeting Arrow Spline Geometry and Arc Semantics QA

Integration QA suite added at
`crates/ef-targeting-arrow-ux/tests/g140_targeting_arrow_ux_qa_tests.rs`
exercising `ef-targeting-arrow-ux` public APIs (pure integer math, zero floats;
non-finite floating-point inputs are impossible by construction).

## Verified Invariants

1. **Spline Endpoint, Apex Bounds & Symmetry**:
   - Checks horizontal reversal symmetry of `compute_arrow_curve`, monotonic
     arc-height scaling bounded by `max_arc`, safe zero-span degeneration, and
     exact integer `isqrt_u64` checkpoints.
2. **Targeting Color Semantics & Safe SVG Rendering**:
   - Verifies valid `#RRGGBB` hex colors and pure-ASCII labels across all
     `ArrowKind::ALL`, distinct glow colors for `Legal` (`#22c55e`),
     `LegalWithWard` (`#f59e0b`), and `Illegal`, HTML/SVG text escaping,
     instant `0 ms` `clear_overlay`, and deterministic
     `showcase_targeting_arrow_ux()` digest.
3. **Extreme-Integer Sanitization, Segment & Pool Limits**:
   - Verifies `ArrowViewportBounds::new` clamps `i32::MIN`/`i32::MAX` safely
     and fails closed on inverted bounds; `BezierControlPoints` clamping is
     idempotent; `clamp_bezier_segments` and `clamp_max_active_arrows` enforce
     canonical limits; and `ActiveArrowPoolState` saturates cleanly at
     `MAX_ACTIVE_ARROWS` (`128`) and drains to `0` with fail-closed
     overflow/underflow errors.
