# GPU Cloth and Hair Compute Bounds

Pure-integer, `#![forbid(unsafe_code)]`, `wasm32`-clean invariants for `crates/ef-gpu-cloth-hair-compute/src/workgroup_dispatch_and_strand_bounds.rs`.

## Invariants

- **WebGPU workgroup limit**: `MAX_WEBGPU_WORKGROUPS_PER_DIM = 65_535`, `MAX_WORKGROUP_SIZE = 256`. `checked_workgroup_dispatch_pure` rejects zero workgroup sizes and dispatches exceeding WebGPU limits fail-closed.
- **XPBD strand/segment caps**: `MAX_HAIR_STRANDS_CAP = 16_384`, `MAX_SEGMENTS_PER_STRAND_CAP = 64`.
- **Overflow-safe buffer sizing**: `checked_buffer_bytes_pure`, `checked_cloth_buffer_bytes`, and `checked_hair_buffer_bytes` reuse `CLOTH_VERTEX_BYTES` / `HAIR_NODE_BYTES` and enforce `MAX_COMPUTE_BUFFER_BYTES = 256 MiB` without overflow.
- **Canonical budget helper**: `canonical_scene_dispatch_budget` validates Scene 7 & 8 constants end-to-end.

## Proof Harnesses

- `kani_workgroup_dispatch_within_webgpu_limit` (unconditional, zero assumption escapes)
- `kani_strand_caps_and_buffer_bytes_overflow_safe` (unconditional, zero assumption escapes)

## Verification

- `cargo fmt -p ef-gpu-cloth-hair-compute -- --check`
- `cargo clippy -j 2 -p ef-gpu-cloth-hair-compute --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-gpu-cloth-hair-compute --offline --locked`
- `cargo test -j 2 -p ef-gpu-cloth-hair-compute --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
