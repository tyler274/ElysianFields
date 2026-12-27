# MTG Oracle Text Bounds and Keyword Extraction Audit

Pure-Rust, zero-`unsafe`, `wasm32`-clean guard module in
`crates/ef-mtg-oracle/src/oracle_text_bounds_and_keywords.rs`.

## Guarantees

1. **Oracle Text Safety Bounds** (`validate_oracle_text_bounds`): Enforces
   `MAX_ORACLE_BYTES` (`16 KiB`), `MAX_ORACLE_LINES` (`128`), rejects ASCII
   control characters and bidi overrides (`\u{202A}..=\u{202E}`,
   `\u{2066}..=\u{2069}`), and validates balanced `{}`, `()`, and `[]`
   delimiters using char-boundary iteration (zero unsafe UTF-8 slicing).
2. **Safe Typed Keyword Extraction** (`extract_keywords_bounded`): Strips
   reminder text safely, classifies evergreen and parameterized keywords into
   `ExtractedKeywordKind`, enforces `MAX_KEYWORD_PARAM` (`100`), and caps
   distinct keywords at `MAX_ORACLE_KEYWORDS` (`32`).

## Verification

- `cargo fmt -p ef-mtg-oracle -- --check`
- `cargo clippy -p ef-mtg-oracle --all-targets --offline --locked -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-mtg-oracle --offline --locked`
- `cargo test -p ef-mtg-oracle --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`

Two unconditional zero-escape `#[cfg(kani)]` harnesses verify exact oracle
limits and keyword parameter bounds.
