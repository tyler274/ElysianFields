# G140.196 QA Report: `ef-scryfall-bulk-ingest`

- **Ticket**: `DAB-2534` (`[G140.196]`)
- **Branch**: `feat/g140-scryfall-bulk-ingest-qa` (local commit only; not pushed)
- **Base**: `e9f739e3` (`ef-g63-unified`)
- **Owned Files**:
  - `crates/ef-scryfall-bulk-ingest/tests/g140_scryfall_bulk_ingest_qa_tests.rs`
  - `docs/game/G140_SCRYFALL_BULK_INGEST_QA.md`
- **Source / Cargo / Rules Edits**: None

## Scope & Verification Matrix

| Area | Test | Verified Behavior |
| --- | --- | --- |
| Offline-by-default bulk JSON parsing bounds & conservation | `bulk_json_parsing_bounds_and_conservation` | Pure in-memory ingest (zero network crates in `Cargo.toml`). `clamp_scryfall_chunk_size_pure` enforces `1..=4_096` (`0` -> `1`, `usize::MAX` -> `4_096`). `slice_scryfall_cursor_clamped_pure` handles `total == 0`, `offset > total`, and `usize::MAX` without overflow. `slice_scryfall_cursor_checked_pure` rejects `usize` overflow (`CursorOutOfBounds`). `ScryfallIngestAccounting` uses `u128` summation so `u64::MAX + 1` cannot wrap into false conservation. `validate_ingest_stats_conservation` reconciles both Scryfall and MTGJSON runs. `parse_mana_value_x2` clamps negative values to `0` and huge floats to `u32::MAX`; `parse_rarity` fails closed to `Rarity::Rare`. |
| Malformed card & JSONL rejection | `malformed_card_and_jsonl_rejection_with_ascii_diagnostics` | Rejects invalid JSON syntax (`BulkIngestError::Json`), Scryfall non-array root (`InvalidRoot`), non-object array element (`InvalidRecord` `#1`), missing/blank `name` (`MissingField`), MTGJSON non-object `data` (`InvalidRoot`), non-array/empty/non-object faces (`InvalidRecord`), and corrupt JSONL lines with 1-based `line_number` skipping blank lines. Verifies `display_message()` emits pure ASCII for Unicode card names. |
| Duplicate `oracle_id` & folded-name handling | `duplicate_oracle_id_and_folded_name_handling` | Same folded name (ligature vs ASCII) collapses under `dedupe_by_name: true`, keeping the richer record (or the first record on richness ties). Distinct names sharing the same `oracle_id` are both retained and `get_by_id` returns the first entry. With `dedupe_by_name: false`, duplicate entries are all retained and maps point to the first occurrence. Search edge cases (`limit == 0`, blank prefix/query) return empty slices safely. |
| Determinism & JSONL round-trip | `deterministic_jsonl_roundtrip_and_showcase_invariants` | Repeated ingest runs yield identical `IngestResult` values, `CardDbIndex` JSONL round-trip is byte-identical across serialize/reload/re-serialize, split-face aliases resolve canonically, and `showcase_scryfall_bulk_ingest()` is deterministic across repeated calls (`jsonl_round_trip_ok == true`, `bolt_legal_in_mono_red_commander == true`). |

## Observed Behavior Notes (No `src/` Edits)

- **Deduplication key**: `insert_with_dedupe` (`src/parser.rs`) deduplicates strictly by `fold_card_name(&record.name)`, not by `oracle_id`. Two distinct names carrying the same `oracle_id` are both retained in `records`, while `CardDbIndex::get_by_id` resolves to the first inserted entry (`or_insert`).
- **Filter order**: Non-playable layouts (`token`, `emblem`, etc.) are skipped before `parse_scryfall_card`, so an unnamed token passes when `include_non_playable == false` and fails with `MissingField { field: "name" }` when `include_non_playable == true`.
- **Digest surface**: `ef-scryfall-bulk-ingest` does not expose a standalone hash digest function (FNV-1a/SHA-256). Determinism is verified via exact struct equality and byte-identical JSONL serialization.

## Offline Gate Results

- `cargo fmt -p ef-scryfall-bulk-ingest -- --check`: PASS
- `cargo clippy -j 2 -p ef-scryfall-bulk-ingest --all-targets --offline --locked -- -D warnings`: PASS
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-scryfall-bulk-ingest --offline --locked`: PASS
- `cargo test -j 2 -p ef-scryfall-bulk-ingest --offline --locked`: PASS (37/37: `lib` 0, `bulk_ingest_chunk_and_schema_bounds_tests` 2, `bulk_ingest_tests` 31, `g140_scryfall_bulk_ingest_qa_tests` 4, doc-tests 0)
- `python3 scripts/check_wall.py`: PASS (3173 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn`: 93, `sha256_fn`: 17, `merge_candidates`: 0, direct external deps: 0)
- Clean-room pure-ASCII & gated-token scan on owned files: PASS (`CLEAN_ROOM_PASS`)
