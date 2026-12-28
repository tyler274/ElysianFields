# GPU-ECS Massive Token-Swarm Compaction

Pure-integer, zero-Bevy, `wasm32`-clean token-bucket folding, disjoint
ping-pong buffer validation, and overflow-safe compute dispatch sizing in
`crates/ef-gpu-ecs-swarms/src/massive_token_swarm_compaction.rs`.

## Guarantees

1. **Exact Conservation up to `65_536` Tokens per Bucket**
   - `fold_token_buckets`, `unfold_token_bucket`, and `batch_remove_from_bucket`
     preserve exact integer totals and reject overflow or underflow without
     mutating source/destination buckets.

2. **Disjoint Ping-Pong Read/Write Slot Bounds**
   - `are_ping_pong_slots_disjoint` and `ping_pong_swap` guarantee non-overlapping
     read/write ranges (cross-bank or non-overlapping same-bank intervals).
   - `validate_ping_pong_compaction_step` enforces `live_out + reclaimed == live_in`
     and `<= slot_capacity`.

3. **Overflow-Safe Dispatch Sizing**
   - Reuses `crate::indirect::ceil_div_checked` across `0..=u32::MAX` elements,
     skipping zero-work dispatches cleanly.

## Formal Harnesses (`#[cfg(kani)]`)

- `proof_token_bucket_fold_and_unfold_conserve_exact` (zero assumption escapes)
- `proof_dispatch_ceil_div_covers_all_elements_without_overflow` (zero escapes)

## Offline Verification

Run with `CARGO_BUILD_JOBS=2 -j 2`:

- `cargo fmt -p ef-gpu-ecs-swarms -- --check`
- `cargo clippy -p ef-gpu-ecs-swarms --all-targets --offline --locked -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-gpu-ecs-swarms --offline --locked`
- `cargo test -p ef-gpu-ecs-swarms --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
