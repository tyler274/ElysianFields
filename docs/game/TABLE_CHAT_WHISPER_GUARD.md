# Table Chat Whisper Isolation Guard

## Overview

`crates/ef-table-chat-whispers/src/whisper_guard.rs` adds a zero-Bevy, `wasm32`-clean guard layer for 4-player Commander private whispers with four fail-closed invariants:

1. **Recipient Isolation**: Only `sender_seat` and the explicit `recipient_seat` receive `visible: true`, endpoint seat metadata, and payload text. Spectators (`viewer = None`) and unrelated pod seats receive `visible: false` with `sender_seat = None`, `recipient_seat = None`, `payload = None`, and `spoiler_scrubbed = false`.
2. **Anti-Spoof Sender Binding**: `validate_and_accept` requires an authenticated seat (`Some(auth_seat)`) matching `draft.sender_seat` verbatim. Unauthenticated callers and forged seat claims are rejected before any window counter state is mutated.
3. **Book 1-4B Spoiler Firewall Parity**: Reuses `ef_core::spoiler_norm` (`is_book_spoiler_gated`, `contains_gated_spoiler`, `scrub_gated_spoiler`, `SPOILER_BOOK_5A_INDEX`) with both `Scrub` (default) and `Block` policies. Covers fullwidth, Cyrillic, Greek, mathematical alphanumeric, leetspeak, zero-width, repeat-collapsed, and bidi-reversed obfuscations.
4. **Payload & Fixed-Window Rate-Limit Bounds**: Enforces non-empty trimmed payloads, rejects `Cc` control characters, bounds UTF-8 bytes and Unicode scalar counts, rejects non-monotonic ticks per sender, and enforces a pure-integer fixed-window counter (`eval_window_step`) with zero floats or `std::time` dependencies.

## Formal Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses live in `whisper_guard.rs`:

- `prove_whisper_isolation_and_sender_binding`: proves `is_sender_binding_valid` and `is_whisper_recipient_authorized` enforce exact seat matching and zero spectator/third-party leakage.
- `prove_fixed_window_rate_limit_bounds`: proves `eval_window_step` fails closed on zero bounds, resets strictly when `now_tick - window_start >= window_ticks`, and never exceeds `max_per_window`.

## Digest Integrity

Accepted envelopes emit a deterministic 16-char lowercase hex FNV-1a 64-bit digest reusing `ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update}` and `crate::types::fnv1a_hex` (zero local `fn fnv1a_*` helpers).
