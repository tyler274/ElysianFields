# G140 Audit Report: `ef-mtg-catalog-scale`

## Scope

Audited all 7 source files under `crates/ef-mtg-catalog-scale/src/`:

- `lib.rs`
- `catalog_shard_and_lookup_bounds.rs`
- `outliers.rs`
- `ratchet.rs`
- `audit.rs`
- `generator.rs`
- `streaming.rs`

Baseline invariants verified: `#![forbid(unsafe_code)]` at crate root, zero `unsafe` blocks, zero production `unwrap()`/`expect()`/`panic!`, and both zero-escape Kani proof harnesses in `catalog_shard_and_lookup_bounds.rs` preserved intact.

## Findings and Remediations

1. **HIGH -- Unbounded nesting depth, mismatched delimiters, and unbounded buffering in `streaming.rs`**
   - Issue: `read_json_array_raw` and `skip_json_value` tracked container depth with a single integer counter (accepting mismatched `[}` / `{]`) and had no nesting-depth cap. `read_json_string_raw` and `read_json_array_raw` also buffered arbitrarily large strings/arrays without byte limits.
   - Fix: Added `MAX_STREAM_NESTING_DEPTH = 64`, `MAX_STREAM_STRING_BYTES = 1 MiB`, and `MAX_STREAM_ENTRY_BYTES = 4 MiB`, shared `push_expected_closer` / `pop_matching_closer` delimiter-stack helpers, and `push_bounded_byte`. Both `read_json_array_raw` and `skip_json_value` now reject mismatched delimiters and excessive nesting depth fail-closed; string/array buffers enforce byte caps. Switched `cards_read` and `faces_read` increments to `saturating_add`.

2. **MEDIUM -- Unbounded `chunk_size` and `chunk_digests` preallocation in `audit.rs`**
   - Issue: `run_catalog_scale_audit` used `chunk_size.max(1)` (ignoring `MAX_LOOKUP_PAGE_LEN = 4_096`) and preallocated `Vec::with_capacity(total_cards.div_ceil(effective_chunk))` without a ceiling.
   - Fix: Clamped `effective_chunk` to `1..=MAX_LOOKUP_PAGE_LEN` and capped initial `chunk_digests` preallocation at `1_024` entries.

3. **LOW -- Non-ASCII comments and runtime literals in `generator.rs`**
   - Issue: Comments contained `U+2013`/`U+2014` dashes and template `type_line`/`oracle_text` literals contained literal `U+2014` em-dashes.
   - Fix: Replaced comment dashes with ASCII `-` and escaped runtime em-dashes as `\u{2014}` (bit-identical runtime strings/digests); all 7 `src/*.rs` files are now strictly pure ASCII.

## Verification

Added regression suite `crates/ef-mtg-catalog-scale/tests/g140_mtg_catalog_scale_audit_tests.rs` (4 tests) and verified offline with `cargo fmt --check`, `cargo clippy --lib --tests --offline --locked -- -D warnings`, `cargo test --lib --tests --offline --locked`, `scripts/check_wall.py`, `scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`, and clean-room ASCII scans.
