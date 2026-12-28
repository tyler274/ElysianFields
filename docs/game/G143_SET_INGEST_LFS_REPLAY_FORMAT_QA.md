# G143.43 Set Ingest CLI, LFS Publisher, and Replay Theater Format QA

Offline QA verification for three Wave G143 crates on branch
`feat/g143-set-ingest-lfs-replay-format-qa` (base `4b98e44f`).
No `Cargo.toml`, `Cargo.lock`, production crate code, or rules files were modified.
Zero blocking defects were found in any of the three crates.

## Added Test Suites

1. `crates/ef-set-ingest-cli/tests/g143_set_ingest_cli_qa.rs` (2 tests, `#![forbid(unsafe_code)]`)
   - `ingest_diagnostics_are_pure_ascii_and_reject_invalid_bounds`: verifies
     `InvalidConfig`, `InvalidPlan`, `DuplicateSetCode`, `SetIndexOutOfBounds`, and
     `SetIngestBoundsError::CollectorNumberOutOfRange` diagnostics are non-empty pure ASCII;
     verifies `clamp_manifest_entry_cap_pure` exact boundaries (`0`, `MAX_MANIFEST_ENTRIES_CAP`).
   - `multi_set_plan_resume_with_mixed_lfs_flag_stays_deterministic`: verifies resuming a
     two-set plan across `verify_lfs_delta: false` then `verify_lfs_delta: true` yields
     identical `report_hash`, `plan_hash()`, and completion cursor progression.

2. `crates/ef-lfs-publisher/tests/g143_lfs_publisher_qa.rs` (3 tests, `#![forbid(unsafe_code)]`)
   - `lfs_batch_ledger_rejects_bad_oids_and_size_bounds_atomically`: verifies
     `LfsBatchByteLedger::record_object` enforces `DEFAULT_MAX_LFS_OBJECT_BYTES`,
     `HARD_MAX_LFS_OBJECT_BYTES`, and lowercase 64-hex OID rules atomically without mutating
     `object_count` or `total_bytes` on error (including non-ASCII, uppercase, zero, and
     `HARD_MAX_LFS_OBJECT_BYTES + 1`).
   - `upload_plan_stages_removals_blocks_metacharacters_and_stays_ascii`: verifies removal-only
     deltas emit `git add -- ...` with `dry_run_only == true`, upload deltas emit both
     `--dry-run` and non-dry-run `git lfs push` steps with `dry_run_only == false`, shell
     metacharacters and newlines are rejected in both `remote` and `branch`, and all argv and
     descriptions are pure ASCII.
   - `promoter_and_pack_index_reject_traversal_and_control_oids`: verifies
     `promote_dist_to_lfs_stage` rejects `..` inside `source_dir`/`stage_root`, backslash
     traversal (`assets\..\escape`), and leading backslash (`\abs\prefix`), and verifies
     `try_build_cdn_pack_index` rejects control-character OIDs with pure-ASCII errors.

3. `crates/ef-replay-theater-format/tests/g143_replay_theater_format_qa.rs` (2 tests, `#![forbid(unsafe_code)]`)
   - `binary_header_truncation_reserved_bytes_and_mismatch_fail_closed`: verifies
     `ReplayArchiveV1::decode_binary` rejects truncated headers, bad magic, non-zero
     `reserved`, zero `keyframe_interval`, zero/excess `seat_count`, unknown `format_tag`,
     header/body `seed` mismatch (re-signed with valid digest), extra/missing payload bytes,
     `SchemaTooOld` (`0`), and `SchemaTooNew` (`2`).
   - `chunk_exact_bounds_empty_crc_and_commentary_validation_hold`: verifies
     `crc32_ieee_pure(&[]) == 0`, exact `MAX_CHUNK_PAYLOAD_BYTES` acceptance vs `+1`
     `PayloadTooLarge` rejection, version-0 rejection leaving tracker unchanged, and
     pure-ASCII `CommentaryTrack` errors for reversed ticks, empty text, and duplicate IDs.

## Verification Results

Commands executed offline via `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ... -j 2 --offline --locked`:

| Gate | Result |
| --- | --- |
| `cargo fmt -p ef-set-ingest-cli -p ef-lfs-publisher -p ef-replay-theater-format -- --check` | PASS |
| `cargo clippy -j 2 --offline --locked -p ef-set-ingest-cli -p ef-lfs-publisher -p ef-replay-theater-format --all-targets -- -D warnings` | PASS (0 warnings, 5.36s) |
| `cargo test -j 2 --offline --locked -p ef-set-ingest-cli -p ef-lfs-publisher -p ef-replay-theater-format --lib --tests` | PASS (91/91, 55.83s build) |
| `python3 scripts/check_wall.py` | PASS (`3799 file(s) scanned, 0 violations`) |

Per-crate and per-binary test breakdown:

- `ef-lfs-publisher`: **20/20**
  - `src/lib.rs`: 0
  - `tests/g140_lfs_publisher_audit_tests.rs`: 4
  - `tests/g140_lfs_publisher_qa_tests.rs`: 4
  - `tests/g143_lfs_publisher_qa.rs`: 3
  - `tests/lfs_pointer_oid_and_size_bounds_tests.rs`: 3
  - `tests/lfs_publisher.rs`: 6
- `ef-replay-theater-format`: **40/40**
  - `src/lib.rs`: 0
  - `tests/commander_privacy_and_ante_audit_tests.rs`: 3
  - `tests/frame_sequence_and_privacy_guard_tests.rs`: 4
  - `tests/g140_replay_theater_format_audit_tests.rs`: 2
  - `tests/g140_replay_theater_qa_tests.rs`: 4
  - `tests/g142_replay_theater_qa.rs`: 3
  - `tests/g143_replay_theater_format_qa.rs`: 2
  - `tests/replay_chunk_crc_and_version_bounds_tests.rs`: 2
  - `tests/replay_theater_tests.rs`: 20
- `ef-set-ingest-cli`: **31/31**
  - `src/lib.rs`: 16
  - `tests/g140_set_ingest_cli_audit_tests.rs`: 3
  - `tests/g140_set_ingest_cli_qa_tests.rs`: 3
  - `tests/g141_set_ingest_cli_qa.rs`: 3
  - `tests/g141_set_slug_collision_qa.rs`: 2
  - `tests/g143_set_ingest_cli_qa.rs`: 2
  - `tests/manifest_entry_and_collector_bounds_tests.rs`: 2
