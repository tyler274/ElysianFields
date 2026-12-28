# Asset Streaming Budget and Mip Residency Bounds

Pure-integer, zero-Bevy default, `#![forbid(unsafe_code)]`, `wasm32`-clean invariants for `crates/ef-asset-streaming/src/streaming_budget_and_mip_residency_bounds.rs`.

## Invariants

- **VRAM residency budget**: clamped to `1 MiB..=8 GiB` (`MIN_STREAMING_BUDGET_BYTES..=MAX_STREAMING_BUDGET_BYTES`). `try_reserve_residency_pure` guarantees `new_resident <= budget_bytes`, returns exact `evicted_needed` when admission fails, and never mutates state on `ResidencyOverflow`.
- **Eviction underflow guard**: `evict_bytes` fails closed with `EvictionUnderflow` when `bytes > resident_bytes`.
- **Mip range monotonicity**: reuses `MAX_TRACKED_MIPS` (`16`) and `MipResidencyMask`; `clamp_mip_target_pure` enforces `min_bounded <= target <= max_bounded < MAX_TRACKED_MIPS` idempotently.
- **In-flight I/O queue cap**: clamped to `1..=256` (`MIN_IN_FLIGHT_IO_QUEUE_CAP..=MAX_IN_FLIGHT_IO_QUEUE_CAP`); `enqueue_io` and `complete_io` fail closed on `IoQueueFull` / `IoQueueEmpty`.
- **Digest reuse**: `StreamingResidencyBudgetGuard::digest_u64` reuses `crate::io_backends::fnv1a_64`.

## Proof Harnesses

- `kani_residency_budget_and_eviction_bounds` (unconditional, zero assumption escapes)
- `kani_mip_monotonic_and_io_queue_cap_bounds` (unconditional, zero assumption escapes)

## Verification

- `cargo fmt -p ef-asset-streaming -- --check`
- `cargo clippy -j 2 -p ef-asset-streaming --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-asset-streaming --offline --locked`
- `cargo test -j 2 -p ef-asset-streaming --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
