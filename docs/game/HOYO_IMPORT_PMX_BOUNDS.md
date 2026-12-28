# Hoyo Import PMX Mesh and Bone Limit Bounds

This document summarizes the deterministic bounds enforced by
`ef_hoyo_import::pmx_mesh_and_bone_limit_bounds`.

## Invariants

1. **Zero Unsafe & Pure Integer Arithmetic**
   - Module enforces `#![forbid(unsafe_code)]`.
   - Pure integer arithmetic only (zero floats, zero `HashMap`/`HashSet`,
     zero `std::time`, zero randomness).
   - Compatible with `wasm32-unknown-unknown` under `--lib`.

2. **PMX Vertex, Index, and Triangle Caps**
   - Enforces `1 <= vertex_count <= 1_000_000`, `index_count % 3 == 0`,
     `1 <= index_count <= 3_000_000`, and `triangle_count <= 1_000_000`.
   - Validates every triangle vertex index falls within `0..vertex_count`.

3. **Bone Index Range & Acyclic Parent Graph**
   - Enforces `bone_count <= 4_096`, `bone_index < bone_count`,
     `parent < bone_count`, and `parent != bone_index`.
   - `validate_bone_hierarchy_acyclic_pure` detects parent cycles iteratively
     in `O(n)` time using a deterministic 3-color visit state vector.

4. **Material Texture-Slot Bounds**
   - Enforces `texture_count <= 512`, `material_count <= 512`, and every
     `Some(slot)` satisfies `slot < texture_count`.

5. **Formal Verification Hooks**
   - Includes two unconditional zero-escape `#[cfg(kani)]` harnesses:
     - `kani_pmx_mesh_and_triangle_caps_exact`
     - `kani_bone_parent_and_texture_slot_bounds_exact`
