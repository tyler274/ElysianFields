# G140.224 QA Report: `ef-lfs-publisher`

- **Ticket**: `DAB-2562` (`[G140.224]`)
- **Branch**: `feat/g140-lfs-publisher-qa` (local commit only; not pushed)
- **Base**: `b4917a00` (`ef-g63-unified`)
- **Owned Files**:
  - `crates/ef-lfs-publisher/tests/g140_lfs_publisher_qa_tests.rs`
  - `docs/game/G140_LFS_PUBLISHER_QA.md`
- **Source / Cargo / Rules Edits**: None

## Scope & Verification Matrix

| Area | Test | Verified Behavior |
| --- | --- | --- |
| LFS manifest OID, size & batch bounds | `lfs_manifest_oid_size_and_batch_ledger_bounds` | `PUBLISHER_CDN_PACK_SCHEMA_VERSION == CDN_PACK_SCHEMA_VERSION`. Strict 64-char lowercase hex OID check rejects wrong lengths (`63`, `65`), uppercase hex (`A`-`F`), and non-hex/whitespace bytes. `clamp_lfs_object_size_ceiling_pure` clamps into `1..=2 GiB`. `validate_lfs_object_size_pure` rejects `0` and `> ceiling`. `checked_accumulate_lfs_batch_bytes_pure` rejects `u64::MAX + 1`. `LfsBatchByteLedger::record_object` rolls back atomically on byte-budget exceedance and `u32::MAX` count overflow. |
| SHA-256 pack index & zero-duplicate delta | `pack_index_sha256_determinism_and_zero_duplicate_delta` | Permuted `LfsAuditReport` entries yield identical sorted `CdnPackIndex` and `index_hash` (sensitive to `set_slug`). `diff_pack_indices` tracks SHA-256 OIDs without duplicates: an OID appearing in both a modified path and a newly added path is uploaded and counted once under `changed_oids`; unchanged OIDs stay in `unchanged_oids`; `removed_paths` reports dropped LFS and non-LFS entries. |
| Staging validation & fail-closed promotion | `staging_promoter_validates_slug_paths_and_fails_closed` | `validate_set_slug` accepts `[a-z0-9_-]` (no leading `-`) and rejects empty, uppercase, slash, space, and `..`. `promote_dist_to_lfs_stage` rejects `..` in `virtual_prefix`, absolute `virtual_prefix`, `source_dir == staged_dir`, and untracked large binaries BEFORE creating destination directories. Tracking `*.bin` with LFS allows promotion with exact SHA-256 content preservation. |
| Argv-only upload plan safety | `upload_plan_is_argv_only_and_rejects_unsafe_git_refs` | Empty delta emits `dry_run_only == true` with argv-only `git` commands including `--dry-run`. Rejects empty, leading `-`, shell metacharacters, whitespace, `..`, leading/trailing/double `/`, trailing `.`, and `.lock` refs. |

## Observed Scope Notes (No `src/` Edits)

- `build_cdn_pack_index` retains its infallible signature for downstream callers while `try_build_cdn_pack_index` provides fail-closed lowercase 64-hex OID validation via `validate_lfs_oid_hex_pure` (see `docs/game/G140_LFS_PUBLISHER_OID_VALIDATION.md`).
- `diff_pack_indices` restricts OID sets (`added_oids`/`changed_oids`/`unchanged_oids`/`bytes_to_upload`) to `is_lfs == true` entries, while `removed_paths` lists all removed entries regardless of `is_lfs`.

## Offline Gate Results

- `cargo fmt -p ef-lfs-publisher -- --check`: PASS
- `cargo clippy -j 2 -p ef-lfs-publisher --all-targets --offline --locked -- -D warnings`: PASS
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-lfs-publisher --offline --locked`: PASS
- `cargo test -j 2 -p ef-lfs-publisher --offline --locked`: PASS (13/13: `lib` 0, `g140_lfs_publisher_qa_tests` 4, `lfs_pointer_oid_and_size_bounds_tests` 3, `lfs_publisher` 6, doc-tests 0)
- `python3 scripts/check_wall.py`: PASS (3197 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn`: 93, `sha256_fn`: 17, `merge_candidates`: 0, direct external deps: 0)
- Clean-room pure-ASCII & gated-token scan on owned files: PASS (`CLEAN_ROOM_PASS`)
