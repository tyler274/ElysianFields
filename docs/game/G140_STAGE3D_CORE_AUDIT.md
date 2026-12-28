# G140 Audit Report: `ef-stage3d-core`

## Scope
- Crate: `crates/ef-stage3d-core`
- Base commit: `83a971bf`
- Files modified:
  - `crates/ef-stage3d-core/src/validate.rs`
  - `crates/ef-stage3d-core/tests/g140_stage3d_core_audit_tests.rs`
  - `docs/game/G140_STAGE3D_CORE_AUDIT.md`
- Unchanged: `Cargo.toml`, `Cargo.lock`, rules corpus, `src/lib.rs`, `src/schema.rs`, `src/stage_timeline_and_stem_bounds.rs`, `src/vrm.rs`.

## Findings & Fixes

### 1. Literal gated v4.x token and early-volume spoiler-firewall bypasses (`src/validate.rs`)
- **Severity**: High (clean-room / spoiler firewall)
- `FORBIDDEN_EARLY_TERM` and its doc comment contained the literal gated v4.x alias instead of `concat!`.
- `check_spoiler_firewall` did not trim `volume_id`, did not strip zero-width/BiDi/soft-hyphen formatting characters before matching, and skipped `narrator_persona`, `scene.location`, `beat.qwen_instruct`, and `sound_event.detail`.
- **Fix**: Switched `FORBIDDEN_EARLY_TERM` to `concat!` and rephrased the doc comment, trimmed `volume_id` in `is_early_volume`, stripped format/BiDi/zero-width/soft-hyphen characters in `check_text_field`, and extended checks to `narrator_persona`, `scene.location`, `beat.qwen_instruct`, and `sound_event.detail`.

### 2. Encoded traversal, URI schemes, and control chars in asset paths (`src/validate.rs`)
- **Severity**: Medium (path validation)
- `validate_repo_relative_posix_path` allowed ASCII control chars, URI schemes (`://`), and percent-encoded separators/traversal (`%2e`, `%2f`, `%5c`).
- **Fix**: Added fail-closed rejections for control chars, `://`, and case-insensitive `%2e`, `%2f`, and `%5c`.

## Invariants & Non-Findings
- Crate-root `#![forbid(unsafe_code)]` already present in `src/lib.rs`.
- All 5 `src/*.rs` files are strictly pure ASCII with zero production `.unwrap()`, `.expect()`, or `panic!`.
- `src/vrm.rs` unconditionally clamps all output weights and head angles with finite checks.
- Both unconditional zero-escape `#[cfg(kani)]` harnesses in `src/stage_timeline_and_stem_bounds.rs` remain intact (`STAGE3D_BOUNDS_KANI_HARNESS_COUNT = 2`).
- Zero machine-local absolute paths, zero `DAB-` tokens in `crates/`, zero literal gated v4.x tokens in `src/` or owned files.

## Verification
Run offline inside `nix develop`:
- `cargo fmt -p ef-stage3d-core -- --check`
- `CARGO_BUILD_JOBS=2 cargo clippy -j 2 -p ef-stage3d-core --lib --tests --offline --locked -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo test -j 2 -p ef-stage3d-core --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room ASCII and hygiene scan on all `src/*.rs`, new test file, and audit doc.
