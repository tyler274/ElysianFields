# G140 GPU Arena Verifier QA Report

## Scope

- Crate: `ef-gpu-arena-verifier`
- Owned test file: `crates/ef-gpu-arena-verifier/tests/g140_gpu_arena_verifier_qa_tests.rs`
- Owned doc file: `docs/game/G140_GPU_ARENA_VERIFIER_QA.md`
- Source edits: none

## Verified Invariants

1. **Allocation Bounds, Alignment, and Overflow Safety**
   - Verified `GpuArenaAllocator::new` and `BoundedArena::new` accept zero-byte capacity as an
     empty arena (`check_conservation()` holds, allocations fail with `OutOfCapacity`) and reject
     zero slot limits with `ArenaError::InvalidCapacity`.
   - Verified `is_valid_alignment`, `align_up_checked`, `range_end_checked`, `ranges_overlap`,
     `checked_reservoir_ring_bytes`, and `high_water_ratio_bps` across power-of-two, `u64::MAX`,
     and `u32::MAX` overflow boundaries.
   - Verified `BoundedArena` enforces exact slot/byte capacities, coalesces out-of-order frees,
     and reclaims full contiguous capacity with exact byte conservation.
2. **Leak Detection and Handle Lifetime Safety**
   - Verified `end_frame()` fails closed with `TransientLeakDetected` carrying exact leaked
     count and byte total while preserving frame state until every transient allocation is freed.
   - Verified persistent allocations survive across frame boundaries while `DoubleFree`,
     stale-generation `UseAfterFree`, forged offsets, and `WrongArena` handles fail closed.
3. **VRAM Tier Budgets, Soak Stability, and Digest Determinism**
   - Verified `validate_arena_tier_budget` accepts exact `limit` and rejects `limit + 1` with
     `VramTierExceeded` across all `(TargetProfile, GpuArenaKind)` combinations.
   - Verified `platform_reservoir_ring_spec` fits within each target profile cap and
     `audit_hosiery_uniform_alignment` reports aligned sizes and zeroed padding.
   - Verified `run_multi_frame_soak` (`1`, `16`, and `SHOWCASE_SOAK_FRAMES`) reports zero leak,
     zero high-water growth, and exact byte conservation.
   - Verified `run_gpu_arena_verifier_showcase` produces identical reports and non-zero
     `report_digest` values with pure-ASCII JSON round-trip equality.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-gpu-arena-verifier -- --check`
- `cargo clippy -j 2 -p ef-gpu-arena-verifier --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-gpu-arena-verifier --offline --locked`
- `cargo test -j 2 -p ef-gpu-arena-verifier --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
