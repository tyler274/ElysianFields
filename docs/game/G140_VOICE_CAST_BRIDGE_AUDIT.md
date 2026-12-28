# G140 Deep Audit: `ef-voice-cast-bridge`

Ticket: `DAB-2874` (`[G140.536]`)
Branch: `feat/g140-voice-cast-bridge-audit` (off `b10e1abd`)
Crate: `crates/ef-voice-cast-bridge`

## Scope

Full security, bounds, overflow/underflow, determinism, `#![forbid(unsafe_code)]`, pure-ASCII, and clean-room audit of all 7 source files in `crates/ef-voice-cast-bridge/src/`:

- `lib.rs`, `manifest.rs`, `subtitles.rs`, `tags.rs`, `commercial_cast_fallback.rs`, `commercial_fallback_and_spoiler_audit.rs`, `bevy_plugin.rs`.

No edits were made to `Cargo.toml`, `Cargo.lock`, rules assets, or any other crate. Zero external dependencies were added. All 4 zero-escape `#[cfg(kani)]` harnesses (`2` in `commercial_cast_fallback.rs`, `2` in `commercial_fallback_and_spoiler_audit.rs`) remain intact.

## Findings and Targeted Fixes

1. **Spoiler Firewall BiDi reversal and uppercase homoglyph bypasses (HIGH)** - `src/commercial_cast_fallback.rs`
   - `scrub_cast_metadata_spoiler` stripped `U+061C` (ALM), `U+200F` (RLM), and `U+202B` (RLE), but `has_bidi` only checked `U+202E | U+2067`, allowing reversed late-book alias leaks past Book 1-4B metadata and subtitle audits.
   - Extended `has_bidi` to cover `0x061C | 0x200F | 0x202B | 0x202E | 0x2067`.
   - Extended `fold_cast_confusable` to fold Cyrillic uppercase `U+041D` and Greek uppercase homoglyphs `U+0397`, `U+0399`, `U+039D`, `U+03A5`, and `U+03A7`.
   - Because `audit_cast_entry_commercial_and_spoiler` and `audit_cast_batch` delegate to `scrub_cast_metadata_spoiler`, subtitle auditing inherits the fix automatically.
2. **Offline asset path validation bypasses via leading whitespace, extra URL schemes, and control chars (HIGH)** - `src/manifest.rs`
   - `validate_offline_asset_path` previously checked `path.starts_with('/')`, Windows drive letters, backslashes, and `..` on the raw untrimmed string (allowing `"  /etc/passwd"`, `"  C:\\..."`, or `"  ../escape"`), only matched 6 hardcoded URL schemes, and did not reject ASCII control characters (`\r`, `\n`, `\t`).
   - Updated checks to validate on `trimmed`, reject any `://` scheme and `data:` URIs, and reject ASCII control bytes (`< 0x20 || == 0x7f`).
3. **Tag marker strictness and saturating substitution counts (MEDIUM)** - `src/tags.rs`
   - Restricted `[pause:<ms>ms]` parsing to non-empty ASCII digits so signed strings such as `[pause:+250ms]` are rejected.
   - Switched lexicon substitution occurrence counters in `PronunciationLexicon::apply` and `format_tagged_line` to `saturating_add`.
4. **Pure-ASCII cleanup (LOW)** - `src/bevy_plugin.rs`
   - Replaced `U+2014` em dash in a doc comment with ASCII `-` so all 7 `src/*.rs` files are 100% pure ASCII.

## Notes

- In `src/subtitles.rs`, `build_subtitle_timeline` uses saturating addition up to `u64::MAX`; at exact `u64::MAX`, `end_ms == start_ms` is caught fail-closed by `validate_subtitle_timeline`.
- Feature-gated `src/bevy_plugin.rs` (disabled under default features) retains `resolved_cues: Vec<ResolvedVoiceCue>` unbounded history; left untouched behaviorally to avoid uncompiled feature-gated changes.

## Regression Tests Added

Added `crates/ef-voice-cast-bridge/tests/g140_voice_cast_bridge_audit_tests.rs` (3 tests, `#![forbid(unsafe_code)]`):

- `spoiler_firewall_blocks_alm_rlm_rle_bidi_and_uppercase_homoglyphs`
- `asset_path_validation_blocks_whitespace_abs_drive_control_and_schemes`
- `pause_marker_rejects_signed_or_non_digit_values`

## Verification

All offline gates passed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-voice-cast-bridge -- --check`: PASS
- `cargo clippy -j 2 -p ef-voice-cast-bridge --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 -p ef-voice-cast-bridge --lib --tests --offline --locked`: PASS (`26/26`: lib 0, `bevy_plugin_tests` 0, `commercial_cast_fallback_tests` 2, `commercial_fallback_and_spoiler_audit_tests` 2, `g140_voice_cast_bridge_audit_tests` 3, `g140_voice_cast_bridge_qa_tests` 3, `voice_bridge` 16)
- `python3 scripts/check_wall.py`: PASS (`3482 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`DRY Ratchet: PASS`, `Merge Candidates (0)`, `Direct External Deps: 0`, `fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`)
- Clean-room & pure-ASCII scan: PASS (0 non-ASCII, 0 host paths, 0 proof assumption escapes, 0 ticket IDs in `crates/`, 0 gated v4.x tokens, 0 attribution markers).
