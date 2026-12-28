# G140.261 Audit and Fix: `ef-engine-mcp` Formal Ratchet Checks

## Root Cause

All 5 failing tests in `crates/ef-engine-mcp/tests/cli_and_mcp.rs` reported on base `94dc9ff0`:

1. `all_thirty_three_tools_execute_end_to_end_via_jsonrpc`
2. `ef_cli_subprocess_ci_verify_and_list_tools`
3. `g40_cloth_studio_and_fv4_tools_and_cli_work_end_to_end`
4. `g44_oracle_compiler_chaos_sim_fv5_tools_and_cli_work_end_to_end`
5. `g50_formal_ratchet_vi_triad_and_release_gate_tools_and_cli_work_end_to_end`

failed due to a single scope mismatch inside `crates/ef-engine-mcp/src/tools.rs`, NOT a formal proof regression:

- `formal/proof-ratchet.json` stores the workspace-wide baseline (`kani_harnesses: 708`, `verus_proof_fns: 76`, `lean_theorems: 123`), produced by `scripts/check_proof_ratchet.py`, which recursively counts `#[kani::proof]` attributes across all `.rs` files under `crates/` (excluding `target/` and ignoring comments and literals).
- On `94dc9ff0`, `python3 scripts/check_proof_ratchet.py` passes with `kani_harnesses=712, verus_proof_fns=76, lean_theorems=123, forbid_unsafe_game_crates=196` and zero escapes.
- However, the three ratchet handlers (`handle_check_g40_formal_ratchet_iv_summary`, `handle_check_g44_formal_ratchet_v_summary`, and `handle_run_formal_ratchet_vi_showcase`) set `workspace_kani_harness_count` to `formal_kani_total + gpu_arena_kani_count` (38, covering only `ef-formal-proofs` and `ef-gpu-arena-verifier`), then checked `workspace_kani_harness_count >= ratchet_kani` (`38 >= 708`), producing `ratchet_ok = false` and cascading into the `fv4`, `fv5`, and `fv6` readiness checks.

## Fix

Added pure-Rust, zero-dependency helpers in `crates/ef-engine-mcp/src/tools.rs` matching `scripts/check_proof_ratchet.py` semantics:

- `match_rust_raw_string_start`, `match_rust_char_literal_end`, `strip_rust_comments_and_strings`: strip line comments, nested block comments, strings, raw strings (`r`, `br`, `cr`), and char/byte literals while preserving lifetimes.
- `count_kani_proof_attrs`, `count_kani_harnesses_recursive`, `count_workspace_kani_harnesses`: recursively scan `crates/**/*.rs` (skipping `target/` directories) and count `#[kani::proof]` attributes with optional whitespace.

Updated all three ratchet handlers (`fv4`, `fv5`, `fv6`) to compute `workspace_kani_harness_count = count_workspace_kani_harnesses("crates")`. No formal floor or verification gate was weakened:

- `formal_kani_total >= 23 / 27 / 31` remains enforced.
- `ratchet_kani >= 30 / 34 / 34` remains enforced.
- `workspace_kani_harness_count >= ratchet_kani` remains enforced (now comparing the full workspace scan against `formal/proof-ratchet.json`).
- `workspace_kani_harness_count >= 30 / 34 / 38`, `verus_proof_fn_count >= ratchet_verus`, `lean_theorem_count >= ratchet_lean`, and `proof_escapes == 0` remain enforced.

## Gate Results (Offline, Locked, `CARGO_BUILD_JOBS=2`)

- `python3 scripts/check_proof_ratchet.py` (baseline verification): PASS (`kani_harnesses=712, verus_proof_fns=76, lean_theorems=123, forbid_unsafe_game_crates=196`)
- `cargo fmt -p ef-engine-mcp -- --check`: PASS
- `cargo clippy -j 2 -p ef-engine-mcp --all-targets --offline --locked -- -D warnings`: PASS (1m 52s)
- `cargo test -j 2 -p ef-engine-mcp --offline --locked`: PASS (46/46 total: 0 lib, 0 `ef-cli`, 0 `ef-engine-mcp`, 42/42 `cli_and_mcp`, 4/4 `g140_engine_mcp_qa_tests`, 0 doc-tests)
- `python3 scripts/check_wall.py`: PASS (3186 file(s) scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (0 merge candidates, 0 direct external deps, baseline unchanged)
- Clean-room pure-ASCII and diff scan: PASS
