# G141.51 Meta-Progression & Roguelike PvPvE QA

Crates:
- `crates/ef-meta-progression` (`tests/g141_meta_progression_qa.rs`)
- `crates/ef-roguelike-pvpve` (`tests/g141_roguelike_pvpve_qa.rs`)

## Verified Invariants

### `ef-meta-progression`
1. **XP curve & overflow bounds (`xp_level_and_unlock_tier_bounds.rs`)**:
   - `clamp_max_progression_level_pure` bounds to `[1, 200]`; `cumulative_xp_for_level_pure` is strictly monotonic across `1..=200` and matches `level_for_xp_pure` at every exact boundary and `req - 1`.
   - `checked_add_xp_pure` rejects `u64` overflow and cap excess; `award_xp_bounded_pure` clamps single awards to `MAX_SINGLE_XP_AWARD` (`1_000_000`) and saturates totals at `u64::MAX`.
   - `claim_unlock_tier_idempotent_pure` rejects out-of-range tier indices and unmet levels, and is idempotent on repeat claims.
2. **Ascension & versioned save persistence (`save.rs`, `ascension.rs`)**:
   - `AscensionModifiers::try_for_level` rejects `> MAX_ASCENSION`; `unlock_next_ascension` clamps at `MAX_ASCENSION`.
   - `encode_meta_save` / `decode_and_verify_meta_save` round-trip identically and fail closed on digest tampering (`SaveDigestMismatch`) and unsupported versions (`UnsupportedSchemaVersion`).
   - `migrate_envelope_v1_to_v2` preserves player ID, shards, Ascension, cosmetics, and wildcards.
   - `evaluate_meta_progression_showcase` is deterministic and round-trip verified.

### `ef-roguelike-pvpve`
1. **Betrayal window FSM, timer conservation & loot split (`betrayal_extraction_and_loot_split_bounds.rs`)**:
   - `clamp_extraction_timer_secs` clamps to `[15, 300]`; `tick_extraction_timer_pure` conserves `remaining + elapsed` even on `u32::MAX` ticks.
   - `BetrayalExtractionState` blocks betrayal/extraction in `LockedCoOp`, rejects out-of-bounds and duplicate betrayal seats, auto-resolves at `0`, and produces deterministic FNV-1a digests.
   - `split_loot_exact_conserved` rejects zero weights and conserves `sum(shares) == total_loot` across odd and `u64::MAX` totals using `u128` intermediates.
2. **4-seat raid settlement & starter/design immunity (`raid_extraction_and_safety.rs`)**:
   - `try_with_learned_design` rejects `slot >= 64`; `settle_four_seat_raid` rejects duplicate and out-of-range seats.
   - `Extracted` banks pending materials; `Eliminated` and `Betrayed` forfeit only pending materials. `starters_lost == 0`, `learned_designs_lost == 0`, all `pending_raid_materials == 0`, and settlement digests are deterministic.

## Verification Results

- `cargo fmt -p ef-meta-progression -p ef-roguelike-pvpve -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-meta-progression -p ef-roguelike-pvpve --all-targets -- -D warnings`: PASS (0 warnings, 1.49s)
- `cargo test -j 2 --offline --locked -p ef-meta-progression -p ef-roguelike-pvpve --lib --tests`: PASS (50/50: `ef-meta-progression` 25/25, `ef-roguelike-pvpve` 25/25)
- `python3 scripts/check_wall.py`: PASS (3567 file(s) scanned, 0 violations)
