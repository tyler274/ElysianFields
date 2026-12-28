# G140 `ef-card-renderer-core` Audit

Deep code, logic, bounds, SVG/XML escaping, and clean-room audit of `crates/ef-card-renderer-core/src/`.

## Findings and Fixes

1. **`crates/ef-card-renderer-core/src/model.rs`**
   - Fixed `PowerToughnessState::effective_toughness` wrapping bug where `self.damage_marked as i32` turned values above `i32::MAX` (including `u32::MAX`) negative and erroneously increased effective toughness. Now computes the difference in `i64` and clamps cleanly to `[i32::MIN, i32::MAX]`.
2. **`crates/ef-card-renderer-core/src/lib.rs`**
   - Escaped the literal `U+2014` em-dash in `showcase_card_renderer_core` as `\u{2014}` to keep the source file strictly pure ASCII while preserving exact runtime output and digests.
   - Switched `total_svg_bytes` accumulation to `saturating_add`.
3. **`crates/ef-card-renderer-core/src/layout.rs`**
   - Escaped the two literal `U+00B7` middle dots in the collector line format string as `\u{00b7}` so the source file is strictly pure ASCII while preserving existing runtime behavior and digests.
4. **`crates/ef-card-renderer-core/src/svg.rs`**
   - Escaped `'--'`/`'-'` dash width match arms (`U+2014`/`U+2013`) as `'\u{2014}' | '\u{2013}'` so all 6 `src/*.rs` files are strictly pure ASCII.
   - Tightened nested `<title>` stripping in `emit_procedural_art` to verify `t_start < t_end` before calling `replace_range`, and escaped `art_digest_hex` with `escape_xml` before interpolating into the nested `data-digest` attribute.

## Verification Summary

- Confirmed `#![forbid(unsafe_code)]`, zero `.unwrap()` / `.expect()` / `panic!` / `unsafe` in `src/*.rs`, `ef_core::digest::fnv1a_64` reuse (zero duplicate hash helpers), and strictly pure ASCII across all 6 `src/*.rs` files.
- Left both zero-escape `#[cfg(kani)]` harnesses in `card_frame_layout_and_text_fit_bounds.rs` untouched.
- Added focused regression coverage in `crates/ef-card-renderer-core/tests/g140_card_renderer_core_audit_tests.rs`.
