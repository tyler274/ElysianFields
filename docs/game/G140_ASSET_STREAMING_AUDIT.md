# G140 Asset Streaming Audit (`ef-asset-streaming`)

Scope: Audit and harden `crates/ef-asset-streaming/src/` covering per-frame upload
budgets, fence-pinned LRU eviction atomicity, virtual-texture mip bounds,
async I/O backends, deserialization invariants, and pure-ASCII diagnostics.

## Findings & Fixes

1. **Non-atomic `FencePinnedLruPool::evict_lru` on generation overflow (`src/eviction.rs`)**
   - Previously `evict_lru` called `rec.page.take()` before checking
     `generation_before.checked_add(1)`. If any candidate slot carried
     `generation == u32::MAX`, `evict_lru` returned `Err(ArithmeticOverflow)` after
     clearing `rec.page` (leaving `state == Resident` with `page == None` and a stale
     `page_to_slot` entry) and after already evicting earlier candidates.
   - Fix: Pre-validate every candidate (`rec.page.is_some()` and
     `rec.generation.checked_add(1).is_some()`) before mutating any slot.
   - Also validated `get_live_record(slot)` before consuming `next_seq()` in `touch_slot`.

2. **Unvalidated `VirtualTextureDesc::tiles_at_mip` div-by-zero and shift overflow (`src/virtual_texture.rs`)**
   - Calling `tiles_at_mip` on an unvalidated descriptor with `tile_size_px == 0` panicked
     in `div_ceil(0)`, and `mip_count > MAX_TRACKED_MIPS` with `mip >= 32` could overflow
     `width_px >> mip`.
   - Fix: Reject `tile_size_px == 0` with `StreamingError::InvalidTextureConfig` and reject
     `mip >= self.mip_count || mip >= MAX_TRACKED_MIPS` with `StreamingError::InvalidMipLevel`.

3. **`StreamingResidencyBudgetGuard` deserialization invariant bypass (`src/streaming_budget_and_mip_residency_bounds.rs`)**
   - Deriving `Deserialize` directly bypassed `StreamingResidencyBudgetGuard::new`,
     allowing corrupt JSON to violate `budget_bytes`, `resident_bytes <= budget_bytes`,
     `io_queue_cap`, `in_flight_io <= io_queue_cap`, and `mip_min <= current_mip <= mip_max < MAX_TRACKED_MIPS`.
   - Fix: Added `#[serde(try_from = "RawStreamingResidencyBudgetGuard")]` enforcing all
     invariants at deserialization time.

4. **Fence pin `u64::MAX` overflow in `bevy_plugin.rs` (`src/bevy_plugin.rs`)**
   - Replaced `cfg.completed_fence + 1` with `cfg.completed_fence.saturating_add(1)` in both
     `pin_slot` and `allocate_slot` calls inside `drain_upload_budget_and_allocate`,
     preventing debug panic / release wrap-to-zero if `AdvanceGpuFenceEvent` supplies `u64::MAX`.

## Verified Clean

- Zero floats (`f32`/`f64`), `#![forbid(unsafe_code)]`, zero non-ASCII bytes across all 8
  `src/*.rs` files.
- Pure-integer upload budgets with checked arithmetic, deterministic priority ordering,
  checksum-verified `OfflinePackArchive`, and intact zero-escape Kani harnesses in
  `streaming_budget_and_mip_residency_bounds.rs`.

## Verification

- Added `eviction::tests::evict_lru_is_atomic_on_generation_overflow` (1 unit test) and
  `crates/ef-asset-streaming/tests/g140_asset_streaming_audit_tests.rs` (3 tests).
- Verified offline locked gates: `cargo fmt --check`, `cargo clippy --lib --tests -D warnings`,
  focused `cargo test`, `scripts/check_wall.py`, `scripts/audit_dry_duplication.py --ratchet`,
  and clean-room diff scan.
