# Deck Upgrade Advisor: Mana Curve & Gem Upgrade Bounds

Bounded pure-integer pip-to-source ratio checks, deterministic Commander mana-curve
gap auditing, and lapidary gem-upgrade priority ranking in
`crates/ef-deck-upgrade-advisor/src/mana_curve_and_gem_upgrade_bounds.rs`.

## Components

- **Pip-to-source ratio (`pip_to_source_ratio_bps_pure`, `audit_pip_to_source_ratios`)**:
  Reuses `ColorPipDemand` and `ADVISOR_BPS_SCALE` (`10_000`). Uses overflow-safe `u128`
  math with safe zero-demand (`10_000 bps`) and zero-source (`0 bps`) floors.
- **Mana-curve buckets & gaps (`curve_bucket_index_pure`, `bucket_mana_values`, `score_curve_health_bps_pure`, `evaluate_mana_curve_gaps`)**:
  Maps mana values into 8 deterministic buckets (`0..=7+`), tracks deficits/surpluses
  against `DEFAULT_COMMANDER_CURVE_TARGETS`, enforces `MAX_CURVE_CARD_COUNT = 100`,
  and computes a `0..=10_000` bps curve health score plus FNV-1a digest (`Fnv1a64`).
- **Lapidary gem-upgrade priority (`gem_upgrade_priority_bps_pure`, `rank_gem_upgrade_priorities`)**:
  Reuses `GemCutTier` and `IntaglioVariant`. Scores remaining optical/intaglio headroom
  blended with role weight and commander boost, strictly bounded in `0..=10_000` bps.
  Omits fully maxed slots (`PeakOptical` + `EssexCrystal`) and breaks ties by `slot_id`.

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_pip_ratio_and_curve_health_bounded`
- `proof_gem_upgrade_priority_bounded_and_peak_zero`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p ef-deck-upgrade-advisor -- --check`
- `cargo clippy -p ef-deck-upgrade-advisor --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-deck-upgrade-advisor --offline --locked -j 2`
- `cargo test -p ef-deck-upgrade-advisor --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
