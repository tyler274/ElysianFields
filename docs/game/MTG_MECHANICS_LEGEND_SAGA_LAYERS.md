# MTG Mechanics: Legend, Saga, DFC, and CR 613 Layer Guards

Module: `crates/ef-mtg-mechanics/src/legend_saga_dfc_layer_guards.rs`
Tests: `crates/ef-mtg-mechanics/tests/legend_saga_dfc_layer_guards_tests.rs`

Pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean guard module
enforcing four core MTG structural invariants atop `ef_mtg_mechanics` and
`ef_mtg_rules`.

## Guarded Invariants

1. **Legend Rule Choice Uniqueness (`CR 704.5j`)**:
   - `legend_group_survivor_count(group_size, keep_index)` guarantees exactly
     `1` survivor and `group_size - 1` binned duplicates when
     `group_size > 0 && keep_index < group_size`.
   - `audit_legend_resolution_uniqueness` rejects duplicate `ObjectId`s,
     controller/name mismatches, kept-in-graveyard errors, and invalid totals.
   - `resolve_all_legend_violations_unique` wraps
     `detect_legend_rule_violations` + `resolve_legend_rule_choice` with fail-closed
     missing-choice handling.
2. **Saga Chapter Progression & Sacrifice Signaling (`CR 714`, `CR 704.5s`)**:
   - `saga_chapter_step_pure` advances lore with saturating addition, counts
     newly crossed chapters inside `1..=final_chapter`, holds sacrifice while
     `source_on_stack == true`, and signals sacrifice once cleared.
   - `evaluate_saga_guard` reads directly from `SagaState`.
3. **DFC Flip Identity Integrity (`CR 712`)**:
   - `toggle_face_u8` and `apply_dfc_flips_pure` enforce strict modulo-2
     front/back alternation with immutable permanent `object_id`.
   - `flip_tdfc_preserving_identity` wraps `transform_dfc` (preserving modal
     DFC rejection) and emits `DfcFlipAudit`.
4. **Monotonic CR 613 Layer Ordering (`1..=7`)**:
   - `Cr613Layer` covers Layers `1..=7` (`Copy`, `Control`, `Text`, `Type`,
     `Color`, `Abilities`, `PowerToughness`) with Layer `7` sublayers `1..=4`
     (`7a..7d`) only.
   - `sort_cr613_stamps` and `verify_cr613_monotonic` enforce deterministic
     `(layer, sublayer, dependency_depth, timestamp)` ordering.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`LEGEND_SAGA_DFC_LAYER_KANI_HARNESS_COUNT == 2`):

1. `verify_legend_uniqueness_and_saga_progression`
2. `verify_dfc_flip_identity_and_cr613_layer_order`
