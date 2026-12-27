# LFS Publisher Pointer OID and Size Bounds

This document summarizes the deterministic bounds enforced by
`ef_lfs_publisher::lfs_pointer_oid_and_size_bounds`.

## Invariants

1. **Zero Unsafe & Pure Integer Arithmetic**
   - Crate and module enforce `#![forbid(unsafe_code)]`.
   - Pure integer arithmetic only (zero floats, zero `HashMap`/`HashSet`,
     zero `std::time`, zero randomness).
   - Compatible with `wasm32-unknown-unknown`.

2. **Lowercase 64-Hex OID Validation**
   - `validate_lfs_oid_bytes_pure` and `validate_lfs_oid_hex_pure` require
     exact length `64` and strictly lowercase ASCII hex bytes (`0-9`, `a-f`),
     failing closed on wrong length, uppercase hex, or non-hex bytes.

3. **Object Size Ceiling Clamping**
   - `clamp_lfs_object_size_ceiling_pure` clamps per-object size ceilings into
     `[1, 2 GiB]` (default `512 MiB`).
   - `validate_lfs_object_size_pure` rejects zero-byte and oversized objects.

4. **Overflow-Safe Batch Byte Accounting**
   - `checked_accumulate_lfs_batch_bytes_pure` uses `u64::checked_add` and
     enforces `total <= max_batch_bytes`.
   - `LfsBatchByteLedger::record_object` validates OID, size, count, and
     cumulative byte budget atomically without mutating state on failure.

5. **Formal Verification Hooks**
   - Includes two unconditional zero-escape `#[cfg(kani)]` harnesses:
     - `kani_lfs_oid_byte_guard_and_size_ceiling_bounds`
     - `kani_lfs_batch_byte_accumulation_overflow_safe`
