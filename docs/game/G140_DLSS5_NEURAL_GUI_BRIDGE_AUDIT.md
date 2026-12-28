# G140.292: `g127_dlss5_neural_gui_bridge` Audit

## Findings
- **Pure ASCII**: `crates/ef-arena-bevy-gui/src/g127_dlss5_neural_gui_bridge.rs` is 100% pure ASCII and emits no non-ASCII UI text.
- **Non-Finite Slider/Budget Safety**: All style-lock, flicker, mask, and VRAM fields are pure integers (`u8`, `u16`, `u32`, `i32`), so `NaN` and `Inf` are unrepresentable; out-of-range values clamp strictly to `0..=10_000` bps (`3_500` bps under `reduced_motion`).
- **Style-Lock & Solari Invariant**: `artist_style_lock_bps` clamps to `DLSS5_MAX_STYLE_LOCK_BPS` (`10_000`), `spatial_radius_halving_allowed` is always coerced to `false` (incrementing `halving_rejections` on `Some(true)` requests), and `restarts_required` stays `0`.
- **Fallback Consistency & Overflow Safety Hardening**:
  - Updated `G127Dlss5NeuralGuiState::enforce_invariants_and_vram` to coerce `active_backend` back to `Dlss5NeuralBackendMode::FallbackPbrWebGpu` whenever `native_neural_pt_enabled == false` (covering direct field mutations as well as `apply_update`).
  - Replaced raw `(vram as i32) - (self.baseline_vram_mib as i32)` subtraction with `i32::try_from(...).unwrap_or(i32::MAX).saturating_sub(...)` to prevent wraparound on extreme `u32` baseline values.

## Verification
- Added `crates/ef-arena-bevy-gui/tests/g140_dlss5_neural_gui_bridge_audit_tests.rs` (3 tests) covering extreme clamping, `reduced_motion` flicker capping, overflow-safe VRAM delta math, unavailable/disabled backend fallback (including re-enable without host capability confirmation), pure-ASCII JSON round-trip, and digest determinism.
