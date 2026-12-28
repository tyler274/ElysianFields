# G141.70 Set Ingest CLI & MTG Card Factory QA

Crates:
- `crates/ef-set-ingest-cli` (`tests/g141_set_ingest_cli_qa.rs`)
- `crates/ef-mtg-card-factory` (`tests/g141_card_factory_qa.rs`)

## Verified Invariants

### `ef-set-ingest-cli`
1. **Plan, config, checkpoint & JSON guards (`checkpoint.rs`, `orchestrator.rs`, `manifest_entry_and_collector_bounds.rs`)**:
   - `IngestBatchConfig::default()` sets `max_sets_per_run = 4`, `ratchet_min_coverage_pct = 50.0`, and `verify_lfs_delta = true`.
   - `SetIngestCheckpoint::validate()` rejects empty set codes, tampered digests, non-finite/out-of-range `coverage_pct`, `cards_processed > cards_total`, `Pending` with non-zero progress, and `Completed` with partial progress.
   - Malformed JSON inputs for `IngestBatchConfig`, `MultiSetIngestPlan`, `SetIngestCheckpoint`, and `IngestManifestEntry` fail closed.
   - `ingest_manifest_entries_bounded` enforces `collector_total` in `1..=MAX_SET_COLLECTOR_TOTAL`, `max_entries` in `1..=MAX_MANIFEST_ENTRIES_CAP`, duplicate rejection across both `card_id` and `collector_number`, and exact `u64` conservation (`accepted + rejected + skipped_duplicates == total_entries`).
2. **Resumable retry after ratchet failure & slug handling (`orchestrator.rs`)**:
   - A `RatchetFailed` checkpoint with valid digest remains valid for diagnostics and cleanly resumes from `resume_from_index = 0` when retried with a passing ratchet floor.
   - Special-character set codes (`"_"`, `"A/B"`) and synthetic corpus batches (`> 12` cards) execute cleanly offline with deterministic `lfs_index_hash` values.
3. **Showcase determinism & spoiler-firewall check (`lib.rs`)**:
   - `run_multi_set_ingest_showcase()` is deterministic across repeated invocations, serializes to pure ASCII, contains no local filesystem paths, and contains no gated v4.x token.

### `ef-mtg-card-factory`
1. **Edge-case, malformed & outlier blueprints (`compiler.rs`, `worklist.rs`)**:
   - `Fortification`, `Adventure`, core primitive gaps (`control target player`, `end the turn`), and exotic mechanics (`outside the game`, `roll a d20`, `sticker`, `ante`) compile deterministically and route to expected `OutlierPriority` tiers.
   - Blank blueprints emit `test_card_unnamed` without panicking; malformed mana cost / non-numeric loyalty strings compile safely and round-trip via `serde_json`.
2. **Metadata invariants, multi-face assembly & hash sensitivity (`compiler.rs`, `lib.rs`)**:
   - All 12 `MechanicBindingKind::ALL` variants carry unique ASCII labels, `CR `-prefixed citations, and `ef-mtg-`-prefixed crate suggestions; `OutlierPriority` orders strictly `P0 < P1 < P2 < P3`.
   - `CardBlueprintInput::from_raw_import` skips whitespace-only face oracle text, aggregates keywords across faces, and sets `has_back_face` accurately.
   - `report_hash` reacts to `card_name` and `set_code` mutations.
3. **Showcase spoiler-firewall & bounds errors (`card_factory_stat_and_mana_bounds.rs`)**:
   - `canonical_showcase_batch()` and `compile_universal_card_batch_showcase()` contain no local filesystem paths or gated v4.x tokens.
   - `validate_mana_pip_breakdown` and `validate_creature_stats` emit exact typed mismatch/bounds errors.

## Gaps & Observations (Zero Fabricated Claims)

1. `ef-set-ingest-cli` has no `src/main.rs` binary CLI arg parser; it is a pure library API (`MultiSetIngestPlan`, `IngestBatchConfig`, `run_multi_set_ingest_plan`).
2. Neither `ef-set-ingest-cli` nor `ef-mtg-card-factory` enforces a runtime spoiler-firewall filter on arbitrary caller-supplied strings; only the static showcase outputs were verified free of the gated v4.x token.
3. Both crates maintain separate local FNV-1a 64-bit hashers (`CheckpointHasher` in `ef-set-ingest-cli/src/checkpoint.rs` and `compute_batch_hash` in `ef-mtg-card-factory/src/compiler.rs`) with different domain framing.
4. `sanitize_set_slug` in `ef-set-ingest-cli/src/orchestrator.rs` maps non-alphanumeric characters to `-`, so distinct set codes like `"A/B"` and `"A-B"` normalize to the same slug `"a-b"`.

## Verification Results

- `cargo fmt -p ef-set-ingest-cli -p ef-mtg-card-factory -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-set-ingest-cli -p ef-mtg-card-factory --all-targets -- -D warnings`: PASS (0 warnings, 3.17s)
- `cargo test -j 2 --offline --locked -p ef-set-ingest-cli -p ef-mtg-card-factory --lib --tests`: PASS (55/55: `ef-set-ingest-cli` 27/27, `ef-mtg-card-factory` 28/28)
- `python3 scripts/check_wall.py`: PASS (3597 file(s) scanned, 0 violations)
