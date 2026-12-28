# G142.34 MTG Bulk and Scryfall Bulk Ingest QA Report

## Scope

Offline adversarial QA suites added without runtime, `Cargo.toml`, or `Cargo.lock` modifications:

- `crates/ef-mtg-bulk/tests/g142_mtg_bulk_scale_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests)
- `crates/ef-scryfall-bulk-ingest/tests/g142_scryfall_ingest_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests)

## Verified Invariants

### `ef-mtg-bulk` (17/17 tests passing)

- **Chunk slicing bounds and exact disposition accounting**: `clamp_bulk_chunk_size_pure` clamps into `1..=4_096` (`MIN_BULK_CHUNK_SIZE..=MAX_BULK_CHUNK_SIZE`); `slice_bulk_catalog_chunk_pure` handles `usize::MAX` offsets/lengths without overflow; `slice_chunk_checked_pure` rejects `usize::MAX + 1` and out-of-range slices (`ChunkOutOfBounds`); `BulkChunkAccounting::step_checked` conserves `processed + skipped + rejected == submitted` and rejects `u32::MAX` overflow (`CounterOverflow`).
- **Deterministic synthetic scale campaigns**: `run_bulk_atomic_campaign` clamps `lane_count = usize::MAX` safely, produces identical `campaign_hash` and `worklist_hash` on repeated runs, conserves `auto_complete_count + partial_assist_count + manual_swarm_count == total_cards`, keeps `manual_swarm_pct` within `0.0..=100.0`, and deterministically updates `campaign_hash` when batch framing changes.
- **Fail-closed ratchet and malformed JSON guards**: `CoverageRatchetBaseline` fails closed via `enforce_ratchet` (`RatchetViolation`) on `f32::NAN`, `f32::INFINITY`, `f32::NEG_INFINITY`, and unmet coverage/auto-synthesis/manual-swarm thresholds; malformed `BulkImportConfig` / `CoverageRatchetBaseline` JSON fails deserialization cleanly.

### `ef-scryfall-bulk-ingest` (45/45 tests passing)

- **Unicode folding, pure-ASCII display text, and slug normalization**: `ascii_display_text`, `fold_card_name`, and `slugify_card_id` transliterate Latin ligatures/diacritics, normalize smart quotes/dashes/whitespace, and return strictly ASCII output (`"Jace, the Mind Sculptor"` -> `"card-jace-the-mind-sculptor"`, `"Fire // Ice"` -> `"card-fire-ice"`).
- **Split/DFC aliases, duplicate IDs, prefix dedup, and fuzzy limits**: `CardDbIndex` resolves split card face aliases (`"Fire"`, `"ice"` -> `"Fire // Ice"`), retains the first indexed entry on duplicate `id` values inside `id_map`, deduplicates alias hits in `search_prefix`, guards `did_you_mean` against queries above `256` chars and `limit == 0`, recovers typos (`"saence"` -> `"Seance"`), and round-trips through JSONL losslessly.
- **Malformed JSON/JSONL, mana/rarity parsing, and showcase determinism**: `parse_mana_value_x2` handles negative (`0`), half-mana (`0.5 -> 1`, `3.5 -> 7`), missing (`0`), and huge overflow (`u32::MAX`); `parse_rarity` fails closed to `Rarity::Rare`; `parse_mana_pips` terminates safely on unclosed `{`; invalid root `{}` and oversized JSONL (`> MAX_BULK_JSON_BYTES`) return `InvalidRoot`; corrupt JSONL lines return `JsonlLine`; `showcase_scryfall_bulk_ingest` and `showcase_scryfall_bulk_ingest_json` are deterministic and pure ASCII.

## Non-Blocking Notes

1. **Unicode escapes in `archetype_100_atomic_json()` (`ef-mtg-bulk`)**: the embedded fixture intentionally preserves Unicode runtime card text escapes (verified by `g140_mtg_bulk_audit_tests::archetype_corpus_json_preserves_unicode_runtime_escapes`).
2. **Duplicate IDs in `CardDbIndex::from_records` (`ef-scryfall-bulk-ingest`)**: `records` retains all supplied entries while `id_map` uses `entry().or_insert(idx)`, mapping lookups deterministically to the first entry carrying that ID.
3. **Local FNV-1a struct (`ef-mtg-bulk`)**: `ef-mtg-bulk/src/campaign.rs` keeps a private `Fnv1a64` helper (Phase 2 consolidation candidate).

## Verification

Offline commands executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-mtg-bulk -p ef-scryfall-bulk-ingest -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-mtg-bulk -p ef-scryfall-bulk-ingest --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-mtg-bulk -p ef-scryfall-bulk-ingest --lib --tests`: PASS (`62/62`)
  - `ef-mtg-bulk` (`17/17`): lib `0`, `bulk_catalog_index_and_chunk_bounds_tests` `2`, `g140_mtg_bulk_audit_tests` `4`, `g140_mtg_bulk_qa_tests` `3`, `g142_mtg_bulk_scale_qa` `3`, `mtg_bulk` `5`
  - `ef-scryfall-bulk-ingest` (`45/45`): lib `0`, `bulk_ingest_chunk_and_schema_bounds_tests` `2`, `bulk_ingest_tests` `31`, `g140_scryfall_bulk_ingest_audit_tests` `3`, `g140_scryfall_bulk_ingest_qa_tests` `4`, `g141_scryfall_ingest_qa` `2`, `g142_scryfall_ingest_qa` `3`
- `python3 scripts/check_wall.py`: PASS (`3658 file(s) scanned, 0 violations`)
