# Any-Hair PMX Physics Bridge

Pure-Rust, offline-deterministic bridge connecting `bevy-any-hair` grooms to
`ef-vrm-summon-rig-bridge`'s 120 Hz shoulder-drape hair-contact solver,
`avian-avbd-cloth`-compatible constraint descriptors, and `ef-hoyo-import`'s
CLI and stdio JSON-RPC 2.0 MCP server.

## Data Flow

```text
  PMX BevyRigBlueprint (optional)
            |
            v  pmx_blueprint_to_scalp_and_flow()
  ScalpProxy + HairFlowField + HairlineMask + GuideConfig
            |
            v  bevy_any_hair::build_hair_groom()
       AnyHairGroom (580..=605 master guides, child clumps, LOD 0/1/2 cards, atlas)
         /                                   \
        v                                     v
  HairGroomPhysicsBinding::from_groom()     ef-hoyo-import groom-hair / hoyo_groom_hair
    - HairStrandSpec chains (120 Hz)          - Deterministic ASCII Wavefront .obj
    - Front/rear HairSkinSample levers        - Deterministic JSON GroomManifest
    - AvbdHairConstraintSet (serde parity)    - SHA-256 digests in GroomHairReport
    - Bounded SpringBoneChain export
```

## Module Map

- `crates/ef-vrm-summon-rig-bridge/src/any_hair_bridge.rs`
  - `HairGroomBridgeConfig`: tunable guide chain limits, joint indices, model-space
    head origin offset (`[0.0, 1.507, 0.005]`), skull/neck/shoulder clearance radii,
    and AVBD stiffness coefficients.
  - `HairGroomPhysicsBinding`: converts an `AnyHairGroom` into:
    - Parent-first articulated `HairStrandSpec` chains for `HairContactSolver`.
    - Matching `front_samples` (chest-drape) and `rear_samples` (back-cascade).
    - `AvbdHairConstraintSet` containing rest vertices, per-vertex binding metadata,
      positional pins, distance constraints, three-vertex bending constraints, and
      unique non-zero tie group IDs.
    - `simulate_sway_120hz(...)`: deterministic fixed-120 Hz head-sway verification
      producing `HairSwaySimulationReport`.
    - `to_spring_bone_chains(max_chains)`: validated `SpringBoneChain` export obeying
      `MAX_SPRING_BONE_CHAIN_NODES` and `MAX_TOTAL_SPRING_BONE_NODES`.
  - `pmx_blueprint_to_scalp_and_flow(blueprint, unit_scale_to_meters)`: maps
    `SemanticTag::HairChain` bones (or hair submesh vertices as fallback) into a
    fitted `ScalpProxy`, `HairFlowField` (bangs, temple pockets, parting line, crown
    whorl, and single/twin ponytail gather collars), `HairlineMask`, and validated
    `GuideConfig`.
- `crates/ef-hoyo-import/src/lib.rs`, `src/main.rs`, `src/mcp.rs`
  - `groom_hair(&GroomHairRequest)`: runs the offline `bevy-any-hair` pipeline and
    writes deterministic ASCII `.obj` and pretty-printed `.json` manifest files.
  - CLI subcommand: `ef-hoyo-import groom-hair`.
  - MCP tool: `hoyo_groom_hair`.

## Attribute Mapping

| `bevy-any-hair` Attribute | `HairContactSolver` Binding | `AvbdHairConstraintSet` Descriptor |
| --- | --- | --- |
| `xpbd_bind_u <= 1.0e-6` (root) | Parent-less chain root anchored rigidly to `head_joint_index` | `AvbdHairPinConstraint { hard: true, stiffness: root_pin_stiffness }` |
| `xpbd_surface_hold >= soft_pin_threshold` (interior) | Higher frequency + lower inertia/swing | `AvbdHairPinConstraint { hard: false, stiffness: hold * stretch_stiffness }` |
| Consecutive vertices `(i, i + 1)` | Segment `length` and normalized `axis` | `AvbdHairDistanceConstraint` (`ClothStretch`, or `InextensibleStrap` inside collar band `tie_group_id != 0 && u <= 0.35`) |
| Consecutive triplets `(i - 1, i, i + 1)` | Forked chain orientation | `AvbdHairBendConstraint` with geometric `rest_angle_rad` |
| `tie_group_id != 0` + `PonytailCollar` | Boosted collar frequency | Hard-pinned synthetic collar anchor node + `InextensibleStrap` tether |

## CLI Usage

```sh
ef-hoyo-import groom-hair \
  --out-obj out/hair_lod0.obj \
  --out-json out/hair_lod0.json \
  --guide-count 592 \
  --lod 0 \
  --preset center-part \
  --format text
```

Supported options:

- `--out-obj <path>` (required): destination ASCII Wavefront `.obj` card mesh.
- `--out-json <path>` (required): destination JSON groom manifest.
- `--guide-count <usize>` (default `592`): validated in `580..=605`.
- `--lod <0|1|2>` (default `0`): hair-card LOD tier (`Lod0 >= Lod1 >= Lod2` triangles).
- `--preset <center-part|twin-tails|braided>` (default `center-part`).
- `--format <text|json>` (default `text`): pure-ASCII summary or JSON `GroomHairReport`.

## MCP Usage

Tool name: `hoyo_groom_hair`

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "tools/call",
  "params": {
    "name": "hoyo_groom_hair",
    "arguments": {
      "out_obj": "out/hair_lod2.obj",
      "out_json": "out/hair_lod2.json",
      "guide_count": 592,
      "lod": 2,
      "preset": "braided"
    }
  }
}
```

## Invariants

- `#![forbid(unsafe_code)]` across both crates.
- `wasm32-unknown-unknown`-clean `--lib` builds (no native-only deps added).
- Strictly offline and deterministic; zero network access.
- Pure ASCII code, docs, `.obj` exports, and JSON manifests.
- Zero external `Cargo.lock` dependency churn (internal workspace dep `bevy-any-hair` only).
- Root anchors remain pinned (`<= 0.1 mm` drift relative to posed head) across a
  120-step simulated sway while tips respond dynamically without penetrating the
  skull sphere or neck/shoulder capsules.
- Optional live mirror tests read `HOYOVERSE_MODEL_MIRROR` from the environment and
  skip cleanly when unset.
