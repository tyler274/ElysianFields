# M1 Text i18n Glyph-Run and Wrap Bounds

Clean-room specification for `crates/m1-text-i18n/src/glyph_run_and_wrap_bounds.rs`.

## Invariants

- **Line-wrap width**: strictly clamped and validated within `1..=4_096` (default `80`).
- **UTF-8 safe prefix truncation**: `utf8_safe_boundary_in_bytes_pure` and `truncate_utf8_safe` walk backward past UTF-8 continuation bytes (`(b & 0xC0) == 0x80`) so truncated prefixes never split a multi-byte scalar sequence, returning offsets reusable as `crate::grapheme::ByteOffset`.
- **Bidi run ceiling**: clamps into `1..=256` (default `64`). `admit_bidi_runs_bounded_pure` enforces `accepted <= effective_cap` and `accepted + truncated == requested_runs`.
- **Determinism & hygiene**: crate-root `#![forbid(unsafe_code)]`, pure integer, zero floats, zero unordered maps, zero wall-clock reads, zero PRNG state, `wasm32`-clean, pure ASCII.

## Formal Harnesses

Two unconditional Kani harnesses with zero assumption-escape primitives (`TEXT_I18N_BOUNDS_KANI_HARNESS_COUNT = 2`):

1. `kani_wrap_width_and_bidi_run_cap_bounds`: proves wrap-width and bidi-cap clamping, idempotence, validator agreement, and exact admitted/truncated conservation.
2. `kani_utf8_safe_prefix_truncation_never_splits_scalar`: proves prefix truncation always stays `<= min(max_bytes, len)`, lands on a UTF-8 scalar boundary, and yields the maximal safe boundary for any byte sequence.
