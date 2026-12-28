# EF Encoder: Frame Encode & Payload Bounds

Pure-integer bounded binary frame encoding, header-plus-payload overflow guards,
and deterministic checksum verification in
`crates/ef-encoder/src/frame_encode_and_payload_bounds.rs`.

## Components

- **Payload clamp & overflow guard (`clamp_payload_len_pure`, `checked_frame_total_bytes_pure`)**:
  Enforces `MAX_ENCODER_FRAME_PAYLOAD_BYTES = 65_536` (`64 KiB`) and
  `ENCODER_FRAME_HEADER_BYTES = 16` (`MAX_ENCODER_FRAME_TOTAL_BYTES = 65_552`),
  failing closed on oversized payloads or `usize` addition overflow.
- **Deterministic frame codec (`encode_bounded_frame`, `decode_and_verify_bounded_frame`, `frame_checksum32`)**:
  Reuses `ef_core::digest::fnv1a_64` folded to a 32-bit checksum in the fixed
  16-byte header (`EFFR`, version `1`, flags, length, checksum). Rejects short
  frames, bad magic, unsupported versions, length mismatches, and checksum errors.

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_frame_total_bytes_overflow_safe_and_bounded`
- `proof_payload_clamp_and_checksum_verify_exact`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p ef-encoder -- --check`
- `cargo clippy -p ef-encoder --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-encoder --offline --locked -j 2`
- `cargo test -p ef-encoder --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
