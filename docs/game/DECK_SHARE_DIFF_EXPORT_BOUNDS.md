# Deck Share Diff Conservation & Export Bounds

Module: `crates/ef-deck-share-diff-ux/src/deck_diff_conservation_and_export_bounds.rs`

Pure-integer, zero-float, zero-`unsafe`, `wasm32`-clean symmetric deck diff
conservation and sanitized, line-capped text export helpers.

## Guarantees

1. **Symmetric Diff Conservation**: `compute_symmetric_deck_diff` coalesces
   quantities across `Commander`, `Main`, and `Sideboard` via `BTreeMap`,
   verifying `before_total + added_total == after_total + removed_total` and
   exact reverse symmetry, with a 16-hex digest reusing `crate::fnv1a_64`.
2. **Sanitized Multi-Format Exports**: `format_bounded_deck_export` supports
   `Arena`, `Moxfield`, and `Archidekt` headers, strips control bytes,
   non-ASCII, and markup delimiters (`<`, `>`, `"`, `\`), and enforces
   `MAX_EXPORT_LINES = 300` and `MAX_EXPORT_CARD_QTY = 99`.

## Formal Proof Harnesses

- `proof_symmetric_deck_diff_conservation` (zero escapes)
- `proof_export_sanitizer_blocks_controls_and_markup` (zero escapes)
