# Cloud Run Keepalive, Reconnect Backoff & EFNT Frame Guard

Deterministic, zero-Bevy, `wasm32`-clean session keepalive, reconnect backoff,
and pre-allocation DoS frame validation in
`crates/ef-commander-tcp-net/src/cloud_run_keepalive.rs`.

## Guarantees

1. **`3600s` Cloud Run Session Keepalive Scheduler**
   - `KeepaliveScheduler` tracks periodic heartbeat pings (`25s` default),
     idle timeout disconnects (`90s` default), and proactive graceful reconnect
     (`60s` before Cloud Run's `3600s` hard socket timeout).

2. **Graceful Scale-to-Zero Reconnect Backoff & Cursor Guard**
   - `capped_exponential_backoff_ms` and `ReconnectBackoffState` provide
     overflow-safe, capped exponential integer backoff (`500ms` -> `30s`, max
     `12` attempts) with zero floats or PRNG state.
   - `ResumeCursorGuard` / `evaluate_resume_cursor` enforces a 64-slot sliding
     anti-replay window rejecting `0`, duplicates, stale sequences (`>= 64`),
     and forward jumps (`> 64`) without mutating state.

3. **Pre-Allocation `EFNT` Frame Header DoS Guard**
   - `validate_frame_header_before_alloc` validates `FRAME_MAGIC`,
     `PROTOCOL_VERSION`, header length (`36` bytes), and `payload_len`
     clamped to `MAX_PAYLOAD_BYTES` (`64 KiB`) before any heap allocation.

## Formal Harnesses (`#[cfg(kani)]`)

- `proof_backoff_always_capped_and_monotone` (zero assumption escapes)
- `proof_frame_guard_never_accepts_oversized_payload` (zero assumption escapes)

## Offline Verification

Run with `CARGO_BUILD_JOBS=2 -j 2`:

- `cargo fmt -p ef-commander-tcp-net -- --check`
- `cargo clippy -p ef-commander-tcp-net --all-targets --offline --locked -- -D warnings`
- `cargo test -p ef-commander-tcp-net --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
