# G140.177 Roguelike PvPvE QA (`ef-roguelike-pvpve`)

Status: PASS
Crate: `crates/ef-roguelike-pvpve`
Test File: `crates/ef-roguelike-pvpve/tests/g140_roguelike_pvpve_qa_tests.rs`

## Scope Verified

- **Betrayal/extraction FSM and timer conservation**: Verifies `clamp_extraction_timer_secs` boundaries (`0`, `MIN-1`, `DEFAULT`, `MAX+1`, `u32::MAX`), `tick_extraction_timer_pure` exact conservation (`dt = u32::MAX`), every illegal phase guard (`LockedCoOp`, `BetrayalOpen`, `ExtractionActive`, `Resolved`), `BetrayalWindowPhase` `snake_case` serde round-trips, `BetrayalExtractionState` JSON round-trip and digest sensitivity, and pure-ASCII `BetrayalWindowError` messages.
- **Exact loot splitting**: Verifies `split_loot_exact_conserved` across zero loot, odd remainders, zero-weighted seats, and `u64::MAX` totals with `u32::MAX` weights, confirming exact `u128` conservation and deterministic repeatability.
- **4-seat raid settlement and starter/design immunity**: Verifies `RAID_SAFETY_KANI_HARNESS_COUNT == 2`, out-of-range unchecked `with_learned_design(64)` no-op, `u64::MAX` saturation immunity, out-of-order distinct seats `[3, 1, 0, 2]`, `RaidSeatOutcome` `snake_case` serde round-trips, `FourSeatRaidSettlementReport` JSON round-trip, and pure-ASCII `RaidSafetyError` strings.
- **Extraction vault profile persistence**: Verifies `ExtractionVaultProfileV1` rejects whitespace `player_id`, round-trips compact and pretty pure-ASCII JSON, and rejects `UnsupportedSchema` and `ChecksumMismatch` on tampered payloads.
- **Ante opt-in note**: Unanimous Ante opt-in consensus gating lives in sibling crates (`ef-pvpve-betrayal-engine`, `ef-multiplayer-pod-server`, `ef-mtg-deckbuilder`, and `ef-commander-dedicated-server`) rather than `ef-roguelike-pvpve`.

## Verification Gates

Run offline via `nix develop /home/luluco/code/hsr_by_brando -c` with `CARGO_BUILD_JOBS=2`:

- `cargo fmt -p ef-roguelike-pvpve -- --check`
- `cargo clippy -j 2 -p ef-roguelike-pvpve --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-roguelike-pvpve --offline --locked`
- `cargo test -j 2 -p ef-roguelike-pvpve --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Pure-ASCII and clean-room scan on the two owned files.
