# G140 Bevy Any-Hair QA

Integration QA report for `crates/bevy-any-hair`, implemented in
`crates/bevy-any-hair/tests/g140_bevy_any_hair_qa_tests.rs`.

## Scope

1. **Cosserat compliance, substeps, stretch, and particle budget bounds**:
   - Exercises `clamp_compliance_bps`, complementary `effective_stiffness_bps`,
     `clamp_substeps`, `substep_dt_us`, `clamp_stretch_ratio_bps`,
     `clamp_clearance_um`, `compute_particle_count`, and
     `cap_strands_for_particle_budget`.
   - Verifies fail-closed `CosseratStrandBudgetConfig::validate()` errors,
     always-valid `sanitized()`, and deterministic `digest()`.
2. **LOD distance classification and capsule clearance non-penetration**:
   - Verifies monotonic `HeroLod0 -> MidLod1 -> FarLod2 -> Culled`
     classification, non-increasing LOD particle totals bounded by
     `MAX_PARTICLES_PER_GROOM`, exact `isqrt_u128`, and non-penetrating
     `enforce_radial_clearance_um` / `evaluate_capsule_clearance_3d_um`.
3. **Guide generation bounds and end-to-end groom export**:
   - Confirms `generate_guides_and_children` rejects master guide counts outside
     `MIN_MASTER_GUIDE_COUNT..=MAX_MASTER_GUIDE_COUNT`.
   - Runs `build_hair_groom` end to end with a compact 64x64 atlas, confirming
     monotonic `Lod0 >= Lod1 >= Lod2` card triangle counts, bounded finite UVs
     and XPBD weights, pure-ASCII OBJ export, and deterministic JSON manifests.
