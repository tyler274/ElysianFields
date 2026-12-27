# G140.250 QA Report: `ef-swarm-worktree`

Pure-ASCII QA verification for `crates/ef-swarm-worktree` covering concurrent worktree lease and path bounds, wave specification naming/overlap/forbidden-path validation, and deterministic JSON plan serialization.

## Scope

- Added integration test suite: `crates/ef-swarm-worktree/tests/g140_swarm_worktree_qa_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII, zero forbidden prefixes, zero local hash helpers).
- No production `src/`, `Cargo.toml`, `Cargo.lock`, or `assets/rules/` files were modified.

## Test Coverage

1. `worktree_lease_and_path_bounds_at_extremes`:
   - `clamp_u32` and `clamp_max_leases` across `0`, `MIN_CONCURRENT_LEASES`, `DEFAULT_MAX_CONCURRENT_LEASES`, `MAX_CONCURRENT_LEASES`, and `u32::MAX`.
   - `WorktreeLeaseLedger::default()`, filling to exact `MAX_CONCURRENT_LEASES` cap, rejecting overflow past cap, `u64::MAX` acquire overflow, release reaching `u64::MAX`, corrupted `is_conserved() == false` states, and `validate_lease_accounting` mismatch/overflow paths.
   - `validate_relative_repo_path` and `validate_relative_path_bytes` at exact `MAX_RELATIVE_PATH_BYTES` (512 ok, 513 rejected), drive letters (`c:/`, `Z:/`), leading `/`, backslash, NUL byte, `..` traversal segments, and permitted non-traversal double-dots (`a..b`, `..a`, `a..`).
   - `validate_allowed_repo_path` rejecting `assets/rules` and `assets/rules/sample.txt` while allowing `assets/art/crest.svg`.
2. `wave_spec_naming_overlap_and_forbidden_path_validation`:
   - `validate_wave_spec` rejecting empty/whitespace `wave_id`, empty `base_ref`, empty `lanes`, and `worktree_root`/`target_dir_root` matching or sitting inside `primary_checkout`.
   - Rejecting unsafe lane names (`""`, `"bad/name"`, `"bad\\name"`, `"a..b"`, `"has space"`, `"name!"`), duplicate lane names, invalid branches (`""`, `"   "`, `"feat/has space"`, `"feat/a..b"`), duplicate branches, empty `owned_paths`, `..` traversal in `owned_paths`, dot-only normalized paths (`"./"`), and forbidden path overlap (`"assets/rules/sample.txt"`, `"assets/"`).
   - Detecting nested directory and overlapping wildcard ownership conflicts while allowing disjoint wildcards and `shared_additive_paths`.
   - Edge cases for `normalize_repo_path`, `path_matches_pattern`, `patterns_overlap`, and `is_forbidden_path`.
3. `deterministic_plan_serialization_and_showcase`:
   - Determinism and validation of `showcase_worktree_orchestrator()` and its `sample_wave`.
   - Byte-identical pure-ASCII JSON round-trips for `WorktreeOrchestratorShowcase`, `WaveSpec`, and `WaveManifest`.
   - Default `forbidden_paths` hydration when omitted from minimal `WaveSpec` JSON.
   - Verification that serialized payloads contain no gated v4.x token.

## Findings and Notes

- `validate_wave_spec` validates `lane.branch` by rejecting empty/whitespace strings, spaces, and `".."`, so leading `'-'` or trailing `'/'` are not currently rejected by `validate_wave_spec` alone.
- `crates/ef-swarm-worktree` does not define a standalone hash digest function; determinism is verified by exact structural equality and byte-identical pretty-printed JSON round-trips.
- `Cargo.toml` declares `[[bin]] ef-worktree` depending on `clap`; `wasm32-unknown-unknown` verification was executed with `--lib`.

## Gate Results (Offline, Locked, `CARGO_BUILD_JOBS=2`)

- `cargo fmt -p ef-swarm-worktree -- --check`: PASS
- `cargo clippy -j 2 -p ef-swarm-worktree --all-targets --offline --locked -- -D warnings`: PASS
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-swarm-worktree --lib --offline --locked`: PASS
- `cargo test -j 2 -p ef-swarm-worktree --offline --locked`: PASS (34/34 total: 0 lib unit, 0 bin unit, 3 `g140_swarm_worktree_qa_tests`, 25 `orchestrator_tests`, 4 `qa_parallel_worktree_swarm`, 2 `worktree_lease_and_path_bounds_tests`, 0 doc-tests)
- `python3 scripts/check_wall.py`: PASS (3207 file(s) scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (0 merge candidates, 0 direct external deps, baseline unchanged)
- Clean-room pure-ASCII and gated-token scan on owned files: PASS
