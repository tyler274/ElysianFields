# G140 Wiki Voice Catalog Audit

Crate: `crates/ef-wiki-voice-catalog`
Scope: `src/`, `tests/g140_wiki_voice_catalog_audit_tests.rs`, `docs/game/G140_WIKI_VOICE_CATALOG_AUDIT.md`
Base commit: `21510c77`

## Findings and Fixes

1. **Bounded CLI manifest reads (`src/main.rs`)**:
   - Added `MAX_MANIFEST_FILE_BYTES = 16 MiB` and `read_bounded_file` (checks `metadata.len()` fail-closed and reads at most `MAX_MANIFEST_FILE_BYTES + 1` bytes via `Read::take` to prevent TOCTOU oversized reads).
   - Replaced unbounded `fs::read_to_string(&manifest)` in both `Audit` and `AuditHsrManifest`.
2. **Spoiler-firewall obfuscation hardening (`src/hsr_manifest_bridge.rs`)**:
   - Updated `contains_spoiler_token` to strip invisible Unicode zero-width and BiDi format characters (`U+00AD`, `U+061C`, `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060`, `U+2066..=U+2069`, `U+FEFF`) before matching `FORBIDDEN_SPOILER_BYTES`.
   - Updated `sanitize_text` to fall back to `[REDACTED]` when `contains_spoiler_token` detects an obfuscated hit not matched by the contiguous byte window.
3. **Commercial licensing route SSOT (`src/voice_licensing_and_fallback.rs`)**:
   - Derived `used_fallback` in `resolve_licensed_voice_route` directly from `matches!(flags.fallback_route, FallbackRouteKind::CanonicalNarrator)` so tampered `WikiCloned` entries with `non_commercial_only: false` still fail closed to `COMMERCIAL_FALLBACK_NARRATOR_UUID` under `DistributionProfile::Commercial`.
4. **Percent-encoded traversal check (`src/sources.rs`)**:
   - Rejected case-insensitive `%2e%2e` inside `validate_character_name` alongside literal `..`.
5. **Saturating arithmetic hardening (`src/catalog.rs`, `src/hsr_manifest_bridge.rs`)**:
   - Switched audit counters and YAML line numbering to `saturating_add`.
6. **Preserved invariants**:
   - Crate-root `#![forbid(unsafe_code)]`, 100% pure ASCII across all `src/*.rs`, `ef_core::digest` reuse, and both unconditional zero-escape `#[cfg(kani)]` harnesses in `src/voice_licensing_and_fallback.rs` remain intact.

## Tests Added

`crates/ef-wiki-voice-catalog/tests/g140_wiki_voice_catalog_audit_tests.rs` (3 tests):
- `spoiler_firewall_catches_zero_width_and_bidi_split_tokens`
- `commercial_route_fails_closed_even_when_flag_tampered_false`
- `harvest_planner_rejects_percent_encoded_traversal`

## Verification

- `cargo fmt -p ef-wiki-voice-catalog -- --check`: PASS
- `cargo clippy -j 2 -p ef-wiki-voice-catalog --lib --tests --offline --locked -- -D warnings`: PASS
- `cargo test -j 2 -p ef-wiki-voice-catalog --lib --tests --offline --locked`: 23 passed, 0 failed (`0` lib, `0` bin, `3` `g140_wiki_voice_catalog_audit_tests`, `3` `g140_wiki_voice_catalog_qa_tests`, `7` `hsr_manifest_audit_tests`, `2` `voice_licensing_and_fallback_tests`, `8` `wiki_voice_catalog_tests`)
- `python3 scripts/check_wall.py`: 3484 files scanned, 0 violations
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`, `merge_candidates=0`, `Direct External Deps=0`)
