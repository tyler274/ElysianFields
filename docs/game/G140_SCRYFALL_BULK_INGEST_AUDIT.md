# G140 Audit Report: `ef-scryfall-bulk-ingest`

## Scope
- Crate: `crates/ef-scryfall-bulk-ingest`
- Base commit: `25318374`
- Files modified:
  - `crates/ef-scryfall-bulk-ingest/src/lib.rs`
  - `crates/ef-scryfall-bulk-ingest/src/parser.rs`
  - `crates/ef-scryfall-bulk-ingest/src/index.rs`
  - `crates/ef-scryfall-bulk-ingest/src/normalize.rs`
  - `crates/ef-scryfall-bulk-ingest/tests/g140_scryfall_bulk_ingest_audit_tests.rs`
  - `docs/game/G140_SCRYFALL_BULK_INGEST_AUDIT.md`
- Unchanged: `Cargo.toml`, `Cargo.lock`, rules corpus, `src/bulk_ingest_chunk_and_schema_bounds.rs`, `src/showcase.rs`, `src/types.rs`.

## Findings & Fixes

### 1. Unbounded bulk JSON and JSONL payload sizes (`src/parser.rs`, `src/index.rs`, `src/lib.rs`)
- **Severity**: High (DoS / memory exhaustion)
- `ingest_scryfall_json_with_options`, `ingest_mtgjson_atomic_with_options`, and `CardDbIndex::from_jsonl` passed arbitrarily large strings directly into `serde_json::from_str`.
- **Fix**: Added and re-exported `MAX_BULK_JSON_BYTES = 256 * 1024 * 1024` and rejected oversized inputs fail-closed with `BulkIngestError::InvalidRoot`. Switched `skipped_non_playable`, `skipped_duplicates`, `line_number`, and `prefix_keys` capacity math to saturating ops.

### 2. Oversized fuzzy Levenshtein query guard (`src/index.rs`)
- **Severity**: Medium (CPU/allocation DoS)
- `CardDbIndex::did_you_mean` passed arbitrarily long queries into `O(|q| * |k|)` Unicode Levenshtein distance calculation.
- **Fix**: Added `MAX_FUZZY_QUERY_CHARS = 256` returning an empty suggestion list for oversized queries.

### 3. Pure-ASCII source cleanup and saturating pip counts (`src/normalize.rs`)
- **Severity**: Low (clean-room and overflow hygiene)
- Escaped all 99 non-ASCII char literals in `fold_card_name` and `fold_char_ascii` as `\u{...}` so all 7 `src/*.rs` files are strictly pure ASCII with bit-identical runtime behavior.
- Switched mana pip accumulation in `parse_mana_pips` to `saturating_add(1)`.

## Invariants & Non-Findings
- Crate-root `#![forbid(unsafe_code)]` already present in `src/lib.rs`.
- Both unconditional zero-escape `#[cfg(kani)]` harnesses in `src/bulk_ingest_chunk_and_schema_bounds.rs` remain intact (`SCRYFALL_BOUNDS_KANI_HARNESS_COUNT = 2`).
- Zero machine-local absolute paths, zero `DAB-` tokens in `crates/`, zero literal gated v4.x tokens.

## Verification
Run offline inside `nix develop`:
- `cargo fmt -p ef-scryfall-bulk-ingest -- --check`
- `CARGO_BUILD_JOBS=2 cargo clippy -j 2 -p ef-scryfall-bulk-ingest --lib --tests --offline --locked -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo test -j 2 -p ef-scryfall-bulk-ingest --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room ASCII and hygiene scan on all `src/*.rs`, new test file, and audit doc.
