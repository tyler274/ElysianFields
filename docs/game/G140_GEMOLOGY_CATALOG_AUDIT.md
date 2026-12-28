# G140 ef-gemology-catalog Deep Audit

## Scope

Deep code, logic, security, and clean-room audit of all 7 source files under
`crates/ef-gemology-catalog/src/` (3,404 lines total):
- `src/lib.rs` (43 lines)
- `src/catalog.rs` (885 lines)
- `src/intaglio_and_upgrade_scoring.rs` (387 lines)
- `src/intaglio_proj.rs` (525 lines)
- `src/main.rs` (513 lines)
- `src/mcp.rs` (436 lines)
- `src/permanence_and_bounds.rs` (615 lines)

Baseline checks:
- `#![forbid(unsafe_code)]` already present in both `src/lib.rs` and `src/main.rs`.
- Pure ASCII across all 7 `src/*.rs` files.
- Reuses `ef_hoyo_model_catalog::sha256_bytes` with zero duplicate hash/PRNG helpers.
- All 4 zero-escape `#[cfg(kani)]` harnesses in `src/intaglio_and_upgrade_scoring.rs` (2) and `src/permanence_and_bounds.rs` (2) left untouched.

## Findings and Fixes

1. **Wavefront `.obj` header injection (`src/catalog.rs`)**:
   - `export_cut_obj` ran `object_name` through `to_ascii_display`, which preserved `\r`, `\n`, and control characters, allowing arbitrary `.obj` geometry lines to be injected after the `o <name>` header.
   - Fix: add `sanitize_obj_name` replacing ASCII control characters and whitespace with `_` and trimming edge underscores.

2. **Symlink loop recursion and unbounded file reads (`src/catalog.rs`)**:
   - `collect_design_files` kept its `visited` set local to each recursive frame and followed symlinked directories, enabling infinite recursion / stack overflow on symlink loops.
   - `load_json`, `load_design_from_path`, and `scan_directory` read files without checking size ceilings.
   - Fix: skip symlinks via `entry.file_type()?.is_symlink()`, cap directory recursion at `MAX_SCAN_DEPTH = 16`, and enforce `MAX_CATALOG_JSON_BYTES = 16 MiB` and `MAX_DESIGN_FILE_BYTES = 4 MiB` before reading. Also reject NUL bytes in `resolve_design_target`.

3. **Non-finite/overflowing projection bounds and unbounded PMX read (`src/intaglio_proj.rs`)**:
   - `project_triangles_to_heightfield` did not validate `max_depth_mm.is_finite() && max_depth_mm > 0.0`, and extreme finite vertex coordinates (e.g., `[-1e38, 1e38]`) overflowed `span_x` to `Inf`, producing `Inf * 0.0 = NaN`.
   - `project_pmx_file_to_heightfield` read `.pmx` files without a size ceiling.
   - Fix: validate `max_depth_mm`, reject non-finite `span`/`center`/`scale`, skip triangles with non-finite projected vertices, and enforce `MAX_PMX_FILE_BYTES = 64 MiB` with ASCII-sanitized error paths.

4. **Panic on short `sha256` field in `ef-gemology-cli list` (`src/main.rs`)**:
   - `&r.sha256[..12]` panicked if a loaded catalog manifest JSON contained a record with fewer than 12 characters in `sha256`.
   - Fix: use `r.sha256.get(..12).unwrap_or(&r.sha256)`.

5. **Narrowing overflow in MCP `gemology_project_intaglio` (`src/mcp.rs`)**:
   - JSON `f64` fields (`margin`, `max_depth_mm`, `bevel_strength`, `bust_top_fraction`) were cast directly `as f32` without checking finiteness after narrowing (so `1e40` became `f32::INFINITY`).
   - Fix: validate each optional numeric argument parses as a finite `f32` and use checked `usize::try_from` for integer parameters.

## Tests Added

- `crates/ef-gemology-catalog/tests/g140_gemology_catalog_audit_tests.rs` (5 tests covering OBJ name sanitization, NUL target rejection, non-finite `max_depth_mm` and extreme `1e38` bbox rejection, MCP `1e40` `f32` overflow rejection, and symlink-loop termination in `scan_directory`).
