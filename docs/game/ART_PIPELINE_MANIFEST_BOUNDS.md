# Art Pipeline Manifest Schema and Slot Bounds

This document summarizes the deterministic bounds enforced by
`ef_art_pipeline_manifest::manifest_schema_and_slot_bounds`.

## Invariants

1. **Zero Unsafe & Pure Integer Arithmetic**
   - Module enforces `#![forbid(unsafe_code)]`.
   - Pure integer arithmetic only (zero floats, zero `HashMap`/`HashSet`,
     zero `std::time`, zero randomness).
   - Compatible with `wasm32-unknown-unknown`.

2. **Schema Version Validation**
   - Reuses `LFS_MANIFEST_SCHEMA_VERSION` as `CURRENT_MANIFEST_SCHEMA_VERSION`.
   - `validate_schema_version_pure` rejects inverted version ranges
     (`min > current`) and versions outside `[min, current]`.

3. **Manifest Slot Count Clamping & Uniqueness**
   - `clamp_manifest_slot_cap_pure` clamps requested slot caps into `[1, 4_096]`
     (default `256`).
   - `validate_manifest_slot_bounds` rejects non-ASCII/blank slot identifiers
     and duplicate slot identifiers via a deterministic `BTreeSet`.

4. **Overflow-Safe Byte-Budget Accounting**
   - `checked_accumulate_manifest_bytes_pure` uses `u64::checked_add` and
     enforces `total <= max_total_bytes`, returning `None` on overflow or
     budget breach.

5. **Formal Verification Hooks**
   - Includes two unconditional zero-escape `#[cfg(kani)]` harnesses:
     - `kani_schema_version_and_slot_cap_bounds`
     - `kani_manifest_byte_budget_accumulation_safe`
