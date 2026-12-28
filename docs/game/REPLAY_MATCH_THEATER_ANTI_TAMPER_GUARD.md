# Replay Match Theater Anti-Tamper and Privacy Guard

## Overview

`crates/ef-replay-match-theater/src/anti_tamper_and_privacy_guard.rs` adds a zero-Bevy, `wasm32`-clean guard module enforcing three invariants while reusing the crate's existing `PerspectiveMode` and `ef_commander_live_session::fnv1a_64`:

1. **Bounded Playback Cursor**: `PlaybackCursor` validates non-empty timelines, non-decreasing ticks, and strictly increasing sequences. `seek`, `step_forward`, `scrub`, and `rewind` prevent out-of-bounds panics and integer overflow (even on `i64::MIN` / `i64::MAX`).
2. **Constant-Time Anti-Tamper Digest Verification**: `encode_signed_theater_payload` and `verify_signed_theater_payload` wrap payloads in a 24-byte `EFMT` header with version, flags, declared length, and an FNV-1a 64-bit digest checked in constant time (`constant_time_eq_bytes` / `constant_time_eq_u64`). Truncated headers, bad magic, unsupported versions, length mismatches, and bit flips fail closed without leaking expected digest bytes.
3. **Perspective-Scoped Hidden-Info & Closed-Decklist Projection**: `project_guarded_theater_seat` reuses `PerspectiveMode` (`SpectatorPublic`, `Seat(u8)`, `Omniscient`). Spectators and non-owner seats never see private hands, library order, or closed decklists; seat owners never see library order.

## Formal Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses live in `anti_tamper_and_privacy_guard.rs`:

- `prove_seek_and_scrub_bounds_safe`: proves `resolve_seek_index` and `clamp_scrub_index` never return an index `>= frame_count` and return `None` when `frame_count == 0`.
- `prove_theater_perspective_isolation_and_ct_eq`: proves `theater_perspective_exposure` enforces strict perspective isolation and `constant_time_eq_u64(a, b) == (a == b)` for all `u64` inputs.
