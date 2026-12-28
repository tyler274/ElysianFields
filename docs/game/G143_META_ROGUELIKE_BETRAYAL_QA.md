# G143.42 Meta Progression, Roguelike Run, and PvPvE Betrayal QA

## Scope
Wave `G143.42` audits starter/learned-design retention and progression bounds,
roguelike run state transitions and caps, and PvPvE betrayal economy/escrow
invariants across `ef-meta-progression`, `ef-roguelike-run-engine`, and
`ef-pvpve-betrayal-engine` with zero `Cargo.toml` / `Cargo.lock` edits.

## Added Tests
- `crates/ef-meta-progression/tests/g143_meta_progression_qa.rs` (2 tests)
  - Verifies pure-ASCII cosmetic catalog entries, missing/locked/unaffordable
    rejections, bounded deterministic ladder updates, `expected_win_bps`
    symmetry, `RankTier::tier_and_division_for_mmr(MIN_MMR)` mapping, and
    clamped monotonic Ascension modifiers (`enemy_hp_pct`,
    `elite_frequency_pct`, `shop_cost_pct`, `curio_curse_risk`).
- `crates/ef-roguelike-run-engine/tests/g143_roguelike_run_qa.rs` (2 tests)
  - Verifies `next_raid_phase_pure` transitions, `can_add_loot_slot_pure` caps,
    `settle_raid_pure` bank preservation on elimination, deterministic daily
    seed derivation, valid DAG maps, and deterministic pure-ASCII run reports.
- `crates/ef-pvpve-betrayal-engine/tests/g143_pvpve_betrayal_qa.rs` (2 tests)
  - Verifies `BetrayalPlan::new` heist percentage bounds (`MIN_LOOT_HEIST_PCT..=MAX_LOOT_HEIST_PCT`)
    and cue preservation, plus deterministic economy conservation across all
    three `simulate_pvpve_raccoon_betrayal` terminal branches.

## Notes
- No blocking defects uncovered in audited paths.
- `BetrayalPlan::new` only validates `loot_heist_pct` in `35..=60` and stores
  `aha_announcement_cue` verbatim (`RaidError` has no empty-cue variant);
  whitespace/empty secret token rejection is enforced in `arm_betrayal_plan`.

## Verification
Offline verification (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`, `nix develop --offline . --no-write-lock-file`):
- `cargo fmt -p ef-meta-progression -p ef-roguelike-run-engine -p ef-pvpve-betrayal-engine -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-meta-progression -p ef-roguelike-run-engine -p ef-pvpve-betrayal-engine --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-meta-progression -p ef-roguelike-run-engine -p ef-pvpve-betrayal-engine --lib --tests`: PASS (`85/85`)
  - `ef-meta-progression`: `27/27` (`lib`: 14, `g140_meta_progression_audit_tests`: 3, `g140_meta_progression_qa_tests`: 3, `g141_meta_progression_qa`: 2, `g143_meta_progression_qa`: 2, `xp_level_and_unlock_tier_bounds_tests`: 3)
  - `ef-pvpve-betrayal-engine`: `31/31` (`lib`: 0, `betrayal_engine`: 19, `betrayal_escrow_safety_tests`: 3, `extraction_bench_e2e`: 1, `g140_pvpve_betrayal_engine_audit_tests`: 3, `g140_pvpve_betrayal_engine_qa_tests`: 3, `g143_pvpve_betrayal_qa`: 2)
  - `ef-roguelike-run-engine`: `27/27` (`lib`: 16, `extraction_raid_and_loot_loop_tests`: 3, `g140_roguelike_run_engine_audit_tests`: 3, `g140_roguelike_run_engine_qa_tests`: 3, `g143_roguelike_run_qa`: 2)
- `python3 scripts/check_wall.py`: PASS (`3796 file(s) scanned, 0 violations`)
- Clean-room scan across the 4 new files: `CLEAN-ROOM OK: 4 files` (pure ASCII, zero forbidden paths/tokens/test prefixes).
