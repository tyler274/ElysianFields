# G140.191 QA: `ef-wiki-voice-catalog`

Clean-room integration QA suite verifying offline voice catalog schema bounds,
`non_commercial_only: true` enforcement on wiki `.ogg`-derived voices, locked
Commercial narrator fallback UUID (`00613a3b-6460-4b4c-81df-13b06418310e`),
and deterministic digest/deduplication invariants.

## Test File

- `crates/ef-wiki-voice-catalog/tests/g140_wiki_voice_catalog_qa_tests.rs`

## Coverage

1. `offline_catalog_schema_bounds_media_path_and_harvest_guards`: verifies
   `NormalizationSpec::validate` bounds, `build_ffmpeg_command` option
   injection and control-char guards targeting 24 kHz mono `pcm_s16le`,
   `score_clip` NaN/trim/accept dispositions, `clean_wiki_transcript` markup
   stripping, `pair_transcript` empty rejection, and `audit_catalog` error
   reporting with pure-ASCII `format_audit_text`.
2. `wiki_ogg_non_commercial_tagging_and_commercial_fallback_uuid`: verifies
   `.ogg` clip URLs force `non_commercial_only: true` even on preset entries,
   `resolve_voice_for_profile` fails closed under `Commercial` with the locked
   fallback UUID, `resolve_voice_with_commercial_fallback` applies that exact
   UUID, `resolve_licensed_route_flags` guarantees non-empty fallback UUIDs,
   and the subset YAML manifest parser/auditor enforces licensing flags while
   scrubbing gated tokens.
3. `deterministic_digest_dedup_resolution_and_json_roundtrip`: verifies
   SHA-256 hex validation, case-insensitive clip and payload deduplication in
   sorted order, deterministic and profile-sensitive 16-hex
   `resolution_digest_hex`, and pure-ASCII JSON round-trips for
   `LicensedVoiceResolution` and `VoiceCatalogManifest`.
