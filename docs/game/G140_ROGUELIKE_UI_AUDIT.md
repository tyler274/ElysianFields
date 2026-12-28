# G140 Audit Report: `ef-roguelike-ui`

## Scope

- Crate: `crates/ef-roguelike-ui`
- Branch: `feat/g140-roguelike-ui-audit`
- Source files inspected in full:
  - `crates/ef-roguelike-ui/src/lib.rs`
  - `crates/ef-roguelike-ui/src/models.rs`
  - `crates/ef-roguelike-ui/src/plugin.rs`
  - `crates/ef-roguelike-ui/src/relic_slot_and_choice_bounds.rs`
- Added regression test:
  - `crates/ef-roguelike-ui/tests/g140_roguelike_ui_audit_tests.rs`

## Baseline Posture

- Crate root enforces `#![forbid(unsafe_code)]`.
- Zero floating-point math, zero `unsafe` blocks, zero production `unwrap`/`expect`/`panic!`, and pure ASCII across all `src/*.rs`.
- Existing formal verification harnesses in `relic_slot_and_choice_bounds.rs` (`ROGUELIKE_UI_BOUNDS_KANI_HARNESS_COUNT == 2`) remain intact and escape-free.
- `plugin.rs` derives HUD view models from authoritative resources using `viewer_seat` and updates AccessKit nodes only when `ui_state.is_changed()`.

## Findings and Remediations

1. **HIGH - Cross-seat covert fog-of-war defense-in-depth (`models.rs`, `TrashyRaccoonHudModel::from_redacted_with_extraction`)**
   - `from_redacted_view` accepted arbitrary `RedactedPvPvEView` inputs without re-verifying that no opponent seat (`player.0 != viewer_seat`) carried `RedactedAllegianceView::SelfCovertRaccoon`. A tampered or misconstructed snapshot could leak another seat's covert role, exact suspicion, stolen gold, and contraband curios into both `seats` and AccessKit node descriptions.
   - **Fix**: Downgrade any non-self `SelfCovertRaccoon` entry to `SeatDisplayRole::LoyalistOrUnproven { suspicion_tier }`. Added regression test `tampered_cross_seat_covert_view_is_downgraded_and_never_leaks`.

2. **MEDIUM - Unchecked contraband curio multiplier (`models.rs`, `compute_extraction_progress`)**
   - `u32::try_from(contraband_curios.len()).unwrap_or(0) * 10` wrapped down to `0` if length exceeded `u32::MAX` and used unchecked `* 10` (debug panic / release wrap).
   - **Fix**: Compute `u32::try_from(contraband_curios.len()).unwrap_or(u32::MAX).saturating_mul(10)` before `stolen_gold.saturating_add(...)`. Added regression test `self_covert_view_remains_intact_and_extraction_progress_saturates_without_overflow`.

3. **MEDIUM - Raw `+= 1` counter increments (`models.rs`)**
   - Replaced raw `+= 1` updates with `saturating_add(1)` in `PlaneMapViewModel::from_run` (`vote_counts` and `total_votes_cast`), `DivergentHudModel::from_run` (`dormant_equation_count`, `active_equation_count`, `expanded_equation_count`), and `StarMergeBadge::evaluate` (`owned_one_stars`, `owned_two_stars`).

## Informational Observations (Unchanged)

- `RelicSlotState::equip_one` (`relic_slot_and_choice_bounds.rs`) returns `RelicSlotsFull { equipped: self.equipped.saturating_add(1), max_slots: cap }` when full; existing test `relic_slot_capacity_and_choice_index_bounds_hold` asserts `equipped: 3` for `max_slots: 2`, so this contract was preserved.
- `StarMergeBadge::evaluate` returns `PairOwned` only for `owned_one_stars == 2` and `SingleOwned` only for `owned_one_stars == 1`; if three or more `1*` copies coexist without merging, it returns `StarMergeBadge::None`. Preserved as-is to avoid unrequested behavior drift.
- `compute_extraction_progress` yields `percent_complete = 100` when `extraction_stash_target == 0` under `PvPvEBetrayalEnabled`. Preserved intentionally.

## Verification

Offline gates executed inside `nix develop`:
- `cargo fmt -p ef-roguelike-ui -- --check`
- `cargo clippy -j 2 -p ef-roguelike-ui --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-roguelike-ui --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room and pure-ASCII scan across all scoped source, test, and doc files.
