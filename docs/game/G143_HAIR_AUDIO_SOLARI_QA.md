# G143 Hair, Raytraced Audio, and Solari Lighting QA

## Scope
Audited and added targeted regression QA across:
- `crates/bevy-any-hair`
- `crates/bevy-raytraced-audio`
- `crates/ef-solari-lighting`

Zero `Cargo.toml` or `Cargo.lock` edits.

## Bug Found and Fixed
1. `crates/bevy-any-hair/src/math.rs` (`Aabb3::distance_sq_to_point`):
   Guarded against empty/inverted boxes (`self.min > self.max`) and non-finite box or
   query coordinates by returning `f32::INFINITY`. Previously, calling
   `distance_sq_to_point` on `Aabb3::empty()` triggered a `clamp` panic (`min <= max`).

## Regression Suites Added
- `crates/bevy-any-hair/tests/g143_hair_xpbd_qa.rs` (3 tests):
  `Aabb3` empty/inverted/`NaN` distance safety, `clamp01`/`smoothstep` sanitization,
  XPBD Cosserat compliance/stiffness conservation, substep/stretch/clearance/particle
  budgets, and `GuideConfig`/`compute_xpbd_bind_u` monotonicity.
- `crates/bevy-raytraced-audio/tests/g143_raytraced_audio_qa.rs` (3 tests):
  propagation delay clamping, distance gain and ISO-inspired air absorption bounds,
  Doppler/muffle/RT60/`Aabb` `NaN`/`Inf` safety, and pure-integer headphone ITD/ILD,
  bounce cap, and energy conservation guards.
- `crates/ef-solari-lighting/tests/g143_solari_reservoir_psr_qa.rs` (3 tests):
  48-byte unified reservoir policy and DLSS 5 fallback mode selection, fail-closed
  non-finite guards across ReSTIR eligibility, dielectric specular probability,
  metal/dielectric/hosiery PSR routing, and guide-buffer validation, plus dual-TLAS
  multi-frame soak zero-leak verification.
