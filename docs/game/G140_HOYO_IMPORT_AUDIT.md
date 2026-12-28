# G140 ef-hoyo-import Deep Audit

## Scope

Deep code, logic, security, and clean-room audit of all 4 source files under
`crates/ef-hoyo-import/src/` (2,430 lines total):
- `src/lib.rs` (1,406 lines)
- `src/main.rs` (216 lines)
- `src/mcp.rs` (526 lines)
- `src/pmx_mesh_and_bone_limit_bounds.rs` (282 lines)

Baseline checks:
- `#![forbid(unsafe_code)]` already present in `src/lib.rs`, `src/main.rs`, and `src/pmx_mesh_and_bone_limit_bounds.rs`.
- Pure ASCII across all 4 `src/*.rs` files.
- Reuses `ef_hoyo_model_catalog::{sha256_bytes, sha256_file}` with zero duplicate hash/PRNG helpers.
- Both zero-escape `#[cfg(kani)]` harnesses in `src/pmx_mesh_and_bone_limit_bounds.rs` left untouched.

## Findings and Fixes

1. **Unbounded PMX reads and NUL target handling (`src/lib.rs`)**:
   - `read_and_parse_pmx` and `verify_mirror` (when `parse_pmx_enabled` is true) read `.pmx` files with `fs::read` without checking file size first.
   - `resolve_target` did not reject NUL bytes in `target`.
   - Fix: add `MAX_PMX_FILE_BYTES = 64 MiB` metadata guard before reading in both `read_and_parse_pmx` and `verify_mirror`, and fail closed on targets containing `\0`.

2. **Silent overwrite when `out_obj == out_json` (`src/lib.rs`)**:
   - `groom_hair` allowed identical `out_obj` and `out_json` paths, overwriting the `.obj` output with JSON while still returning the `.obj` digest.
   - Fix: return `ImportError::InvalidGroomParam { field: "out_json", .. }` when `request.out_obj == request.out_json`.

3. **Unbounded stdio MCP request line buffering (`src/mcp.rs`)**:
   - `run_stdio_server` called `reader.read_line` with no byte cap.
   - Fix: cap each request line at `MAX_MCP_LINE_BYTES = 4 MiB` via `reader.by_ref().take(...)`, discard the tail of oversized lines without unbounded buffering, and emit a `-32600` JSON-RPC error.

4. **Skipped texture-count cap on empty material table (`src/pmx_mesh_and_bone_limit_bounds.rs`)**:
   - `validate_material_texture_table_pure(&[], MAX_PMX_TEXTURES + 1)` returned `Ok(0)` because `validate_material_texture_slot_pure` only ran inside the material loop.
   - Fix: validate `texture_count <= MAX_PMX_TEXTURES` explicitly before the loop.

## Tests Added

- `crates/ef-hoyo-import/tests/g140_hoyo_import_audit_tests.rs` (3 tests covering NUL target rejection, identical `out_obj`/`out_json` rejection, and empty-material-table texture cap enforcement).
