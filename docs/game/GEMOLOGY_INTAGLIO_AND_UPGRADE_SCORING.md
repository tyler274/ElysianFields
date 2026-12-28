# Gemology Intaglio & Card Upgrade Scoring

Module: `crates/ef-gemology-catalog/src/intaglio_and_upgrade_scoring.rs`

Pure-integer, zero-float, zero-`unsafe`, `wasm32`-clean scoring and permanence
guards for GemCAD light-return and reverse-intaglio relief designs.

## Guarantees

1. **Bounded Relief & Light-Return Scoring**:
   - `light_return_bps` is strictly validated in `0..=10_000` bps.
   - `reverse_intaglio_depth_um` is strictly validated in `0..=2_500` um and
     mapped linearly onto `0..=10_000` bps (`relief_depth_to_bps_pure`).
   - `PavilionReverse` weights light return `65%` and relief `35%`;
     `TableSurface` weights light return `75%` and relief `25%`.
2. **Bounded Monotone Card Upgrade Power Bonus**:
   - `bounded_upgrade_power_bonus_pure` combines score (`0..=8`) and
     `QualityTier` base bonus (`0..=4`) strictly within `0..=12`
     (`MAX_CARD_UPGRADE_POWER_BONUS`).
3. **Learned-Design Permanence vs. Extraction Loss**:
   - `settle_extraction_preserving_designs_pure` forfeits only pending raid
     shards on death, betrayal, or disconnect while keeping
     `learned_design_mask` and `banked_shards` unchanged.
   - `verify_learned_design_permanence_pure` and
     `merge_learned_designs_append_only` fail closed on any deleted bit or ID.

## Formal Proof Harnesses

- `proof_intaglio_scoring_bounded_and_monotone` (zero escape primitives)
- `proof_extraction_loss_never_removes_learned_designs` (zero escape primitives)
