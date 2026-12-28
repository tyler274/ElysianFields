# Stage3D PMX Physics Showcase (G100.2 / DAB-1867)

Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean integration wiring PMX summon rigs,
120 Hz shoulder-drape hair contact, AVBD cloth, garter-strap skindentation, soft-tissue
jiggle chains, two-way wet-cloth coupling, and modular WESL hosiery/abyssal shader
descriptors into `crates/ef-stage3d-theater-player/`.

## Wired Workspace Crates

- `ef-hoyo-model-catalog`: pure-Rust PMX 2.0/2.1 binary parser, semantic tagger, and
  `BevyRigBlueprint` builder.
- `ef-vrm-summon-rig-bridge`: `pmx_blueprint_to_summon_rig` helper stripping and 120 Hz
  `HairContactSolver` shoulder-drape collision solver.
- `ef-hsr-character-materials`: all 15 validated character calibration presets (including
  Kafka, Firefly, The Herta, Bronya, Escoffier, Skirk, and Remielle).
- `avian-avbd-cloth`: `AvbdClothMesh`, `OgcSolver` penetration-free projection,
  `GarterStrapRig`, `SkindentationContactBuffer`, and `SoftTissueJiggleChain`.
- `avian-fluid-sim`: `WetClothConfig`, `WetClothCoupler`, `WetClothState`, and
  `ClothWetnessBuffer` strictly clamped to `[0.0, 1.0]`.
- `bevy-wesl-hosiery`: `HosieryMaterialExtension`, `AbyssalVoidMaterialExtension`, and
  deterministic CPU reference evaluators for skindentation, wetness darkening, and
  multi-layer parallax starry-void sampling.

## Deterministic Showcase Cast

`spawn_stage3d_showcase_cast` spawns actors using `Stage3dShowcaseCastMember`:

| Actor ID | Display Name | Calibration Focus |
| --- | --- | --- |
| `aeon_aha` | Aeon Aha | Canonical frame narrator preserving Commercial UUID `00613a3b-6460-4b4c-81df-13b06418310e` |
| `kafka` | Kafka | 15-20D sheer hosiery, taut-bridge diagonal garters, skindentation pressure |
| `firefly` | Firefly | 20-30D matte silk knit and ribbon secondary motion |
| `the_herta` | The Herta | 15-20D sheer knit, scalloped lace cuff, cuff band |
| `bronya` | Bronya | 60-80D opaque Belobog microfiber with snow-melt wet-cloth coupling |
| `escoffier` | Escoffier | Articulated garter belt, lace cuff skindentation, thigh/bust jiggle |
| `skirk` | Skirk | 7-layer parallax starry-void abyssal limbs and rift-edge emission |
| `remielle` | Remielle | Two-zone scalloped floral lace, sheer tulle sleeve, elastic and diagonal garters |

## Fixed 120 Hz Schedule

`Stage3dPhysicsShowcasePlugin` configures ordered `FixedUpdate` system sets:

1. `Stage3dPhysicsSystemSet::StepHairContact`
2. `Stage3dPhysicsSystemSet::StepClothAndJiggle`
3. `Stage3dPhysicsSystemSet::CoupleWetCloth`
4. `Stage3dPhysicsSystemSet::UpdateTelemetry`

Every step advances `Stage3dPmxActorBinding::step_fixed` and refreshes per-actor
`Stage3dActorTelemetry` plus the aggregate `Stage3dShowcaseTelemetrySummary` resource.
Pass `Stage3dPhysicsShowcasePlugin::with_wesl_assets()` when shader asset compilation via
`BevyWeslHosieryPlugin` should also run at startup.

## Offline Verification & Invariants

- Strictly offline-by-default; live `.pmx` files are never copied or committed to git.
- `live_offline_mirror_loads_real_pmx_showcase_actors_when_present` loads real mirrored
  models from `/home/luluco/code/hoyoverse-model-mirror/` when available and skips
  gracefully otherwise.
- Strict Spoiler Firewall: early-volume text checks reject forbidden future-book names
  across actor identifiers, display names, and documentation.
- Commercial narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e` is preserved
  across every actor telemetry record.

Verification commands (with RAM guard `CARGO_BUILD_JOBS=2` and `-j 2`):

```sh
nix develop /home/luluco/code/hsr_by_brando -c env CARGO_BUILD_JOBS=2 cargo fmt -p ef-stage3d-theater-player -- --check
nix develop /home/luluco/code/hsr_by_brando -c env CARGO_BUILD_JOBS=2 cargo clippy --offline -j 2 -p ef-stage3d-theater-player --features bevy-plugin --all-targets -- -D warnings
nix develop /home/luluco/code/hsr_by_brando -c env CARGO_BUILD_JOBS=2 cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-stage3d-theater-player --features bevy-plugin
nix develop /home/luluco/code/hsr_by_brando -c env CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p ef-stage3d-theater-player --features bevy-plugin
```
