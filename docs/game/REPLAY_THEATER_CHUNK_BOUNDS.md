# Replay Theater Chunk CRC-32 & Version Bounds

Pure-integer, zero-Bevy, `wasm32`-clean streaming replay chunk validation
helpers in `ef-replay-theater-format::replay_chunk_crc_and_version_bounds`.

## Design Invariants

- **Strict schema version bounds**: Enforces
  `REPLAY_CHUNK_MIN_VERSION <= version <= MAX_SUPPORTED_SCHEMA_VERSION`
  reusing the crate's schema version constants from `format.rs`.
- **Payload length ceiling**: Caps streaming chunks at `256 KiB`
  (`MAX_CHUNK_PAYLOAD_BYTES`) and verifies exact header-to-slice length parity.
- **IEEE 802.3 CRC-32 verification**: Pure-integer `crc32_ieee_pure` rejects
  any payload corruption fail-closed with zero heap allocation and zero
  duplicate `fn fnv1a_*` helpers.
- **Monotonic sequence tracking**: Rejects replayed or out-of-order chunk
  sequence numbers without mutating accepted stream state.
- **Formal verification**: Two unconditional `#[cfg(kani)]` harnesses prove
  version/payload bounds, single-bit CRC-32 corruption rejection, and strict
  sequence monotonicity.
