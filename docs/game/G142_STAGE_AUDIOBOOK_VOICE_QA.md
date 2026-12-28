# G142 Stage Compiler and Audiobook Voice QA

Wave G142.24 audits and hardens `crates/ef-hsrmd-stage-compiler` and
`crates/ef-audiobook-cast-export` covering Commercial voice fallback gating
(`00613a3b-6460-4b4c-81df-13b06418310e`), strict Book 1-4B Spoiler Firewall
enforcement, OmniVoice/stage non-verbal tag validation, 5-Act / 1-Act cue
bounds, and deterministic manifests. Zero `Cargo.toml` or `Cargo.lock` edits
were made.

## Real Bug Fixed

- **Early-volume `stage3d_act.narrator_persona` firewall regression
  (`crates/ef-hsrmd-stage-compiler/src/compile.rs`)**:
  - Commit `4743e2bd` hardened `ef-stage3d-core::check_spoiler_firewall` to
    reject the restricted late-v4.x alias inside `Stage3dAct::narrator_persona`
    for early volumes (explicitly asserted by
    `ef-stage3d-core/tests/g140_stage3d_core_audit_tests.rs`).
  - Because `ef-hsrmd-stage-compiler` copied the full internal
    `FRAME_NARRATOR_PERSONA` directly into `stage3d_act.narrator_persona`, all
    Book 1-4B compilations (including pre-existing
    `g140_hsrmd_stage_compiler_audit_tests`,
    `g140_hsrmd_stage_compiler_qa_tests`, and `hsrmd_stage_compiler_tests`)
    failed with `Stage3dSchemaInvalid`.
  - Fixed by redacting `stage3d_act.narrator_persona` to `"aeon_aha"` when
    `book_ordinal <= EARLY_FIREWALL_MAX_BOOK_ORDINAL` and
    `contains_restricted_alias` matches, while preserving internal
    `CompiledHsrmdStage::narrator_persona` attribution and keeping
    `ef-stage3d-core` strictly hardened and untouched.

## New Regression Suites

### `crates/ef-hsrmd-stage-compiler/tests/g142_stage_compiler_spoiler_qa.rs` (`4` tests)

1. `early_volumes_block_obfuscated_alias_in_prose_frontmatter_and_captions`:
   confirms early firewall coverage across `book-01`, `book-02`, `book-03`,
   `book-04b`, `n1-1`, `n4-1`, and `nc1`, rejects unknown volumes, detects
   plain/zero-width/leetspeak/Cyrillic/stretched/RTL-reversed variants, fails
   closed on leaks in `epigraph`, `dramatis_personae_note`, `@caption`, and
   `@boss_phase` `detail`, and permits late reveals in `book-05a`.
2. `canonical_omnivoice_and_stage_tags_parse_and_strip_cleanly`: validates all
   `13` `CANONICAL_OMNIVOICE_TAGS` and `7` `STAGE_PERFORMANCE_TAGS`, checks
   tag extraction into `omnivoice_text` and stripping from `clean_text`, and
   rejects unknown `@nv` tags.
3. `act_granularity_cue_monotonicity_and_dialogue_line_utf8_bounds`: verifies
   `MainBook` (`1..=5`) and `Novella` (`1`) act rules, lexicographic cue
   cursor rollover across scenes and acts, and multibyte UTF-8 byte caps
   against `MAX_DIALOGUE_LINE_BYTES`.
4. `speed_modes_world_albums_and_commercial_narrator_lock_are_deterministic`:
   verifies `FRAME_NARRATOR_VOICE_ID`, `infer_world_album` mappings, redacted
   Book 1 `stage3d_act.narrator_persona == "aeon_aha"`, `0 ms` `SkipInstant`,
   `Turbo2x <= Normal1x`, and distinct deterministic digests across speed modes.

### `crates/ef-audiobook-cast-export/tests/g142_commercial_voice_fallback_qa.rs` (`4` tests)

1. `commercial_export_substitutes_all_cloned_voices_and_strips_offline_paths`:
   confirms every `non_commercial_only` cast member resolves to
   `00613a3b-6460-4b4c-81df-13b06418310e` with
   `voice_type == "omnivoice_design_fallback"`, `offline_asset_path == None`,
   non-empty `omnivoice_design_prompt`, and matching `chapter_cues` voice IDs
   under `Commercial`, while `NonCommercial` retains cloned voice IDs.
2. `snapshot_validation_rejects_unsafe_paths_bad_cues_and_commercial_leaks`:
   tests `8` re-sealed tamper cases (path traversal, network URL scheme,
   `stereo_pan = 1.5`, positive `duck_db = 3.0`, inverted cue window,
   overlapping cue, duplicate `speaker_id`, and `Commercial` cloned member with
   `fallback_applied = false`).
3. `narrator_lock_rejects_missing_duplicate_and_mismatched_uuid`: verifies
   `validate_narrator_lock` fails closed on empty cast, duplicate `narrator`,
   mismatched `voice_id`, and mismatched `fallback_voice_id`.
4. `snapshot_json_roundtrips_deterministically_without_early_spoiler_leaks`:
   verifies `64`-hex SHA-256 digests (`Commercial != NonCommercial`), zero
   early-volume leaks of the gated v4.x token in serialized JSON, and exact
   `to_json_pretty` / `from_json` round-trips.

## Offline Verification Results

- `cargo fmt -p ef-hsrmd-stage-compiler -p ef-audiobook-cast-export -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-hsrmd-stage-compiler -p ef-audiobook-cast-export --all-targets -- -D warnings`: PASS (0 warnings, 2.50s)
- `cargo test -j 2 --offline --locked -p ef-hsrmd-stage-compiler -p ef-audiobook-cast-export --lib --tests`: PASS (`70/70`: `ef-audiobook-cast-export` `36/36` [lib 0, `audiobook_cast_export_tests` 21, `g140_audiobook_cast_export_audit_tests` 3, `g140_audiobook_cast_export_qa_tests` 3, `g141_audiobook_export_qa` 3, `g142_commercial_voice_fallback_qa` 4, `voice_profile_commercial_gate_and_cue_bounds_tests` 2]; `ef-hsrmd-stage-compiler` `34/34` [lib 0, `act_scene_cue_and_line_bounds_tests` 2, `g140_hsrmd_stage_compiler_audit_tests` 5, `g140_hsrmd_stage_compiler_qa_tests` 3, `g142_stage_compiler_spoiler_qa` 4, `hsrmd_stage_compiler_tests` 20])
- `python3 scripts/check_wall.py`: PASS (`3658 file(s) scanned, 0 violations`)
