# Asset Pipeline Import Manifest and Hash Bounds

This document summarizes the deterministic bounds enforced by
`ef_asset_pipeline::import_manifest_and_hash_bounds`.

## Invariants

1. **Zero Unsafe & Pure Integer Arithmetic**
   - Module enforces `#![forbid(unsafe_code)]`.
   - Uses pure integer arithmetic only (zero floats, zero `HashMap`/`HashSet`,
     zero `std::time`, zero randomness).
   - Compatible with `wasm32-unknown-unknown` under default features.

2. **Import Batch Item Cap Clamping**
   - `MIN_IMPORT_BATCH_ITEMS = 1`
   - `DEFAULT_IMPORT_BATCH_ITEMS = 64`
   - `MAX_IMPORT_BATCH_ITEMS = 512`
   - `clamp_import_batch_cap_pure(requested)` clamps every request into
     `[1, 512]` and `validate_import_manifest_batch` rejects batches exceeding
     the clamped cap.

3. **Deterministic Stage Ordering**
   - `AssetPipelineStage` defines ordinals `Pending (0) -> Validated (1) -> Baked (2)`.
   - `can_advance_stage_pure` allows only single-step forward transitions
     (`Pending -> Validated` and `Validated -> Baked`).
   - `validate_stage_sequence_pure` requires a non-empty sequence starting at
     `Pending` and rejects skips, regressions, and self-transitions.

4. **Logical Key & Duplicate Rejection**
   - Reuses `ef_asset_pipeline::storytold_bridge::validate_logical_asset_key`.
   - Tracks seen keys with a deterministic `BTreeSet` and fails closed on
     duplicate logical asset keys.
   - Verifies each entry carries a strict 64-character lowercase hexadecimal
     content digest via `validate_lower_hex_digest_pure`.

5. **Overflow-Safe Total Byte Accumulation**
   - `checked_accumulate_batch_bytes_pure` uses `u64::checked_add` and enforces
     `total <= max_total_bytes`, returning `None` on overflow or ceiling breach.

6. **Formal Verification Hooks**
   - Includes two unconditional zero-escape `#[cfg(kani)]` harnesses:
     - `kani_stage_transition_strictly_forward`
     - `kani_batch_cap_and_byte_accumulation_safe`
