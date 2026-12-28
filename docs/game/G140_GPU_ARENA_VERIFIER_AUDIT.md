# G140 GPU Arena Verifier Audit

## Scope

Audited all source files under `crates/ef-gpu-arena-verifier/src/`:
- `lib.rs`
- `arena.rs`
- `audit.rs`
- `proofs.rs`

Zero edits were made to `Cargo.toml`, `Cargo.lock`, `assets/rules/`, or `proofs.rs` (all 7 zero-escape `#[cfg(kani)]` harnesses remain intact).

## Findings and Fixes

1. **Unbounded `max_slots` allocation in `GpuArenaAllocator::new` (`src/arena.rs`)**
   - `GpuArenaAllocator::new` previously allowed `max_slots` up to `u32::MAX`, allowing callers to trigger massive host RAM allocation (`vec![SlotEntry::fresh(); max_slots]`).
   - Added `MAX_ARENA_SLOTS = 1_048_576` and rejected values above that bound with `ArenaError::InvalidCapacity`.

2. **Overflow-sensitive coalescing on tampered spans (`src/arena.rs`)**
   - `GpuArenaAllocator::insert_and_coalesce` and `BoundedArena::insert_and_coalesce` used `saturating_add` when computing adjacent span end offsets, which could falsely treat an overflowing span ending past `u64::MAX` as contiguous with offset `u64::MAX`.
   - Switched adjacency checks to `checked_add`.

3. **Unchecked byte-slice indexing in `audit_hosiery_uniform_alignment` (`src/audit.rs`)**
   - Replaced `bytes[36..48] != [0_u8; 12]` with a length-checked `bytes.len() != HOSIERY_UNIFORM_BLOCK_SIZE || bytes.get(36..48) != Some(&[0_u8; 12])` guard.

4. **Non-ASCII doc comment (`src/audit.rs`)**
   - Replaced the `U+00D7` multiplication sign in `BYTES_PER_MIB`'s doc comment with ASCII `x`.

5. **Digest boundary framing & saturating soak counters (`src/audit.rs`)**
   - Added length-prefixed `mix_str` framing for string fields in `compute_audit_digest` (`target.label()`, `profile_label`, `arena_kind.label()`) to prevent boundary-shift collisions.
   - Switched `total_allocs`, `total_frees`, and `frame_idx + 1` in `run_multi_frame_soak` to `saturating_add`.

## Regression Tests

Added `crates/ef-gpu-arena-verifier/tests/g140_gpu_arena_verifier_audit_tests.rs`:
- `allocator_rejects_max_slots_above_oom_cap`
- `tampered_overflowing_free_span_does_not_falsely_coalesce`
- `alignment_soak_and_showcase_pass_after_audit_fixes`

## Clean-Room & Safety Checklist

- `#![forbid(unsafe_code)]` enforced at crate root (`src/lib.rs`) and in the new audit test file.
- 100% pure ASCII across all `src/*.rs`, the audit test file, and this report.
- Zero `f32`/`f64`, zero `unsafe`, zero `.unwrap()`, zero `panic!`, zero Kani assumption escapes.
- No new duplicate hash helpers introduced (existing `compute_audit_digest` retained to avoid editing `Cargo.toml`).
