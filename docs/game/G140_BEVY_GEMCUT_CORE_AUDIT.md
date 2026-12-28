# G140.375 Bevy Gemcut Core Audit

## Scope

Audited and hardened `crates/bevy-gemcut-core/src/` (12 Rust files):

- `concave.rs`
- `export.rs`
- `formal_proofs.rs`
- `format.rs`
- `gemcad_optics_and_intaglio_relief_bounds.rs`
- `geometry.rs`
- `intaglio.rs`
- `lib.rs`
- `meetpoint.rs`
- `optics.rs`
- `optimizer.rs`
- `presets.rs`

Branch: `feat/g140-bevy-gemcut-core-audit` (base `ba0076f9`). No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings and Fixes

1. **`crates/bevy-gemcut-core/src/format.rs`** (`XmlParser::parse_element`)
   - `parse_element` previously recursed with no depth bound, risking stack overflow on deeply nested `.gcs` XML payloads.
   - Added `pub const MAX_XML_DEPTH: usize = 64;` and enforced `self.depth >= MAX_XML_DEPTH` before descending into `parse_element_inner`, failing closed with `GemFormatError::XmlMalformed`.

2. **`crates/bevy-gemcut-core/src/optics.rs`** (`trace_gem_optics`, `fresnel_unpolarized`, `critical_angle_rad`)
   - `trace_gem_optics` previously clamped `max_bounces` but left `grid_res` and `spectral_samples` unbounded, risking OOM or hang on huge inputs (`grid * grid`).
   - Added `pub const MAX_RAYTRACE_GRID_RES: usize = 256;` and `pub const MAX_SPECTRAL_SAMPLES: usize = 64;`, clamping `grid_res` and `spectral_samples` into `[4, MAX_RAYTRACE_GRID_RES]` and `[2, MAX_SPECTRAL_SAMPLES]`.
   - Guarded `fresnel_unpolarized` (returns `1.0`) and `critical_angle_rad` (returns `0.0`) against non-finite inputs (including `inf / inf -> NaN`).

3. **`crates/bevy-gemcut-core/src/meetpoint.rs`** (`tangent_ratio_scale_angle`)
   - Added `!angle_deg.is_finite() || !source_ri.is_finite() || !target_ri.is_finite()` guard returning `0.0` instead of propagating `NaN`.

4. **`crates/bevy-gemcut-core/src/export.rs`** (`export_stl_ascii`, `export_stl_binary`)
   - Replaced direct `mesh.sharp_vertices[i as usize]` indexing with bounds-checked `.get(...)`, skipping invalid out-of-bounds triangles cleanly.
   - Updated `export_stl_binary` to write the actual emitted triangle count into header bytes `80..84` after the loop so skipped triangles never desynchronize the STL header from payload length.

5. **Static Checks**
   - Verified `#![forbid(unsafe_code)]`, 0 non-ASCII bytes across all 12 `src/*.rs` files, and intact zero-escape `#[cfg(kani)]` harnesses in `formal_proofs.rs` (8) and `gemcad_optics_and_intaglio_relief_bounds.rs` (2).

## Regression Tests

Added `crates/bevy-gemcut-core/tests/g140_bevy_gemcut_core_audit_tests.rs` (3 tests):

- `gcs_xml_parser_rejects_deeply_nested_elements_without_stack_overflow`
- `optics_and_meetpoint_helpers_reject_non_finite_values`
- `stl_exporters_skip_out_of_bounds_triangle_indices_without_panicking`

## Offline Verification Gates

Executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p bevy-gemcut-core -- --check`: PASS
- `cargo clippy -j 2 -p bevy-gemcut-core --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 1.40s)
- `cargo test -j 2 -p bevy-gemcut-core --lib --test g140_bevy_gemcut_core_audit_tests --test g140_bevy_gemcut_core_qa_tests --test gemcad_optics_and_intaglio_relief_bounds_tests --test formal_property_tests --test intaglio_tests --offline --locked`: PASS (21/21; build 3.14s)
  - `src/lib.rs` unit tests: 0 passed; 0 failed; 0 ignored (0.00s)
  - `tests/formal_property_tests.rs`: 8 passed; 0 failed; 0 ignored (0.00s)
  - `tests/g140_bevy_gemcut_core_audit_tests.rs`: 3 passed; 0 failed; 0 ignored (0.00s)
  - `tests/g140_bevy_gemcut_core_qa_tests.rs`: 3 passed; 0 failed; 0 ignored (0.02s)
  - `tests/gemcad_optics_and_intaglio_relief_bounds_tests.rs`: 2 passed; 0 failed; 0 ignored (0.00s)
  - `tests/intaglio_tests.rs`: 5 passed; 0 failed; 0 ignored (0.00s)
- `python3 scripts/check_wall.py`: PASS (`3319 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`, `Direct External Deps=0`, `Merge Candidates=0`)
