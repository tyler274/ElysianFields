# VRM Summon Rig Bridge Bone and Spring Bounds

This document summarizes the deterministic bounds enforced by
`ef_vrm_summon_rig_bridge::bone_index_and_spring_chain_bounds`.

## Invariants

1. **Zero Unsafe & Pure Integer Arithmetic**
   - Crate and module enforce `#![forbid(unsafe_code)]`.
   - Pure integer arithmetic only (zero floats, zero `HashMap`/`HashSet`,
     zero `std::time`, zero randomness).
   - Compatible with `wasm32-unknown-unknown` under default features (`[]`).

2. **VRM Bone Index & Spring-Chain Node Limits**
   - Reuses `MAX_SPRING_BONE_CHAIN_NODES` and `MAX_TOTAL_SPRING_BONE_NODES`.
   - `validate_vrm_bone_index_pure` enforces `1 <= bone_count <= 1_024` and
     `bone_index < bone_count`.
   - `validate_spring_chain_node_count_pure` enforces per-chain and per-rig
     spring-bone node caps with checked addition.

3. **Spring-Chain Damping Basis-Point Clamping**
   - `clamp_spring_damping_bps_pure` bounds damping factors to `0..=10_000`.
   - `apply_spring_damping_velocity_pure` applies overflow-safe integer
     velocity decay guaranteeing `next.unsigned_abs() <= vel.unsigned_abs()`.

4. **Active Rig Cap Clamping**
   - `clamp_active_rig_cap_pure` clamps caps into `[1, 64]` (default `16`).
   - `reserve_active_rigs_bounded_pure` guarantees `active_after <= cap` and
     `granted + rejected == add_rigs`.

5. **Formal Verification Hooks**
   - Includes two unconditional zero-escape `#[cfg(kani)]` harnesses:
     - `kani_vrm_bone_index_and_rig_cap_bounds`
     - `kani_spring_damping_bps_and_velocity_decay_bounded`
