# G140.442: `ef-gpu-golden` Safety, Bounds & Clean-Room Audit

## Scope

Audited `crates/ef-gpu-golden/src/` for PNG decoding bounds, path traversal hygiene, non-finite float guards, `#![forbid(unsafe_code)]`, pure-ASCII hygiene, and zero-escape Kani proofs. No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings & Fixes

1. **`lib.rs`**:
   - Added crate-root `#![forbid(unsafe_code)]`.
2. **`ratchet.rs` (`decode_stored_rgba_png`)**:
   - Rejected duplicate `IHDR` chunks fail-closed.
   - Enforced `1..=MAX_RESOLUTION` (`1..=1024`) on `IHDR` `width` and `height` prior to pixel buffer allocation to prevent OOM from crafted PNG headers.
3. **`ratchet.rs` (`verify_against_goldens`)**:
   - Verified decoded reference PNG dimensions match `resolution` (`GpuGoldenError::ResolutionMismatch`).
4. **`ratchet.rs` (`sanitize_relative_path`)**:
   - Rejected standalone `.` path segments alongside `..`, backslashes, and leading slashes.
5. **Pure-ASCII doc comments (`backend.rs`, `ratchet.rs`)**:
   - Replaced 4 non-ASCII characters (`U+00D7`, `U+0394`) with pure ASCII (`x`, `Delta-E`).

## Verified Clean

- All 4 `src/*.rs` files are now 100% pure ASCII with zero raw Unicode dashes.
- Zero production `.unwrap()`, `.expect()`, `panic!`, or `unsafe` calls across `src/`.
- Both zero-escape `#[cfg(kani)]` harnesses in `golden_psnr_threshold_and_rect_bounds.rs` remain intact.

## Regression Tests

Added `crates/ef-gpu-golden/tests/g140_gpu_golden_audit_tests.rs` (2 tests):
- `rejects_invalid_resolution_empty_backends_and_non_finite_perturbation`
- `rejects_mismatched_png_resolution_against_manifest`

## Verification Commands

- `rustfmt --edition 2024` on all touched `.rs` files
- `cargo fmt -p ef-gpu-golden -- --check`
- `cargo clippy -j 2 -p ef-gpu-golden --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-gpu-golden --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
