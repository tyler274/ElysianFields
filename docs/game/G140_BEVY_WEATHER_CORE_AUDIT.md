# G140.378 `bevy-weather-core` Audit Report

## Scope
Audited `crates/bevy-weather-core/src/` (all 8 source modules) and existing test suites with zero `Cargo.toml`/`Cargo.lock` changes and zero edits to existing zero-escape Kani harnesses (`kani_proofs.rs`, `thunder_delay_and_wetness_bounds.rs`).

## Findings & Fixes
1. **`src/lightning.rs` (`LightningSystemState::step`)**:
   - **Unvalidated `trigger_accumulator`**: Non-finite or negative values (`NaN`, `Inf`, `-Inf`, `< 0`) were accumulated directly (`self.trigger_accumulator += rate * dt`). `NaN` permanently wedged strike scheduling; `Inf` forced back-to-back strikes on every cooldown expiration; valid values also grew without bound while waiting on cooldown. **Fix**: sanitize via `clamp_finite(..., 0.0, 2.0)` before and after adding `rate * dt`.
   - **Permanent `Some(NaN)` wedge in `active_bolt_age_s`**: If `active_bolt_age_s` held `NaN`, `Inf`, `-Inf`, or a negative age, `next_age >= 0.60` evaluated `false` for `NaN` and preserved `Some(NaN)` indefinitely. **Fix**: reset non-finite or negative `active_bolt_age_s` to `None` and evaluate the idle flash envelope. Also sanitize `self.last_flash.normalized_intensity` with `clamp_finite(..., 0.0, 1.0)` before passing it as `prev_intensity`.
   - **Unsanitized `listener_pos` during automatic strike generation**: Compute `tx`/`tz`/`target`/`origin` from `sanitize_vec3(self.listener_pos)` so generated bolt geometry and thunder events never start from non-finite coordinates.
2. **`src/state.rs` (`WeatherDirector::step`)**:
   - **Unvalidated `elapsed_s`**: Non-finite or negative `self.elapsed_s` (e.g., from deserialization or mutation) persisted across steps (`NaN + dt == NaN`). **Fix**: reset `!self.elapsed_s.is_finite() || self.elapsed_s < 0.0` to `0.0` before advancing by `f64::from(dt)`.

## Clean Modules Verified
- `src/atmosphere.rs`: Uses `WeatherParameters::sanitized()`, `clamp_finite`, and bounded `volumetric_step_count.clamp(16, 128)`.
- `src/wetness_ode.rs`: Uses `clamp_finite` on state fields, rates, `dt`, and `max_substeps.clamp(1, 32)`.
- `src/thunder_delay_and_wetness_bounds.rs`: Pure-integer, zero-float, overflow-safe, fail-closed bounds checks with 2 zero-escape Kani proofs (left untouched).
- `src/kani_proofs.rs`: 5 zero-escape bounded Kani models (left untouched).
- `src/plugin.rs` & `src/lib.rs`: Pure ASCII, zero `unsafe`, zero `.unwrap()`/`.expect()`/`panic!`.

## Tests Added
- `crates/bevy-weather-core/tests/g140_bevy_weather_core_audit_tests.rs` (4 tests covering `trigger_accumulator` recovery & bounding, `active_bolt_age_s` clearing, `listener_pos` sanitization, and `WeatherDirector::elapsed_s` reset).
