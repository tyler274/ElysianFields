# Replay Frame-Sequence and Privacy Guard

## Overview

`crates/ef-replay-theater-format/src/frame_sequence_and_privacy_guard.rs` adds a zero-Bevy, `wasm32`-clean guard layer enforcing three replay integrity invariants while reusing the crate's existing `ReplayViewScope` and `ef_core::spoiler_norm`:

1. **Strict Frame-Sequence & Timestamp Bounds**: `ReplayFrameGuard` and `check_frame_step` reject zero limits, frame counts exceeding `max_frames`, duplicate or out-of-order `frame_seq` values, and backward `timestamp_ms` values before mutating state.
2. **Closed-Decklist & Hidden-Hand Isolation**: `project_closed_decklist_seat` reuses `ReplayViewScope` (`BroadcastSpectator`, `Seat(u8)`, `PostGameJudge`). Spectators and opponent seats never receive private hands, library order, or closed decklists. Seat owners never receive library order. `PostGameJudge` fails closed until `match_finished == true`.
3. **Book 1-4B Commentary Spoiler Scrub**: `sanitize_replay_commentary` delegates directly to `ef_core::spoiler_norm` with `Scrub` (default) and `Block` policies, covering fullwidth, math-bold, Greek/Cyrillic, zero-width, leetspeak, and bidi-reversed obfuscations while unlocking at Book 5A+.

## Formal Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses live in `frame_sequence_and_privacy_guard.rs`:

- `prove_frame_step_strict_monotonic_and_bounded`: proves `check_frame_step` strictly enforces `max_frames > 0`, `count_so_far < max_frames`, `next_seq > prev_seq`, and `next_ts_ms >= prev_ts_ms`.
- `prove_closed_decklist_and_hand_isolation`: proves `closed_replay_exposure` never leaks private hands, library order, or closed decklists to spectators or non-owners, and never leaks library order to owners.

## Digest Integrity

Running stream digests reuse `ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update}` without defining any new local FNV-1a helper functions.
