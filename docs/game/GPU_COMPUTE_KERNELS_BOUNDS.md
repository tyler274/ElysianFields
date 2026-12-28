# GPU Compute Kernels: Dispatch & Buffer Bounds

Pure-integer guards for WebGPU workgroup dispatch ceilings, checked
element-stride buffer sizing, and 1D tile partition coverage conservation in
`crates/ef-gpu-compute-kernels/src/compute_dispatch_and_buffer_bounds.rs`.

## Components

- **Workgroup dispatch ceilings (`clamp_workgroups_per_dim_pure`, `clamp_dispatch_dims_pure`, `validate_dispatch_dims_pure`, `dispatch_groups_checked_for`)**:
  Reuses `WORKGROUP_SIZE_X` (`64`) and `dispatch_groups_for`. Bounds every
  dispatch dimension strictly to `WEBGPU_MAX_WORKGROUPS_PER_DIM = 65_535`.
- **Checked storage buffer sizing (`checked_buffer_bytes_pure`, `validate_buffer_bytes_pure`)**:
  Rejects zero stride, `u64` multiplication overflow, and byte allocations above
  `MAX_BUFFER_BYTES = 268_435_456` (`256 MiB`).
- **Tile partition coverage (`tile_partition_range_pure`)**:
  Guarantees `offset <= total_elements`, `len <= tile_size`, and exact
  gap-free, overlap-free coverage across tiles.

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_workgroup_dispatch_and_buffer_bytes_bounded`
- `proof_tile_partition_range_in_bounds_and_conserved`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p ef-gpu-compute-kernels -- --check`
- `cargo clippy -p ef-gpu-compute-kernels --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-gpu-compute-kernels --offline --locked -j 2`
- `cargo test -p ef-gpu-compute-kernels --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
