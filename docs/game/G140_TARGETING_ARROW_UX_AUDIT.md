# G140 Deep Audit: `ef-targeting-arrow-ux`

## Scope

Deep security, arithmetic/overflow, bounds, determinism, SVG/XML hygiene, and
clean-room audit of `crates/ef-targeting-arrow-ux` (`#![forbid(unsafe_code)]`,
zero-float integer Bezier geometry and scoped SVG targeting-arrow overlay).

Audited files:
- `crates/ef-targeting-arrow-ux/src/lib.rs`
- `crates/ef-targeting-arrow-ux/src/types.rs`
- `crates/ef-targeting-arrow-ux/src/evaluator.rs`
- `crates/ef-targeting-arrow-ux/src/geometry.rs`
- `crates/ef-targeting-arrow-ux/src/overlay.rs`
- `crates/ef-targeting-arrow-ux/src/bezier_and_arrow_cap_bounds.rs` (untouched; 2 Kani harnesses preserved)
- `crates/ef-targeting-arrow-ux/src/bevy_plugin.rs` (optional `bevy-plugin` feature)

## Findings and Fixes

1. **Exact integer span and arrowhead clamping (`src/geometry.rs`)**:
   - Previously, `compute_arrow_curve` clamped `span_i64` to `i32::MAX` before
     computing normal offsets `off_x` and `off_y`. For extreme horizontal spans
     (`i32::MIN` to `i32::MAX`), `dx = u32::MAX` exceeded `i32::MAX`, doubling
     `off_y` past `max_arc_height_px`. Extreme diagonals also saturated `u64`
     inside `distance_squared`.
   - Added private `euclidean_dist_u64` using `u128` squared distance and
     integer binary search so both `span_i64` and tangent length `t_len` stay
     exact across all `i32` endpoints, while clamping `span_px` separately to
     `i32::MAX`.
   - Clamped `arrowhead_left` and `arrowhead_right` coordinates to
     `i32::MIN..=i32::MAX` before casting from `i64` to `i32`, eliminating
     wraparound near `i32` boundaries.

2. **XML 1.0 control-character and BiDi stripping (`src/overlay.rs`)**:
   - Updated `escape_svg_text` to strip disallowed XML 1.0 ASCII control
     characters (`0x00..=0x08`, `0x0B`, `0x0C`, `0x0E..=0x1F`, `0x7F`) while
     preserving valid XML whitespace (`\t`, `\n`, `\r`), and to strip Unicode
     zero-width, BiDi override/isolate, and BOM characters (`U+200B..=U+200F`,
     `U+202A..=U+202E`, `U+2066..=U+2069`, `U+FEFF`).

3. **Length-prefixed digest framing and integer saturation (`src/overlay.rs`)**:
   - Replaced unframed `|`-delimited variable string concatenation in
     `compute_overlay_digest` with length-prefixed framing (`{len}:{field}|`)
     and included optional `ward_warning` fields plus arrow/evaluation counts
     to eliminate delimiter-collision ambiguity across tooltips and evaluations.
   - Replaced `by + 5` badge text Y offset with `by.saturating_add(5)`.
   - Replaced `(idx + 1) as u32` in `build_multi_target_chain` with
     `u32::try_from(idx.saturating_add(1)).unwrap_or(u32::MAX)`.

4. **Pure-ASCII source hygiene (`src/types.rs`, `src/evaluator.rs`, `src/overlay.rs`, `src/lib.rs`)**:
   - Escaped 15 raw Unicode em-dash bytes (`U+2014`) as `\u{2014}` (10 in
     `types.rs`, 1 in `evaluator.rs`, 1 in `overlay.rs`, 3 in `lib.rs` tests).
     Runtime tooltip strings remain byte-identical.

## Regression Tests Added

Added `crates/ef-targeting-arrow-ux/tests/g140_targeting_arrow_ux_audit_tests.rs`
(5 tests, `#![forbid(unsafe_code)]`, pure ASCII):
- `escape_svg_text_strips_xml_controls_and_bidi_chars_while_preserving_escaping`
- `compute_arrow_curve_handles_extreme_i32_coordinates_without_arc_overshoot`
- `badge_y_saturates_near_i32_max_without_wrapping`
- `overlay_digest_prevents_delimiter_collision_and_tracks_ward_warning`
- `runtime_tooltips_preserve_exact_unicode_em_dash`

## Verification

Executed offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:
- `cargo fmt -p ef-targeting-arrow-ux -- --check`: PASS
- `cargo clippy -j 2 -p ef-targeting-arrow-ux --lib --tests --offline --locked -- -D warnings`: PASS
- `cargo test -j 2 -p ef-targeting-arrow-ux --lib --tests --offline --locked`: PASS (38/38 total: 28 lib, 0 feature-gated `bevy_plugin_tests`, 2 `bezier_and_arrow_cap_bounds_tests`, 5 `g140_targeting_arrow_ux_audit_tests`, 3 `g140_targeting_arrow_ux_qa_tests`)
- `python3 scripts/check_wall.py`: PASS (3473 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`Direct External Deps: 0`, `Merge Candidates: 0`)
- Pure-ASCII and clean-room scan across `crates/ef-targeting-arrow-ux/**/*.rs`: PASS
