# G140 HSR Character Materials QA

Integration QA suite `crates/ef-hsr-character-materials/tests/g140_hsr_character_materials_qa_tests.rs`
validates three contracts strictly through the public API of `ef-hsr-character-materials`
(`#![forbid(unsafe_code)]`, pure ASCII):

1. **Benchmark preset validation and roughness/metallic bounds**:
   Validates all 15 `BenchmarkCharacterId` presets and all `calibration_variants()`, checks
   `find_preset_by_slug` hit/miss behavior, and confirms contrast-layer `roughness`, `metallic`,
   `sheen_weight`, and `base_color_linear` values stay finite inside `[0.0, 1.0]`.
2. **Reference garment PBR, garter skindentation, clear-vinyl, and hardware bounds**:
   Validates all 4 `ReferenceGarmentVariant` presets, checks clamping helpers, monotonic
   grazing opacity in `evaluate_denier_opacity_bps`, inverted denier normalization, disabled
   garter zeroing, and `ClearVinylStrap` dielectric invariants (`ior_milli >= 1_450`,
   `transmission_bps >= 5_000`, `metallic_bps == 0`).
3. **Tag binding, garter/jiggle rig instantiation, and serialization determinism**:
   Verifies `bind_material_tags` routing across `HosieryStockings`, `GarterStrap`, and
   `AbyssalVoid`, confirms `build_garter_strap_rig` and `build_jiggle_chain` produce non-empty
   geometry/nodes for every preset, and verifies byte-identical repeat JSON serialization
   (note: this crate does not export a separate hash digest function).
