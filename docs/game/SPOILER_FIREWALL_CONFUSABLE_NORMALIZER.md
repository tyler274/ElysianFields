# Spoiler Firewall Unicode Confusable Normalizer SSOT

This document specifies the canonical Unicode confusable normalizer and
book-index spoiler gate added in `crates/ef-core/src/spoiler_norm.rs`
(`#![forbid(unsafe_code)]`, `wasm32`-clean, pure ASCII source using `\u{...}`
Unicode scalar escapes).

## 1. Public API

- `SPOILER_BOOK_5A_INDEX: u8 = 5`: Books 1 through 4B (`0..=4`) are strictly
  gated; Book 5A post-reveal (`>= 5`) unlocks gated v4.x names.
- `is_book_spoiler_gated(book_index: u8) -> bool`
- `fold_confusable_ascii(ch: char) -> Option<char>`:
  - Strips zero-width formatters (`U+200B..=U+200F`, `U+2060`, `U+FEFF`,
    `U+00AD`) and combining diacritics (`U+0300..=U+036F`).
  - Folds fullwidth printable ASCII (`U+FF01..=U+FF5E`) back to ASCII.
  - Folds Cyrillic, Greek, and Latin extended/diacritic homoglyphs.
  - Folds leetspeak digits (`1->i`, `0->o`, `3->e`, `4->a`, `5->s`, `7->t`).
  - Drops whitespace, punctuation, and separator characters.
- `normalize_spoiler_scan_key(input: &str) -> String`
- `contains_gated_spoiler(input: &str, book_index: u8) -> bool`: scans both the
  normalized key and consecutive-repeat-collapsed key against
  `concat!("ni", "hilux")` while `book_index < SPOILER_BOOK_5A_INDEX`.
- `scrub_gated_spoiler(input: &str, book_index: u8) -> (String, bool)`:
  replaces gated matches with `"[REDACTED_SPOILER]"`.

## 2. Formal Harnesses (`#[cfg(kani)]`)

Two unconditional (zero assumption-escape) harnesses reside in
`crates/ef-core/src/spoiler_norm.rs`:

1. `proof_fullwidth_ascii_folds_to_lowercase`: proves fullwidth ASCII uppercase
   and lowercase letters fold strictly to matching lowercase ASCII letters.
2. `proof_book_gate_strict_before_book5a`: proves the book gate strictly blocks
   indices `0..=4` and strictly unlocks `>= 5`.
