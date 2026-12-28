# `ef-patient-bank` Deep Security, Bounds, and Determinism Audit

## Scope

- Crate: `crates/ef-patient-bank`
- Audited source files: `src/lib.rs`, `src/fhir.rs`, `src/generator.rs`, `src/loader.rs`
- Existing DRY reuse verified: `ef_core::prng::SplitMix64` and `ef_core::digest::sha256_hex`.

## Findings and Fixes

1. **Missing `#![forbid(unsafe_code)]` (`src/lib.rs`)**:
   - Added crate-root `#![forbid(unsafe_code)]`.
2. **Unverified calendar digest, unverified `bank_sha256`, and `NaN` physiological bypass (`src/loader.rs`)**:
   - `validate_rendered_bank` checked individual `patients/<id>.json` digests, but skipped verifying `calendar/appointments.json` against `bank.calendar` and skipped recomputing `bank.manifest.bank_sha256`.
   - `validate_rendered_bank` also used `s <= d`, `a1c < 6.5`, and `a1c >= 6.5`, all of which evaluate to `false` for `NaN`.
   - Fix: verify both `calendar/appointments.json` and `manifest.json` (`bank_sha256`), reject non-finite `sbp`/`dbp`/`hba1c` values, and switch note-byte/tier counters to `saturating_add`.
3. **Stale manifest digest trusted on runtime import (`src/loader.rs`)**:
   - `RuntimeBankLoader::import_rendered_bank` preferred `bank.manifest.file_digests` over hashing the actual bundle bytes, allowing in-memory bundle mutations with a stale manifest to be misreported as `unchanged_records`.
   - Fix: compute `sha256_hex` directly from the serialized bundle payload during import and use `saturating_add` on import counters.
4. **Lab-range `NaN`/inverted bounds and duplicate condition index entries (`src/loader.rs`)**:
   - Guarded `patients_by_lab_range` against non-finite or inverted `[min, max]` bounds and non-finite observation values; deduplicated consecutive `patient_id` entries in `condition_index` during `rebuild_indexes`.
5. **Unbounded PDF page extraction and `range_usize` overflow guard (`src/fhir.rs`, `src/generator.rs`)**:
   - Added `MAX_PDF_EXTRACTED_PAGES` (`10_000`) cap in `extract_pdf_pages`.
   - Guarded `SplitMixRangeExt::range_usize` against `(max_inclusive - min) + 1` overflow when `min == 0 && max_inclusive == usize::MAX` without altering normal-range cohort output.
6. **Non-ASCII doc/comment cleanup (`src/{fhir,generator,loader}.rs`, `tests/scn_m3_0016_patient_bank_and_semantic_retrieval.rs`)**:
   - Replaced 6 `U+00A7` glyphs with pure ASCII `sec.`.

## Verification

- `cargo fmt -p ef-patient-bank -- --check`: PASS
- `cargo clippy -j 2 -p ef-patient-bank --lib --tests --offline --locked -- -D warnings`: PASS (1.26s)
- `cargo test -j 2 -p ef-patient-bank --lib --tests --offline --locked`: PASS (`4/4`: 0 lib, 3 `g140_patient_bank_audit_tests`, 1 `scn_m3_0016_patient_bank_and_semantic_retrieval`)
- `python3 scripts/check_wall.py`: PASS (`3497` file(s) scanned, `0` violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `direct_external_deps=0`)
- Clean-room scan: `CLEAN_ROOM_DIFF_OK files=7 src_checked=4 escapes=0`
