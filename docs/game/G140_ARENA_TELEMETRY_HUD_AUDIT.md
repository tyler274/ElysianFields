# G140.389 Audit: `ef-arena-telemetry-hud`

## Scope
- Crate: `crates/ef-arena-telemetry-hud/src/`
- Branch: `feat/g140-arena-telemetry-hud-audit`
- Files updated:
  - `crates/ef-arena-telemetry-hud/src/accessibility.rs`
  - `crates/ef-arena-telemetry-hud/src/telemetry.rs`
  - `crates/ef-arena-telemetry-hud/src/telemetry_window_and_frame_budget_bounds.rs`
- Tests added:
  - `crates/ef-arena-telemetry-hud/tests/g140_arena_telemetry_hud_audit_tests.rs`
- Unchanged invariants:
  - `#![forbid(unsafe_code)]` intact in `src/lib.rs` and `src/telemetry_window_and_frame_budget_bounds.rs`
  - Both zero-escape `#[cfg(kani)]` harnesses in `src/telemetry_window_and_frame_budget_bounds.rs` untouched
  - Zero `Cargo.toml` / `Cargo.lock` / rules edits

## Findings & Fixes
1. **UTF-8 panic and signed-hex bypass in `parse_hex_rgb` (`src/accessibility.rs`)**
   - `parse_hex_rgb` checked only `bytes.len() == 7 && bytes[0] == b'#'` before slicing `&hex[1..3]`, panicking on 7-byte multi-byte UTF-8 inputs (such as `"#\u{00E9}abcd"`) and allowing signed pairs like `"+1"` via `u8::from_str_radix`.
   - Added `!bytes[1..].iter().all(u8::is_ascii_hexdigit)` before slicing.
2. **Deserialized ring-window divide-by-zero and cap bypass (`src/telemetry_window_and_frame_budget_bounds.rs`)**
   - `TelemetryRingWindow::push_sample` evaluated `self.write_cursor % self.cap` directly, panicking if a deserialized instance carried `cap == 0` or growing past `MAX_TELEMETRY_WINDOW_CAP` for oversized `cap`.
   - Now clamps `self.cap` via `clamp_telemetry_window_cap_pure(self.cap)` and truncates oversized buffers before indexing.
3. **Saturating draw-call cast and pure-ASCII compliance (`src/telemetry.rs`)**
   - Replaced `u32::try_from(...).unwrap_or(0) * DRAW_CALLS_PER_STACK_CLUSTER` with `.unwrap_or(u32::MAX).saturating_mul(...)`.
   - Replaced the literal `U+2014` em-dash in the critical hesitation headline with ASCII `-`. All 5 `src/*.rs` files are now strictly pure ASCII.
