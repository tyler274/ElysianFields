# G140 VRM Summon Rig Bridge Bone Map & Scale Bounds QA

Integration QA summary for `crates/ef-vrm-summon-rig-bridge/tests/g140_vrm_summon_rig_bridge_qa_tests.rs`.

## Verified Scenarios

1. **Bone index & spring-chain limits** (`bone_map_indices_and_spring_chain_limits_fail_closed`):
   - Validates `bone_index < bone_count <= MAX_RIG_BONES` and fails closed on `InvalidBoneCount` and `BoneIndexOutOfRange`.
   - Validates per-chain and total spring-bone node limits up to `MAX_TOTAL_NODES_BOUND`, failing closed on zero/oversized chains and `usize::MAX` overflow.
2. **Summon scale clamping, default binding & showcase determinism** (`summon_scale_clamping_default_binding_and_showcase_determinism`):
   - `clamp_summon_scale` bounds finite inputs into `MIN_SUMMON_SCALE..=MAX_SUMMON_SCALE` and rejects `NaN`/`INFINITY`.
   - `build_default_summon_binding` passes `validate_binding`, and repeated `run_vrm_summon_rig_showcase()` calls return identical reports.
3. **Spring damping & active rig cap conservation** (`spring_damping_velocity_and_active_rig_cap_conservation`):
   - `apply_spring_damping_velocity_pure` monotonically reduces velocity magnitude across `0..=10_000` bps without overflow on `i32::MIN`/`i32::MAX`.
   - `reserve_active_rigs_bounded_pure` preserves `active_after <= cap` and `granted + rejected == add_rigs`; `release_active_rigs_bounded_pure` saturates cleanly at `0`.
