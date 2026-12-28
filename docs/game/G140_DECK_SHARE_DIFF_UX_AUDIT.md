# G140 Audit Report: `ef-deck-share-diff-ux`

## Scope
- Crate: `crates/ef-deck-share-diff-ux`
- Base commit: `7035819e`
- Files modified:
  - `crates/ef-deck-share-diff-ux/src/codec.rs`
  - `crates/ef-deck-share-diff-ux/src/deck_diff_conservation_and_export_bounds.rs`
  - `crates/ef-deck-share-diff-ux/src/diff.rs`
  - `crates/ef-deck-share-diff-ux/src/privacy_and_lapidary_export.rs`
  - `crates/ef-deck-share-diff-ux/tests/g140_deck_share_diff_ux_audit_tests.rs`
  - `docs/game/G140_DECK_SHARE_DIFF_UX_AUDIT.md`
- Unchanged: `Cargo.toml`, `Cargo.lock`, rules corpus, `src/base32.rs`, `src/crc32.rs`, `src/digest.rs`, `src/error.rs`, `src/lib.rs`, `src/showcase.rs`, `src/types.rs`.

## Findings & Fixes

### 1. Deferred line-cap and entry-cap checks allowed excess allocation (`src/deck_diff_conservation_and_export_bounds.rs`, `src/codec.rs`)
- **Severity**: Medium-High (OOM / DoS)
- `format_bounded_deck_export` formatted and pushed every line of a section before checking `lines.len() > cap`, and buffered all entries into `grouped` before checking `cap`.
- `canonicalize_deck` inserted every distinct card into `BTreeMap` before checking `merged.len() > MAX_ENTRIES`.
- **Fix**: Enforced `non_maybe_entries > cap` during grouping and `lines.len() >= cap` before pushing each header/entry line in `format_bounded_deck_export` (preserving exact `ExportLineCapExceeded` counts for boundary inputs), and failed fast in `canonicalize_deck` when `!merged.contains_key(&key) && merged.len() >= MAX_ENTRIES`. Also switched delta subtractions in `compute_symmetric_deck_diff` to `saturating_sub`.

### 2. Privacy text exports lacked control/bidi/markup sanitization & forged `to_section` guard (`src/privacy_and_lapidary_export.rs`)
- **Severity**: Medium (injection / privacy defense-in-depth)
- `format_privacy_deck_text` and `format_deck_delta_text` emitted raw card names after whitespace collapsing, allowing ANSI escapes, control bytes, bidi overrides, non-ASCII, and markup delimiters (`<`, `>`, `"`, `\`) into plain-text Arena/Moxfield/Archidekt exports.
- `row_allowed_under_privacy` checked `row.section` and `row.from_section` under `RevealCommandersOnly`, but did not also verify `row.to_section`.
- `decode_privacy_share_code` deferred `commander_color_identity` reserved-bit validation until inner `decode_share_code`.
- **Fix**: Shared `pub(crate) fn sanitize_export_name_with_limit` from `deck_diff_conservation_and_export_bounds.rs` and applied it at `MAX_CARD_NAME_BYTES` in `format_privacy_deck_text` and `format_delta_row`; verified `row.to_section` in `row_allowed_under_privacy`; checked `COLOR_IDENTITY_VALID_MASK` immediately after reading `commander_color_identity` in `decode_privacy_share_code`.

### 3. Narrowing casts replaced with checked conversions (`src/diff.rs`)
- **Severity**: Low (hygiene)
- Replaced `idx as u32` (`line_number`) and `(scaled / count) as u32` (`avg_mv_x100`) with `u32::try_from(...).unwrap_or(u32::MAX)`.

## Invariants & Non-Findings
- `#![forbid(unsafe_code)]` enforced at crate root `src/lib.rs` and new audit test file.
- Pure ASCII across all `src/*.rs` files, zero floats (`f32`/`f64`), zero production `.unwrap()`/`.expect()`/`panic!`.
- Reuses `ef_core::digest::fnv1a_64` via `src/digest.rs` (zero new duplicate hash/PRNG helpers).
- All 4 zero-escape `#[cfg(kani)]` harnesses intact (2 in `src/deck_diff_conservation_and_export_bounds.rs`, 2 in `src/privacy_and_lapidary_export.rs`).
- `src/base32.rs`, `src/crc32.rs`, and `ByteCursor::read_varint` shift bounds verified safe.
- Zero machine-local absolute paths, zero `DAB-` tokens in `crates/`, zero literal gated v4.x tokens.

## Verification
Run offline inside `nix develop`:
- `cargo fmt -p ef-deck-share-diff-ux -- --check`
- `CARGO_BUILD_JOBS=2 cargo clippy -j 2 -p ef-deck-share-diff-ux --lib --tests --offline --locked -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo test -j 2 -p ef-deck-share-diff-ux --lib --test g140_deck_share_diff_ux_audit_tests --test g140_deck_share_diff_ux_qa_tests --test deck_diff_conservation_and_export_bounds_tests --test privacy_and_lapidary_export_tests --test share_diff_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room ASCII and hygiene scan on all touched files.
