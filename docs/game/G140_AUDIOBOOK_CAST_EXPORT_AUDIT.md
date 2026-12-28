# G140.395 Audit: `ef-audiobook-cast-export`

- Scope: `crates/ef-audiobook-cast-export/src/` (branch `feat/g140-audiobook-cast-export-audit` off `0f2262b9`)
- Dependencies / rules: zero `Cargo.toml` / `Cargo.lock` / rules edits; zero new duplicate hash helpers.
- Canonical narrator lock preserved: `00613a3b-6460-4b4c-81df-13b06418310e` (`Aha \u{00b7} Calibre narrator`).

## Findings and Fixes

1. **Duplicate narrator entry bypass (`crates/ef-audiobook-cast-export/src/licensing.rs`)**
   - Hardened `validate_narrator_lock` to reject duplicate entries carrying `id == "narrator"` (previously `.find(...)` validated only the first matching entry and ignored subsequent rogue entries).
   - Escaped the middle dot in `CANONICAL_NARRATOR_NAME` as `\u{00b7}` and normalized doc comments to ASCII `-` (runtime string value unchanged).
2. **Snapshot manifest validation & Commercial leak defense (`crates/ef-audiobook-cast-export/src/snapshot.rs`)**
   - Hardened `StudioSnapshotV1::validate` to:
     - reject duplicate `speaker_id` entries in `cast_manifest`,
     - reject unsafe `offline_asset_path` values containing `..` traversal segments (split on `/` and `\`), ASCII control bytes, protocol-relative `//`, or `<scheme>://` prefixes,
     - verify every `chapter_cues` entry references a known `cast_manifest` speaker and matches its licensing-resolved `voice_id` (prevents deserialized cues from leaking cloned UUIDs under `Commercial`),
     - enforce finite `stereo_pan` within `[-1.0, 1.0]`,
     - enforce `stem.end_ms > stem.start_ms`, finite `duck_db <= 0.0`, and finite `duck_linear_gain` within `[0.0, 1.0]` across `stem_track_cues`.
   - Switched `tag_ms` sum in `estimate_cue_duration_ms` to `saturating_add`.
   - Normalized doc comments to pure ASCII.
3. **Panic-free digest preview slicing (`crates/ef-audiobook-cast-export/src/report.rs`)**
   - Replaced unchecked `&manifest_sha256[..12]` slices with `.get(..12).unwrap_or(...)` so short/malformed digests cannot panic during diagnostic formatting.
4. **Pure-ASCII source hygiene (`crates/ef-audiobook-cast-export/src/lexicon.rs`)**
   - Escaped IPA phonetic strings and the curly apostrophe suffix as `\u{...}` sequences so all 7 `src/*.rs` files are 100% pure ASCII with bit-identical runtime strings.
5. **Verified clean invariants**
   - Crate-root `#![forbid(unsafe_code)]` present in `src/lib.rs`.
   - Zero-escape `#[cfg(kani)]` harnesses in `src/voice_profile_commercial_gate_and_cue_bounds.rs` (2) remain intact.

## Tests Added

- `crates/ef-audiobook-cast-export/tests/g140_audiobook_cast_export_audit_tests.rs` (3 tests):
  - `narrator_lock_rejects_duplicate_narrator_entries`
  - `snapshot_validate_blocks_cue_voice_leak_traversal_and_non_finite_fields`
  - `canonical_narrator_and_lexicon_preserve_exact_unicode_values`

## Offline Verification Gates

Executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:
- `cargo fmt -p ef-audiobook-cast-export -- --check`: PASS
- `cargo clippy -j 2 -p ef-audiobook-cast-export --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 5.02s)
- `cargo test -j 2 -p ef-audiobook-cast-export --lib --test g140_audiobook_cast_export_audit_tests --test g140_audiobook_cast_export_qa_tests --test voice_profile_commercial_gate_and_cue_bounds_tests --test audiobook_cast_export_tests --offline --locked`: PASS (29/29: lib 0/0 [0.00s], `audiobook_cast_export_tests` 21/21 [0.03s], `g140_audiobook_cast_export_audit_tests` 3/3 [0.01s], `g140_audiobook_cast_export_qa_tests` 3/3 [0.01s], `voice_profile_commercial_gate_and_cue_bounds_tests` 2/2 [0.00s]; build 12.39s)
- `python3 scripts/check_wall.py`: PASS (`3338 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`, `fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`)
