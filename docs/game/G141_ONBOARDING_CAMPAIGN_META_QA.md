# G141.45 Onboarding Quests & Campaign Meta QA

Crates:
- `crates/ef-arena-onboarding-quests` (`tests/g141_onboarding_quests_qa.rs`)
- `crates/ef-campaign-meta` (`tests/g141_campaign_meta_qa.rs`)

## Verified Invariants

### `ef-arena-onboarding-quests`
1. **Commander feature quest ledger (`commander_feature_quests.rs`)**:
   - All 4 feature quests preserve starter decks, grant `pay_to_win_stat_bonus == 0`, and route Commercial narration to `FRAME_NARRATOR_ID` (`00613a3b-6460-4b4c-81df-13b06418310e`).
   - `FeatureQuestLedgerMask::from_raw` clamps claimed bits to completed bits.
   - Completion is monotonic and claiming is strictly idempotent (`NotCompleted` before done, `Claimed` once, `AlreadyClaimed` thereafter). Digests are deterministic.
2. **5-color onboarding showcase**:
   - `showcase_arena_onboarding` is deterministic, pure ASCII, round-trips via JSON, sets `veteran_skip_latency_ms == 0`, and uses `FRAME_NARRATOR_ID` in `Commercial` mode.

### `ef-campaign-meta`
1. **Save migration, checksum verification, and crash isolation (`lapidary_save_migration.rs`)**:
   - `migrate_v1_to_v3` and `migrate_v2_to_v3` preserve starter decks, banked shards, and learned designs while defaulting `decklists_visible_default` to `false`.
   - `merge_append_only_designs` grows learned designs monotonically; `verify_monotonic_retention` blocks shrinking `learned_design_ids` or `learned_design_mask`.
   - `load_and_verify_lapidary_envelope_json` rejects tampered payloads (`ChecksumMismatch`) and unsupported schema versions (`UnsupportedVersion`).
   - `recover_from_abrupt_exit` drops only `pending_raid_satchel_shards` while preserving starters, banked shards, and learned designs.
2. **Milestone DAG, spoiler firewall, and starter floor (`milestone_spoiler_and_starter_guard.rs`)**:
   - Rejects empty DAGs and cycles; checks monotone book indices, bounded reward grants, and prerequisite completion.
   - Spoiler firewall blocks gated v4.x tokens (`concat!`) before `CAMPAIGN_BOOK_5A_UNLOCK_INDEX` (`5`) and allows them at `>= 5`.
   - Clamps `min_starter_floor` from `0` to `1` and fails closed on starter-floor drops or learned-design shrinkage.

## Follow-Up Fix (G141.48)

1. **Resolved**: `verify_monotonic_retention` in `crates/ef-campaign-meta/src/lapidary_save_migration.rs` now checks `previous.starter_deck_ids.is_subset(&candidate.starter_deck_ids)` before learned-design retention (reusing `SaveMigrationError::LearnedDesignShrinkBlocked` with previous/candidate starter counts for full enum compatibility). Dropping or replacing a starter deck ID now fails closed; covered in `lapidary_save_migration_checksum_tamper_and_crash_isolation_hold`.

## Verification Results

- `cargo fmt -p ef-campaign-meta -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-campaign-meta --all-targets -- -D warnings`: PASS (0 warnings, 0.58s)
- `cargo test -j 2 --offline --locked -p ef-campaign-meta --lib --tests`: PASS (20/20)
- `python3 scripts/check_wall.py`: PASS (3563 file(s) scanned, 0 violations)
