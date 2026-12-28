# G143.37 Ingestor, Stage Compiler, and Betrayal Director QA

Offline QA verification for three Wave G143 crates on branch
`feat/g143-ingestor-stage-betrayal-qa` (base `c357782b`).
No `Cargo.toml`, `Cargo.lock`, production crate code, or rules files were modified.
Zero blocking defects were found in any of the three crates.

## Added Test Suites

1. `crates/ef-corpus-ingestor-bridge/tests/g143_corpus_ingestor_qa.rs` (2 tests, `#![forbid(unsafe_code)]`)
   - `offline_locator_and_sha256_hex_reject_network_traversal_and_bad_digests`: verifies
     `validate_offline_locator` rejects empty/whitespace, `..` traversal, `http`/`https`/`file`
     URIs, UNC paths, and control characters while accepting local mirror paths; verifies
     `validate_sha256_hex` and `validate_digest_bytes_format_pure` enforce exact lowercase
     SHA-256 hex length and charset.
   - `ingest_batch_monotonic_offsets_accounting_conservation_and_showcase`: verifies
     `clamp_ingest_batch_size_pure`, `validate_monotonic_record_offset_pure`,
     `try_step_ingest_batch_pure` distinct step digests and exact disposition conservation
     (`accepted + skipped + rejected == 3`), and deterministic
     `run_corpus_ingestor_bridge_showcase()` output (`bundle_sha256`, `showcase_passed`).

2. `crates/ef-hsrmd-stage-compiler/tests/g143_stage_compiler_narrator_qa.rs` (2 tests, `#![forbid(unsafe_code)]`)
   - `narrator_uuid_lock_and_early_volume_spoiler_firewall_hold`: verifies the locked
     `FRAME_NARRATOR_VOICE_ID` (`00613a3b-6460-4b4c-81df-13b06418310e`),
     `EARLY_FIREWALL_MAX_BOOK_ORDINAL == 4`, `is_early_spoiler_firewalled_volume` on
     `book-01`, `book-04b`, `book-05a`, and `book-05b`, unknown-volume error rejection via
     `classify_volume_book_ordinal`, and `contains_restricted_alias` detection across plain,
     zero-width/bidi-obfuscated, and homoglyph variants while allowing `Aeon Aha`.
   - `stage_compiler_act_bounds_dialogue_bytes_and_showcase_determinism`: verifies
     `validate_act_count_pure` bounds for `StageGranularity::MainBook` and
     `StageGranularity::Novella`, `validate_dialogue_line` exact `MAX_DIALOGUE_LINE_BYTES`
     boundary, and deterministic `run_hsrmd_stage_compiler_showcase()` output
     (`normal_digest`, `spoiler_firewall_passed`, `commercial_gate_passed`).

3. `crates/ef-raccoon-betrayal-director/tests/g143_betrayal_director_qa.rs` (2 tests, `#![forbid(unsafe_code)]`)
   - `truce_cooldown_betrayal_target_and_exact_bounty_split_conservation`: verifies
     `clamp_truce_turns_pure`, `tick_truce_cooldown_pure`, `validate_truce_protection_pure`,
     `validate_betrayal_target_pure` (valid target, `TruceStillActive`, `SelfBetrayalForbidden`,
     `InvalidSeat`), and exact integer conservation for `split_bounty_pool_exact_pure` and
     `split_bounty_shares_vec` (including zero-recipient rejection).
   - `director_showcase_redaction_zero_leak_and_determinism`: verifies deterministic
     `run_raccoon_betrayal_director_showcase()` output (`fnv1a_digest`),
     `sample_redaction_violations == 0`, `sample_conservation_verified`, and
     `all_invariants_passed`.

## Verification Results

Commands executed offline via `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ... -j 2 --offline --locked`:

| Gate | Result |
| --- | --- |
| `cargo fmt -p ef-corpus-ingestor-bridge -p ef-hsrmd-stage-compiler -p ef-raccoon-betrayal-director -- --check` | PASS |
| `cargo clippy -j 2 --offline --locked -p ef-corpus-ingestor-bridge -p ef-hsrmd-stage-compiler -p ef-raccoon-betrayal-director --all-targets -- -D warnings` | PASS (0 warnings, 2.60s) |
| `cargo test -j 2 --offline --locked -p ef-corpus-ingestor-bridge -p ef-hsrmd-stage-compiler -p ef-raccoon-betrayal-director --lib --tests` | PASS (100/100, 44.82s build) |
| `python3 scripts/check_wall.py` | PASS (`3784 file(s) scanned, 0 violations`) |

Per-crate and per-binary test breakdown:

- `ef-corpus-ingestor-bridge`: **30/30**
  - `src/lib.rs`: 0
  - `tests/corpus_ingestor_bridge_tests.rs`: 18
  - `tests/g140_corpus_ingestor_bridge_audit_tests.rs`: 3
  - `tests/g140_corpus_ingestor_bridge_qa_tests.rs`: 4
  - `tests/g143_corpus_ingestor_qa.rs`: 2
  - `tests/ingest_batch_and_checksum_bounds_tests.rs`: 3
- `ef-hsrmd-stage-compiler`: **36/36**
  - `src/lib.rs`: 0
  - `tests/act_scene_cue_and_line_bounds_tests.rs`: 2
  - `tests/g140_hsrmd_stage_compiler_audit_tests.rs`: 5
  - `tests/g140_hsrmd_stage_compiler_qa_tests.rs`: 3
  - `tests/g142_stage_compiler_spoiler_qa.rs`: 4
  - `tests/g143_stage_compiler_narrator_qa.rs`: 2
  - `tests/hsrmd_stage_compiler_tests.rs`: 20
- `ef-raccoon-betrayal-director`: **34/34**
  - `src/lib.rs`: 0
  - `tests/betrayal_bounty_and_truce_timer_bounds_tests.rs`: 2
  - `tests/g140_raccoon_betrayal_director_audit_tests.rs`: 2
  - `tests/g140_raccoon_betrayal_director_qa_tests.rs`: 4
  - `tests/g143_betrayal_director_qa.rs`: 2
  - `tests/raccoon_betrayal_director.rs`: 24
