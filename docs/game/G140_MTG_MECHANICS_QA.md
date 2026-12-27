# G140 QA Report: `ef-mtg-mechanics`

## Scope
Added offline QA integration tests in `crates/ef-mtg-mechanics/tests/g140_mtg_mechanics_qa_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII) covering mechanic resolution bounds, error-path state atomicity, and deterministic ordering without modifying `src/` or `Cargo.toml`/`Cargo.lock`.

## Test Coverage
1. `planeswalker_battle_and_saga_bounds_overflow_and_order`
   - Planeswalker `NotController`, `InvalidAbilityIndex`, `LoyaltyOverflow` (`u32::MAX + 1`), and `i32::MIN` (`unsigned_abs() == 2_147_483_648`) success and shortfall paths leave state consistent on error.
   - Planeswalker `u32::MAX` damage saturation and `check_planeswalker_sba` filtering.
   - Battle zero-damage no-op, `u32::MAX` saturation, and input-order preservation in `check_battle_sba`.
   - Saga empty-chapter handling (`max_chapter() == 0`), zero-lore no-op, unsorted chapter list triggering in ascending order, `u32::MAX` saturation, no re-trigger past final chapter, and `saga_chapter_step_pure` saturation check.
2. `legend_rule_attachments_dfc_and_cr613_deterministic_ordering`
   - `detect_legend_rule_violations` permutation-invariant `(controller, name)` ordering.
   - `EmptyLegendRuleViolation`, `LegendGroupEmpty`, duplicate binned ID (`LegendDuplicateObjectId`), and kept-in-binned (`LegendResolutionMismatch`) fail-closed audits, plus `legend_group_survivor_count(u16::MAX, 0)`.
   - `validate_equip_activation` rejection paths (`NotEquipment`, `NotController`, `MissingEquipCost`), `detach_on_host_departure` selectivity, and unattached Aura/Equipment/Fortification SBA outcomes.
   - `apply_dfc_flips_pure` normalization for `start_face > 1` and `u8::MAX` flips, plus `DoubleFacedCardState::active_def_id`.
   - `Cr613Layer` bounds (`from_u8`, `clamped_from_u8`, `normalize_cr613_sublayer`, `validate_cr613_layer_and_sublayer`) and permutation-invariant `sort_cr613_stamps` / `verify_cr613_monotonic`.
3. `alt_costs_error_paths_atomicity_and_suite_determinism`
   - `InvalidAltCostKind` rejections across Kicker, Flashback, Escape, and Foretell leave `ManaPool` untouched.
   - Zero-exile Escape ignores duplicate self IDs; wrong-zone rejections for Escape, Foretell, and Adventure.
   - Foretell blocks `current_turn < foretold_turn` as well as same-turn casting.
   - Adventure mana/zone failures do not mutate `on_adventure`.
   - Repeated `run_mechanics_parity_suite()` determinism and `MechanicError` serde JSON round-trip.

## Observations
- No bugs requiring `src/` changes were found.
- Resolved: `cast_with_escape` now deduplicates non-self `ObjectId` entries in
  first-seen order via `BTreeSet` so repeated graveyard IDs cannot satisfy an
  Escape exile cost twice. See `docs/game/G140_MTG_MECHANICS_ESCAPE_DEDUP_FIX.md`.
