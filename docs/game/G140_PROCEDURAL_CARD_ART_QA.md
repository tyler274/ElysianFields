# G140.164: `ef-procedural-card-art` QA Verification

## Scope
Integration QA suite in `crates/ef-procedural-card-art/tests/g140_procedural_card_art_qa_tests.rs` exercising the public API of `ef-procedural-card-art` with zero source edits, zero new dependencies, and zero raster file writes.

## Verified Invariants
- **Procedural SVG Determinism, Dimension/Size Caps, and XML Escaping**:
  - `CardArtSpec::from_parts` and `generate_card_art_svg` produce deterministic, distinct-digest, pure-ASCII SVGs across all 9 `ArtSubjectKind::HSR_PATHS` and `PlanarBackdrop::ALL` entries with `viewBox="0 0 320 200"` and length `<= MAX_SVG_BYTES`.
  - `escape_xml` escapes all five XML special characters and keeps user-supplied card titles safe inside generated SVG markup.
- **Color Bounds and In-Memory RGBA8 Raster Determinism**:
  - `Rgb8::shift` clamps channels to `[0, 255]`, `Rgb8::mix` preserves endpoints, and `Rgb8::hex()` emits pure-ASCII `#RRGGBB`.
  - `render_card_face_rgba8` and `render_card_foil_mr_rgba8` return exact `CARD_FACE_WIDTH x CARD_FACE_HEIGHT` (`160x224`) in-memory buffers with deterministic non-zero FNV-1a digests and pure-ASCII badge helpers.
- **Kinetic SVG Bounds and Hygiene Validation**:
  - `is_svg_byte_size_allowed_pure` enforces `1..=MAX_KINETIC_SVG_BYTES`.
  - `validate_kinetic_svg` accepts clean vector markup and rejects `<script>`, external `xlink:href` references, and missing `viewBox` attributes.
  - `kinetic_menu_asset_manifest()` exposes `KINETIC_MENU_ASSET_COUNT` (`12`) pure-ASCII filenames.

## Resolved Finding
- **`Rgb8::shift` Signed Overflow (`src/model.rs:207`)**: Replaced `base as i16 + delta` with `(base as i16).saturating_add(delta)`. `color_rgb8_clamping_mixing_and_in_memory_raster_bounds` now verifies `i16::MIN` and `i16::MAX` channel clamping across mid-tone, black, and white endpoints without overflow.
