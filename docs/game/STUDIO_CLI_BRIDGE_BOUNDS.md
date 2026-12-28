# Studio CLI Bridge: IPC Frame & Timeout Bounds

Pure-integer guards for IPC frame byte-length clamping, fail-closed
header/payload validation, and request timeout bounds in
`crates/ef-studio-cli-bridge/src/ipc_frame_and_timeout_bounds.rs`.

## Components

- **IPC frame clamping & validation (`clamp_ipc_frame_len_pure`, `validate_ipc_header_and_payload_pure`)**:
  Enforces `1..=MAX_IPC_FRAME_BYTES` (`1_048_576` bytes, header `8` bytes,
  max payload `1_048_568` bytes) with overflow-checked addition and exact
  `actual_frame_len == header_bytes + declared_payload_len` verification.
- **Request timeout clamping (`clamp_timeout_ms_pure`, `validate_timeout_ms_pure`, `is_request_timed_out_pure`)**:
  Bounds timeouts strictly inside `MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS`
  (`50..=120_000` ms, default `5_000` ms).

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_ipc_frame_clamp_and_header_payload_exact`
- `proof_timeout_ms_clamp_and_expiry_bounds`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p ef-studio-cli-bridge -- --check`
- `cargo clippy -p ef-studio-cli-bridge --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-studio-cli-bridge --offline --locked -j 2`
- `cargo test -p ef-studio-cli-bridge --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
