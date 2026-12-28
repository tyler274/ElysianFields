# G140.26 PMX/VRM Rigging, Garter-Strap, and Skindentation Manifest QA

Integration QA suite in `crates/ef-hoyo-import/tests/g140_hoyo_import_qa_tests.rs` exercising PMX mesh/bone/material limits, garter-strap and skindentation semantic extraction, and deterministic offline Bevy rig blueprint export (`#![forbid(unsafe_code)]`).

## Covered Flows

1. **PMX rigging and material-slot limits** (`pmx_rigging_and_material_slot_limits_fail_closed`): verifies vertex/index/triangle cap checks, out-of-range triangle index rejection, acyclic vs cyclic bone parent validation, `MAX_PMX_BONES` enforcement, and material/texture slot table bounds.
2. **Garter-strap and skindentation manifest extraction** (`garter_strap_and_skindentation_manifest_extraction_verified`): scans and inspects a synthetic offline PMX 2.0 fixture containing hosiery/garter/lace/skindentation materials, bone chains, rigid bodies, and 6-DOF spring joints, confirming non-zero `garter_strap_count`, `skindentation_zone_count`, `jiggle_group_count`, `spring_chain_count`, and `collider_proxy_count`.
3. **Deterministic export without copying raw binaries** (`bevy_blueprint_export_is_deterministic_and_excludes_raw_pmx`): runs `export_bevy_blueprint` twice with `Handedness::BevyRh` and asserts identical `source_sha256`, `blueprint_sha256`, and `extraction_sha256` digests, manifest checksum presence, and zero copied `.pmx` files in the output directory.
