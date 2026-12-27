# Campaign Meta: Lapidary Save Migration & Crash Recovery

Module: `crates/ef-campaign-meta/src/lapidary_save_migration.rs`
Tests: `crates/ef-campaign-meta/tests/lapidary_save_migration_tests.rs`

## Guarantees

- **Schema Upgrades (`migrate_v1_to_v3`, `migrate_v2_to_v3`)**:
  Upgrades legacy `v1` and `v2` save payloads to `LAPIDARY_SAVE_V3` (`3`) while
  preserving every starter deck ID, banked gem shard balance, and permanent
  learned GemCAD/Intaglio design, defaulting `decklists_visible_default = false`.
- **Append-Only Learned Designs (`merge_append_only_designs`, `verify_monotonic_retention`)**:
  Learned design IDs and bitmask bits are strictly monotonic and reject any
  shrinkage with `SaveMigrationError::LearnedDesignShrinkBlocked`.
- **Crash Isolation (`recover_from_abrupt_exit`)**:
  Drops only unbanked `pending_raid_satchel_shards` on abrupt exit/crash while
  preserving all starter decks, banked shards, and permanent learned designs.
- **Fail-Closed Persistence (`save_lapidary_envelope_json`, `load_and_verify_lapidary_envelope_json`)**:
  Rejects unsupported schema versions (`UnsupportedVersion`) and any payload
  tampering (`ChecksumMismatch`) using a deterministic 64-bit checksum.

## Formal Coverage (zero assumption escapes)

- `prove_migration_never_shrinks_learned_designs`
- `prove_crash_recovery_preserves_starters_and_banked_stash`
