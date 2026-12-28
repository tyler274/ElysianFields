# G140 Audit: `ef-procedural-card-art`

- **Crate**: `crates/ef-procedural-card-art`
- **Branch**: `feat/g140-procedural-card-art-audit`
- **Scope**: `src/` hardening + pure-ASCII source cleanup + focused audit regression test suite (zero `Cargo.toml` / `Cargo.lock` changes).

## Findings and Fixes

1. **Kinetic SVG validator bypass & nesting depth (`src/kinetic_menu_art.rs`)**:
   - Added protocol-relative external references (`href="//`, `href='//`, `url(//`) and numeric XML entities (`&#`) to `FORBIDDEN_PATTERNS` so obfuscated or protocol-relative external references fail closed.
   - Added `pub const MAX_SVG_NESTING_DEPTH: usize = 64;` and enforced it before pushing opening tags onto the validator stack.

2. **Non-finite float and dimension/allocation bounds (`src/kinetic_and_weather.rs`)**:
   - Guarded `angle_deg` in `render_kinetic_slash_banner_rgba8`, `render_kinetic_slash_banner_svg`, and `render_halftone_dot_screen_rgba8` with `.is_finite()` before clamping (fixing `NaN.clamp(...) == NaN`).
   - Guarded `tooth_depth_px` with `.is_finite()` and capped `tooth_count` to `3..=512` in `jagged_polygon_vertices`.
   - Clamped raster dimensions in `render_kinetic_slash_banner_rgba8`, `render_halftone_dot_screen_rgba8`, `jagged_polygon_vertices`, and `render_rain_rivulet_normal_flow_rgba8` (`16..=1_024`, preventing `sz * sz` `u32` overflow and OOM).

3. **`Rgba8Buffer` overflow and bounds safety (`src/raster.rs`)**:
   - Switched `count * 4` in `Rgba8Buffer::new` to `count.saturating_mul(4)`.
   - Replaced direct slice indexing in `Rgba8Buffer::get_pixel` and `Rgba8Buffer::set_pixel` with `checked_mul`/`checked_add` and `.get()`/`.get_mut()` so truncated buffers never panic.

4. **Pure-ASCII source cleanup (`src/lib.rs`, `src/raster.rs`)**:
   - Replaced non-ASCII comment glyphs with pure ASCII and escaped runtime `U+2014` em dashes as `\u{2014}` (bit-identical runtime output and digests). All 7 `src/*.rs` files are now strictly pure ASCII.

5. **Verified invariants**:
   - `#![forbid(unsafe_code)]` enabled at crate root (`src/lib.rs`).
   - Zero forbidden spoiler tokens or absolute paths across all 7 `src/*.rs` files.
   - Canonical `ef_core::digest::fnv1a_64` reused throughout (zero new local hash helpers).
   - Both unconditional zero-escape `#[cfg(kani)]` harnesses in `kinetic_menu_art.rs` remain untouched.

## Verification

Added `crates/ef-procedural-card-art/tests/g140_procedural_card_art_audit_tests.rs` (4 tests) covering SVG entity/protocol-relative/nesting rejection, truncated `Rgba8Buffer` safety, non-finite angle/depth and huge `tooth_count` handling, and showcase budget/spoiler invariants.
