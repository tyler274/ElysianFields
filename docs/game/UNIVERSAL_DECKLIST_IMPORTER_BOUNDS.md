# Universal Decklist Importer Bounds & Sanitization

`ef-mtg-importer::universal_import_bounds_and_sanitization` enforces fail-closed payload bounds, control-character and markup neutralization, bounded Commander/Partner extraction, and deterministic normalized card-key generation with zero Bevy dependencies, zero floats, zero `unsafe`, and full `wasm32-unknown-unknown` compatibility.

## Guarantees

- **Strict Byte/Line Caps**: `validate_raw_import_bounds` rejects payloads above `MAX_IMPORT_BYTES` (`262_144` bytes) or `MAX_IMPORT_LINES` (`2_048` lines) before allocating or parsing.
- **Control-Char & Markup Stripping**: `sanitize_import_line` removes all C0 controls except `\t`/`\n`/`\r`, removes `DEL` (`0x7F`), strips `<...>` markup tags and stray angle brackets, collapses repeated whitespace, and trims ends.
- **Commander/Partner Extraction**: `extract_commanders` accepts `0`, `1`, or `2` normalized commander keys, ignores empty/markup-only entries cleanly, rejects duplicates, and fails closed above `MAX_COMMANDERS` (`2`).
- **Normalized Card Keys**: `normalize_card_key` produces deterministic case-folded ASCII keys (drops apostrophes/backticks, maps `-`/`_`/`/` to spaces, collapses whitespace).
- **Deterministic Envelope Digest**: `prepare_universal_decklist_import` reuses `ef_core::digest::fnv1a_64` (zero new local hash helpers).

## Formal Proof Harnesses

- `kani_import_envelope_bounds_fail_closed`: proves byte and line cap rejection conditions are exact.
- `kani_commander_count_and_sanitized_byte_guard`: proves commander count cap and exact byte allowlist semantics.
