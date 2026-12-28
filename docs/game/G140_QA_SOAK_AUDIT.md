# G140.501 `ef-qa-soak` Audit Report

- **Branch**: `feat/g140-qa-soak-audit` (base `34e833fc` / `feat/g63-unified-desktop-web`)
- **Crate**: `crates/ef-qa-soak` (`#![forbid(unsafe_code)]`, 4 source modules)
- **Scope**: `crates/ef-qa-soak/src/`, `crates/ef-qa-soak/tests/g140_qa_soak_audit_tests.rs`, `docs/game/G140_QA_SOAK_AUDIT.md`

## Findings & Fixes

1. **Unbounded soak iteration and turn ceilings** (`src/commander_soak.rs`, `src/roguelike_soak.rs`, `src/lib.rs`)
   - `run_commander_soak` previously looped `0..config.games` and passed arbitrary `config.turns_per_game` directly to `run_pod_turn_loop`; `run_roguelike_soak` looped `0..config.runs` without a ceiling.
   - Added `MAX_COMMANDER_SOAK_GAMES = 10_000` and `MAX_ROGUELIKE_SOAK_RUNS = 10_000` (re-exported from `lib.rs`) and enforced the existing `MAX_SOAK_TICKS` cap on `turns_per_game`. Oversized configs fail closed immediately with explicit `invariant_violations` and zero iterations executed.
2. **Unchecked modulo/indexing panic guards** (`src/commander_soak.rs`, `src/roguelike_soak.rs`)
   - Guarded `build_seeded_pod_spec` against empty `spec.seats` before `% spec.seats.len()` and `rotate_left`.
   - Guarded `verify_pod_redaction_sample` against `seat_idx >= COMMANDER_SEAT_COUNT` before indexing `expected_lib_lens` / `expected_hands`.
   - Guarded `traverse_and_populate_run` against empty `seats` and `simulate_currency_wars_pass` against empty `unit_pool` before modulo indexing.
3. **Overflow-safe accounting and odds summation** (`src/lib.rs`, `src/commander_soak.rs`, `src/roguelike_soak.rs`)
   - Switched `total_violations`, `games_completed`, `total_turns`, `total_priority_passes`, `redaction_checks_passed`, `runs_completed`, `planes_verified`, `star_merges_executed`, `save_roundtrips_verified`, `next_obj`, `next_zone`, and `steps` to saturating arithmetic.
   - Widened `verify_global_economy_odds` summation to `u16` so wrapping `u8` odds cannot silently sum to `100`.
4. **Regression tests added** (`tests/g140_qa_soak_audit_tests.rs`)
   - `commander_soak_rejects_oversized_games_and_turns_without_hanging`: confirms `games = usize::MAX` and `turns_per_game = u32::MAX` fail closed immediately.
   - `roguelike_soak_rejects_oversized_runs_without_hanging`: confirms `runs = usize::MAX` and combined oversized `run_full_soak_suite` fail closed.
   - `conservation_checks_reject_overflow_in_both_additions`: confirms overflow in either addition fails `check_soak_outcome_conservation_pure` and `validate_soak_release_gate_pure`.

## Checked & Clean

- `#![forbid(unsafe_code)]` present in `src/lib.rs`; zero `unsafe`, zero `HashMap`/`HashSet`, zero `std::fs`, zero non-ASCII bytes across all 4 `src/*.rs` modules and test files.
- Both zero-escape `#[cfg(kani)]` harnesses intact (`proof_soak_ticks_clamp_and_validate_exact`, `proof_soak_outcome_conservation_and_zero_crash_gate`; zero proof assumption escapes). The sole `gate.unwrap()` resides inside the Kani proof's verified `else` branch.
- `audit_hsr_catalog` continues checking restricted terms via fragmented concatenation (zero literal token).
- Zero `Cargo.toml`/`Cargo.lock` edits, zero `/home/` or `/tmp/` literal paths, zero AI attribution.

## Offline Verification Gates

- `cargo fmt -p ef-qa-soak -- --check`: PASS
- `cargo clippy -j 2 -p ef-qa-soak --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 -p ef-qa-soak --lib --tests --offline --locked`: PASS (`9/9`: `0` unit, `3` `g140_qa_soak_audit_tests`, `2` `g140_qa_soak_qa_tests`, `2` `soak_duration_and_conservation_bounds_tests`, `2` `soak_suite`)
- `python3 scripts/check_wall.py`: PASS (`3446` file(s) scanned, `0` violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`, `Direct External Deps=0`, `Merge Candidates=0`)
