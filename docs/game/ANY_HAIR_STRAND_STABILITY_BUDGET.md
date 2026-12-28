# Any-Hair 120 Hz XPBD Cosserat Strand Stability & Budget

Module: `crates/bevy-any-hair/src/strand_stability_and_budget.rs`
Tests: `crates/bevy-any-hair/tests/strand_stability_and_budget_tests.rs`

Pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean guard module
bounding XPBD Cosserat hair solver stability, LOD budgets, compliance ranges,
and collision-capsule clearance enforcement.

## Constants & Bounds

| Parameter | Default | Bounds | Notes |
| --- | --- | --- | --- |
| `tick_hz` | `120` | exact `120` | Fixed tick step `COSERAT_STEP_US = 8_333 us` |
| `substeps_per_tick` | `4` | `1..=8` | 480 Hz default, up to 960 Hz effective |
| `compliance.*_bps` | see struct | `0..=10_000` | `stretch`, `bend`, `twist`, `tether`, `damping` |
| `max_stretch_ratio_bps` | `10_500` | `10_000..=11_500` | Prevents runaway rod elongation |
| `max_global_strands` | `4_096` | `<= 4_096` | Scene-wide Cosserat guide cap |
| `max_master_guides` | `592` | `<= 605` | Aligns with `guides::DEFAULT_MASTER_GUIDE_COUNT` / `MAX_MASTER_GUIDE_COUNT` |
| `max_segments_per_strand` | `16` | `2..=32` | Per-strand Cosserat segments |
| `max_particles_per_groom` | `20_000` | `<= 20_000` | `strands * (segments + 1)` hard cap |
| `min_capsule_clearance_um` | `2_000` | `500..=50_000` | 0.5 mm to 50 mm radial margin |
| `lod_thresholds` | `3 m / 10 m / 25 m` | `0 <= lod0 <= lod1 <= lod2 <= 200 m` | Monotonic camera-distance tiers |

## Deterministic Digest

`CosseratStrandBudgetConfig::digest()` serializes all fields in little-endian
order into a 48-byte buffer and reuses `crate::math::fnv1a_64` (zero new local
hash helpers).

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`STRAND_STABILITY_KANI_HARNESS_COUNT == 2`):

1. `verify_compliance_and_lod_budget_bounds`: proves all compliance/damping
   values stay in `0..=10_000` bps with complementary stiffness, every LOD tier
   respects strand/segment/substep/particle caps, tier budgets are monotone
   (`HeroLod0 >= MidLod1 >= FarLod2 >= Culled`), and distance classification
   matches threshold intervals.
2. `verify_capsule_clearance_and_step_budget_non_penetration`: proves
   `enforce_radial_clearance_um` enforces non-penetration
   (`signed_clearance_um >= clamped_min_clearance_um`), push magnitude matches
   deficit exactly, substep timing stays positive and within `COSERAT_STEP_US`,
   and stretch-ratio clamping stays in `10_000..=11_500` bps.
