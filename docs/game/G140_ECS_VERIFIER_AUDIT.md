# G140.434: `ef-ecs-verifier` Safety, Bounds & Clean-Room Audit

## Scope

Audited `crates/ef-ecs-verifier/src/` for soundness bugs, false-positive/false-negative verification checks, unchecked indexing, hash boundary collisions, `#![forbid(unsafe_code)]`, pure-ASCII hygiene, and zero-escape Kani proofs. No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings & Fixes

1. **`verifier.rs` (`check_concurrent_conflicts`)**:
   - Added `if sorted_names.len() < 2 { continue; }` after `sorted_names.dedup()` so a duplicate-only parallel group (e.g. `["solo", "solo"]`) cannot emit a false `ImmediateStructuralInParallel` conflict for a single system.
   - Replaced panicking `system_map[...]` indexing with `system_map.get(...)`.
2. **`verifier.rs` (`compute_report_digest`)**:
   - Added length-prefixed string mixing (`mix_str`) for schedule names, conflict archetypes/producers/consumers, and wave system names to prevent boundary-shift digest collisions.
3. **Pure-ASCII diagnostics and docs (`lib.rs`, `model.rs`, `verifier.rs`)**:
   - Replaced 6 non-ASCII math symbols (`U+2229`, `U+2205`) with ASCII (`R & D != empty`, `R & D = empty`, `W & D = empty`).

## Verified Clean

- `#![forbid(unsafe_code)]` enabled at crate root (`src/lib.rs`) and in `audits.rs`, `model.rs`, `verifier.rs`.
- All 5 `src/*.rs` files are now 100% pure ASCII.
- Zero floating-point arithmetic anywhere in the crate.
- Both zero-escape `#[cfg(kani)]` harnesses in `archetype_and_invariant_bounds.rs` remain intact.

## Regression Tests

Added `crates/ef-ecs-verifier/tests/g140_ecs_verifier_audit_tests.rs` (3 tests):
- `duplicate_only_parallel_group_does_not_flag_immediate_structural_conflict`
- `report_digest_distinguishes_shifted_string_boundaries`
- `self_dependency_cycle_returns_error`

## Verification Commands

- `rustfmt --edition 2024` on all touched `.rs` files
- `cargo fmt -p ef-ecs-verifier -- --check`
- `cargo clippy -j 2 -p ef-ecs-verifier --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-ecs-verifier --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
