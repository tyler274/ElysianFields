# G140.358 Shader Lab Audit

## Scope

Audited and hardened `crates/ef-shader-lab/src/` (6 Rust files, 3362 lines pre-fix):

- `bevy_plugin.rs`
- `catalog.rs`
- `dlss5_neural_pt.rs`
- `lib.rs`
- `reflector.rs`
- `wesl_pipeline.rs`

Branch: `feat/g140-shader-lab-audit` (base `acc7021b`). No `Cargo.toml`, `Cargo.lock`, rules files, or `.wgsl`/`.wesl` shader assets were modified (all shader digests preserved).

## Findings and Fixes

1. **`crates/ef-shader-lab/src/wesl_pipeline.rs`** (`parse_import_statement`, `BoolExprParser`, `eval_conditionals`, `ModuleResolver::resolve`)
   - `parse_import_statement`: previously sliced `&body[brace_start + 1..brace_end]` without checking `brace_end <= brace_start`, causing a slice-index panic on malformed imports like `import package::common_math } { foo;`. Added an explicit `if brace_end <= brace_start` check returning `Err(WeslError::Syntax { .. })`.
   - Added `MAX_WESL_NESTING_DEPTH = 64` and enforced it in:
     - `BoolExprParser::enter_nested` (called from `parse_unary` and `parse_primary`) to prevent stack overflow on deeply nested `!` or `(` boolean expressions in `@if(...)`.
     - `eval_conditionals_inner` to prevent stack overflow on deeply nested `@if` blocks.
     - `ModuleResolver::resolve` (`self.visiting.len() >= MAX_WESL_NESTING_DEPTH`) to prevent stack overflow on deep acyclic import chains.

2. **`crates/ef-shader-lab/src/catalog.rs`** (doc comment)
   - Replaced non-ASCII `U+00D7` (`4 x 16-byte`) in the `UNIFIED_PATH_RESERVOIR_BYTES` doc comment with pure ASCII so all 6 `src/*.rs` files are 100% pure ASCII.

3. **Static Checks**
   - Verified `#![forbid(unsafe_code)]`, pure ASCII across all `src/*.rs` files post-fix, zero modified `.wgsl`/`.wesl` digests, and intact zero-escape `#[cfg(kani)]` harnesses in `dlss5_neural_pt.rs`.

## Regression Tests

Added `crates/ef-shader-lab/tests/g140_shader_lab_audit_tests.rs` (3 tests):

- `misordered_import_braces_fail_closed_without_panicking`: verifies malformed `import package::common_math } { foo;` returns `Err(WeslError::Syntax { .. })` instead of panicking.
- `deeply_nested_if_expressions_blocks_and_imports_fail_closed`: verifies 100-deep parenthesized `@if`, 100-deep `!` negation, 80-deep nested `@if` blocks, and a 70-module acyclic import chain all return `Err(WeslError::Syntax { .. })`.
- `empty_and_comment_only_wgsl_validate_cleanly_or_fail_closed`: verifies comment-only WGSL validates cleanly with zero entry points and zero bindings.

## Offline Verification Gates

Executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-shader-lab -- --check`: PASS
- `cargo clippy -j 2 -p ef-shader-lab --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 1.72s)
- `cargo test -j 2 -p ef-shader-lab --lib --test g140_shader_lab_audit_tests --test g140_shader_lab_qa_tests --test g97_wesl_shaders --offline --locked`: PASS (33/33; build 5.66s)
  - `src/lib.rs` unit tests: 20 passed; 0 failed; 0 ignored (0.06s)
  - `tests/g140_shader_lab_audit_tests.rs`: 3 passed; 0 failed; 0 ignored (0.01s)
  - `tests/g140_shader_lab_qa_tests.rs`: 3 passed; 0 failed; 0 ignored (0.12s)
  - `tests/g97_wesl_shaders.rs`: 7 passed; 0 failed; 0 ignored (0.12s)
- `python3 scripts/check_wall.py`: PASS (`3303 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`, `Direct External Deps=0`, `Merge Candidates=0`)
