# `bevy-gemcut-core` Parser, Facet Geometry, and Optical Score QA

Integration QA summary for `crates/bevy-gemcut-core/tests/g140_bevy_gemcut_core_qa_tests.rs`.

## Verified Invariants

- **GemCAD format round-trips and fail-closed parsing**: verifies `.asc`, binary `.gem`, and `.gcs` XML serialize/parse round-trips across `RoundBrilliant`, `Emerald`, and `Princess`, and rejects empty input, invalid headers, zero index gears, and truncated binaries.
- **Symmetry expansion, polyhedron geometry, and mesh export**: checks allowed index gears (`64`, `96`, `120`) and rejection of unsupported gears/non-dividing folds; validates finite positive `volume_mm3`, `is_watertight`, `is_bounded`, and unit normals on `build_gem_mesh`; verifies `.obj` and binary `.stl` export sizes (`84 + 50 * tri_count`).
- **Optical metrics, dispersion, and intaglio relief bounds**: checks `mineral_profiles()` coverage (`>= 12`), Snell critical-angle ordering (`Diamond < Quartz`), dispersion fire ordering, bounded unpolarized Fresnel reflectance (`[0.0, 1.0]`), deterministic CPU spectral raytracing (`Diamond` fire > `Quartz` fire) with finite merit score, and `evaluate_gemcad_intaglio_optics` mode ordering (`EssexDomeReverseIntaglio > FrontTableIntaglio`, capped at `OPTICS_SCORE_MAX_BPS`) plus structural wall-thickness enforcement.
