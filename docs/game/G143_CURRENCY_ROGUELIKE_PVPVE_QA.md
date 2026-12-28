# G143.53 Currency Wars, Roguelike Core, and PvPvE QA

## Scope

Branch: `feat/g143-currency-roguelike-pvpve-qa` (base `d7aed516`).
Target crates audited:
- `crates/ef-currency-wars`
- `crates/ef-roguelike-core`
- `crates/ef-roguelike-pvpve`

No `Cargo.toml`, `Cargo.lock`, production code, or rules files were modified.

## Audit Findings

Zero blocking production defects were found across the three audited crates:
- `ef-currency-wars`: `level_odds` clamps and sums to `100` for all `u8` inputs; `EconomyWallet` saturates gold safely and resets XP at `MAX_LEVEL`; `convert_currency_exact_pure`, `spend_sink_pure`, and `grant_faucet_reward_pure` enforce exact integer conservation and fail closed on zero amounts/rates, insufficient balances, daily/seasonal faucet ceilings, and `u64` overflow; `CoOpRaidLedger` enforces `1..=4` unique seats and transfer caps; `synthesize` is symmetric across all 36 component pairs.
- `ef-roguelike-core`: `PlaneMap::generate` is deterministic per seed with guaranteed boss reachability across all 3 planes; `validate_roguelike_map_dag` rejects empty, oversized (`> 64`), duplicate, unknown-edge, cyclic (including disconnected components), and unreachable-boss graphs; `BoundedRelicInventory` enforces `16` slots, `5` stacks/relic, and `5_000` bps synergy cap; `RunHpState` clamps to `0..=max_hp`; `RoguelikeRunState::from_snapshot_json` rejects invalid HP, protocol, plane counts, and unknown `current_node`.
- `ef-roguelike-pvpve`: `BetrayalExtractionState` enforces phase transitions, single defections, clamped `15..=300` s timer conservation, and exact `split_loot_exact_conserved` sums (including `u64::MAX` totals); `settle_four_seat_raid` and `PvPvEExtractionBag` guarantee zero starter-deck, banked-stash, safe-pocket, or permanent learned-design/schematic loss; `ExtractionVaultProfileV1` verifies schema, non-empty control-free player ID, and FNV-1a checksum; `PvPvERaidState` and `redact_pvpve_for_seat` protect covert state and prevent double extraction.

## Added QA Suites

1. `crates/ef-currency-wars/tests/g143_currency_wars_qa.rs` (3 tests)
2. `crates/ef-roguelike-core/tests/g143_roguelike_core_qa.rs` (3 tests)
3. `crates/ef-roguelike-pvpve/tests/g143_roguelike_pvpve_qa.rs` (3 tests)

## Verification

All commands ran offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-currency-wars -p ef-roguelike-core -p ef-roguelike-pvpve -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-currency-wars -p ef-roguelike-core -p ef-roguelike-pvpve --all-targets -- -D warnings`: PASS (0 warnings, `2.03s`)
- `cargo test -j 2 --offline --locked -p ef-currency-wars -p ef-roguelike-core -p ef-roguelike-pvpve --lib --tests`: PASS (`74/74`)
  - `ef-currency-wars`: `19/19` (lib 0, `currency_conversion_and_sink_bounds_tests` 2, `currency_wars` 9, `g140_currency_wars_audit_tests` 2, `g140_currency_wars_qa_tests` 3, `g143_currency_wars_qa` 3)
  - `ef-roguelike-core`: `27/27` (lib 0, `divergent_run` 7, `g140_roguelike_core_audit_tests` 5, `g140_roguelike_core_qa_tests` 5, `g141_roguelike_core_qa` 5, `g143_roguelike_core_qa` 3, `map_dag_and_relic_synergy_bounds_tests` 2)
  - `ef-roguelike-pvpve`: `28/28` (lib 0, `betrayal_extraction_and_loot_split_bounds_tests` 2, `extraction_satchel` 3, `g140_roguelike_pvpve_audit_tests` 3, `g140_roguelike_pvpve_qa_tests` 4, `g141_roguelike_pvpve_qa` 2, `g143_roguelike_pvpve_qa` 3, `pvpve_betrayal` 9, `raid_extraction_and_safety_tests` 2)
- `python3 scripts/check_wall.py`: PASS (`3826 file(s) scanned, 0 violations`)
- Clean-room scan: `CLEAN_ROOM_PASS: 4 files, 0 issues`
