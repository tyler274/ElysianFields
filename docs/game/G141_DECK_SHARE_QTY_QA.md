# G141.84 QA Report: Deck Share Quantity Ceiling Alignment

## Scope

- Crate updated and tested: `crates/ef-deck-share-diff-ux`
  - `src/deck_diff_conservation_and_export_bounds.rs`
  - `tests/g141_deck_share_qa.rs`
  - `tests/g141_deck_share_qty_qa.rs`
- Zero `Cargo.toml` or `Cargo.lock` edits.

## Root Cause & Alignment

- Workspace `ef-commander-deck-compiler::MAX_CARD_QUANTITY_PER_LINE` and `ef-deck-share-diff-ux::codec::MAX_CARD_QUANTITY` both enforce `250`, whereas `MAX_EXPORT_CARD_QTY` in `deck_diff_conservation_and_export_bounds.rs` was previously hardcoded to `99`.
- That mismatch rejected valid canonical/compiled entries in `100..=250` during symmetric diffing and bounded exports.
- Aligned `MAX_EXPORT_CARD_QTY` directly to `crate::codec::MAX_CARD_QUANTITY` (`250`) so codec, diff, and Arena/Moxfield/Archidekt export round-trips share one fail-closed ceiling with zero silent truncation.

## Verified Invariants

- `MAX_CARD_QUANTITY == MAX_EXPORT_CARD_QTY == 250`.
- Entries with quantity `250` round-trip losslessly across `canonicalize_deck`, `encode_share_code`, `decode_share_code`, `compute_symmetric_deck_diff`, and `format_bounded_deck_export` (Arena, Moxfield, Archidekt).
- Quantities `0` and `251` (`MAX_CARD_QUANTITY + 1`) fail closed across codec, diff, and export.
- A 3-digit quantity (`250`) paired with a maximum-length sanitized card name stays within `MAX_EXPORT_LINE_BYTES` (`128`).

## Verification

Offline gates executed inside `nix develop`:
- `cargo fmt -p ef-deck-share-diff-ux -- --check`
- `cargo clippy -j 2 --offline --locked -p ef-deck-share-diff-ux --all-targets -- -D warnings`
- `cargo test -j 2 --offline --locked -p ef-deck-share-diff-ux --lib --tests`
- `python3 scripts/check_wall.py`
- Pure-ASCII and clean-room scan over all 4 touched files.
