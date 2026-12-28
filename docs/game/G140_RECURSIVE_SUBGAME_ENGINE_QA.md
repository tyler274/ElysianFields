# G140.171 Recursive Subgame Engine QA (`ef-recursive-subgame-engine`)

Status: PASS
Crate: `crates/ef-recursive-subgame-engine`
Test File: `crates/ef-recursive-subgame-engine/tests/g140_recursive_subgame_engine_qa_tests.rs`

## Scope Verified

- **CR 727 depth caps and config validation**: Verifies `SUBGAME_BOUNDS_KANI_HARNESS_COUNT == 2`, `MIN_SUBGAME_DEPTH == 0`, `MAX_SUBGAME_DEPTH == 4`, `SubgameDepthState` clamping and push/pop symmetry, root guards (`InsufficientPlayers`, `InvalidConfig`, `DuplicatePlayer`, `NoActiveSubgame`), invalid subgame configs (`InvalidMaxDepthConfig`, non-positive `starting_life`, negative `FixedLifeLoss`), and fail-closed `DepthCapExceeded` beyond depth `4`.
- **Nested stack/commander/zone isolation and digest parity**: Steps across depths `0 -> 1 -> 2` with distinct commander tax, commander damage, and stack frames at each level, unwinding back to depth `0` while asserting `parent_digest_parity_ok`, `parent_tax_isolated`, `parent_damage_isolated`, `parent_stack_isolated`, discarded child counts, and exact CR 727.4 `HalveLifeRoundedUp` life loss (`21 -> 10`, `1 -> 0` elimination).
- **Card partition conservation and wish boundary guards**: Checks `partition_cards_pure`, `restore_parent_cards_pure`, `u32::MAX` overflow rejection in `validate_card_partition_conservation_pure`, and `RecursiveSubgameEngine` wish rejections (`InSuspendedParentGame`, `AlreadyInActiveSubgame`, `NotOwnedByRequester`, `NotInSideboardPool`), plus releasing wish claims on unwind.
- **Penalty variants, snapshot round-trip, and showcase determinism**: Verifies `compute_life_loss`/`apply_life_penalty` across `HalveLifeRoundedUp`, `FixedLifeLoss`, and `None`, lossless `to_snapshot_json`/`from_snapshot_json` round-trip preserving `full_stack_digest()`, and byte-identical pure-ASCII `run_recursive_subgame_showcase()` / `run_recursive_subgame_showcase_json()`.

## Verification Gates

Run offline via `nix develop /home/luluco/code/hsr_by_brando -c` with `CARGO_BUILD_JOBS=2`:

- `cargo fmt -p ef-recursive-subgame-engine -- --check`
- `cargo clippy -j 2 -p ef-recursive-subgame-engine --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-recursive-subgame-engine --offline --locked`
- `cargo test -j 2 -p ef-recursive-subgame-engine --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Pure-ASCII and clean-room scan on the two owned files.
