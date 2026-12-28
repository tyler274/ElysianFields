# G142.29: Universal Decklist Import, Share-Code Diff & Privacy QA

## Scope

Zero `Cargo.toml` or `Cargo.lock` edits; targeted QA regression coverage across:

1. **`crates/ef-decklist-import`** (`tests/g142_universal_decklist_qa.rs`):
   - Auto-detection and idempotent canonical MTGA round-trip across Moxfield, Archidekt, EDHREC, MTGO plain text, MTG Arena, TappedOut, and Deckbox generic CSV.
   - Partner / Choose a Background commander slots, smart apostrophes, accented names, `//` and ` / ` split/DFC names, and snow basic land normalization.
   - Fail-closed rejections on empty/BOM-only inputs, `MAX_RAW_IMPORT_BYTES`, `MAX_RAW_IMPORT_LINES`, malformed JSON/XML, and `MAX_IMPORT_WARNINGS` truncation capping.

2. **`crates/ef-deck-share-diff-ux`** (`tests/g142_share_diff_privacy_qa.rs`):
   - `EFDECK1:` and dual-checksum `EFPRIV1:` share-code round-trips and tamper rejections (CRC-32, FNV-1a, payload flip, invalid prefix, oversized code).
   - Symmetric diff conservation (`before + added == after + removed`) and antisymmetry across `Commander`, `Main`, and `Sideboard`.
   - Control/markup/non-ASCII sanitization across Arena, Moxfield, and Archidekt bounded exports, plus line-cap and quantity-ceiling rejections.
   - Lapidary upgrade export bounds (`CompetitiveStrict` guarantees `0` power delta BPS while preserving `CosmeticOnly`; `RoguelikeExtraction` caps at `MAX_ROGUELIKE_UPGRADE_BPS`).
   - Closed-decklist privacy redaction (`HostValidationOnly` and `RevealCommandersOnly`) verifying zero canary leakage while preserving `original_section_counts` and integrity commitments.

## Bugs Uncovered

- None. Note: truncated XML such as `<Deck><unclosed` fails closed with `ImportError::NoCardsFound` (missing `<Deck>` root returns `ImportError::XmlParse`). All audited invariants passed on the existing implementation.

## Verification Summary

- `cargo fmt -p ef-decklist-import -p ef-deck-share-diff-ux -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-decklist-import -p ef-deck-share-diff-ux --all-targets -- -D warnings`: PASS (0 warnings, 0.42s)
- `cargo test -j 2 --offline --locked -p ef-decklist-import -p ef-deck-share-diff-ux --lib --tests`: PASS (`117/117`: `ef-deck-share-diff-ux` `59/59`, `ef-decklist-import` `58/58`)
- `python3 scripts/check_wall.py`: PASS (`3658 file(s) scanned, 0 violations`)
