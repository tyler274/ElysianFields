# G140.513 `ef-roguelike-pvpve` Audit Report

- **Branch**: `feat/g140-roguelike-pvpve-audit` (base `b47a6245` / `feat/g63-unified-desktop-web`)
- **Crate**: `crates/ef-roguelike-pvpve` (`#![forbid(unsafe_code)]`, 8 source modules)
- **Scope**: `crates/ef-roguelike-pvpve/src/`, `crates/ef-roguelike-pvpve/tests/g140_roguelike_pvpve_audit_tests.rs`, `docs/game/G140_ROGUELIKE_PVPVE_AUDIT.md`

## Findings & Fixes

1. **Syndicate ID saturation/collision at `u8::MAX`** (`src/state.rs`)
   - `handle_accept_syndicate` previously incremented `next_syndicate_id` via `saturating_add(1)`, allowing unrelated new syndicates to collide on ID `255` once `next_syndicate_id` reached `u8::MAX` (merging friendly-fire immunity and pooled extraction stashes).
   - Updated allocation to start from `next_syndicate_id.max(1)`, skip any ID already in use across `self.seats`, wrap `255 -> 1`, and fail closed with `PvPvEError::SyndicateFull` if all IDs `1..=255` are occupied.
2. **Duplicate extraction overwriting winning seats** (`src/state.rs`)
   - `handle_extraction` did not check whether `self.extraction_winners.is_some()`, allowing a second overt raccoon or syndicate to overwrite an already-recorded extraction victory.
   - Added an early `InvalidTransition` rejection once `extraction_winners` is populated.
3. **Unvalidated `curio_id` and unbounded JSON decoding** (`src/state.rs`, `src/extraction.rs`, `src/lib.rs`)
   - `handle_slip_curio` now rejects empty/whitespace-only, `> 128`-byte, or control-character `curio_id` values with `PvPvEError::InvalidTransition`.
   - Added `MAX_PVPVE_SNAPSHOT_BYTES = 1024 * 1024` and `MAX_EXTRACTION_PROFILE_JSON_BYTES = 1024 * 1024` (re-exported from `lib.rs`) to reject oversized JSON strings in `PvPvERaidState::from_snapshot_json` and `ExtractionVaultProfileV1::from_json` before `serde_json::from_str` allocates.
   - Added `player_id` length (`<= 128` bytes) and control-character checks in `ExtractionVaultProfileV1::validate_fields`.
4. **Regression tests added** (`tests/g140_roguelike_pvpve_audit_tests.rs`)
   - `syndicate_id_allocation_skips_in_use_id_at_u8_max`: confirms new syndicate skips occupied ID `255` and preserves PvP targeting between distinct syndicates.
   - `second_extraction_cannot_overwrite_winning_seat`: confirms a second extraction fails closed without altering `extraction_winners`.
   - `slip_curio_and_json_loaders_reject_malformed_and_oversized_inputs`: verifies rejection of empty, whitespace, control-char, and oversized `curio_id` values plus oversized raid snapshot and profile JSON inputs.

## Checked & Clean

- `#![forbid(unsafe_code)]` present in `src/lib.rs`; zero `unsafe`, zero `HashMap`/`HashSet`, zero `std::fs`, zero production `.unwrap()`/`.expect()`/`panic!`, and 100% pure ASCII across all 8 `src/*.rs` modules.
- All 4 zero-escape `#[cfg(kani)]` harnesses intact (`betrayal_extraction_and_loot_split_bounds.rs` and `raid_extraction_and_safety.rs`; zero proof assumption escapes).
- `split_loot_exact_conserved` uses `u128` division and remainder distribution guaranteeing exact sum conservation with zero overflow.
- `redact_pvpve_for_seat` keeps exact `suspicion`, `stolen_gold`, and `contraband_curios` strictly hidden from other seats and filters `own_planted_curios` to `viewer`.
- Zero `Cargo.toml`/`Cargo.lock` edits, zero spoiler tokens, zero `/home/` or `/tmp/` literal paths, zero AI attribution.

## Offline Verification Gates

- `cargo fmt -p ef-roguelike-pvpve -- --check`: PASS
- `cargo clippy -j 2 -p ef-roguelike-pvpve --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 -p ef-roguelike-pvpve --lib --tests --offline --locked`: PASS (`23/23`: `0` unit, `2` `betrayal_extraction_and_loot_split_bounds_tests`, `3` `extraction_satchel`, `3` `g140_roguelike_pvpve_audit_tests`, `4` `g140_roguelike_pvpve_qa_tests`, `9` `pvpve_betrayal`, `2` `raid_extraction_and_safety_tests`)
- `python3 scripts/check_wall.py`: PASS (`3457` file(s) scanned, `0` violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`, `Direct External Deps=0`, `Merge Candidates=0`)
