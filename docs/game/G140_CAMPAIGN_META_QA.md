# G140.109: Campaign Meta Migration, Spoiler Gate & Starter-Deck Floor QA

Scope: headless pure-Rust QA coverage for `crates/ef-campaign-meta` verifying
monotone milestone DAG invariants, v1/v2-to-v3 save migration and crash isolation,
permanent learned-design retention, Book 1-4B Spoiler Firewall gating, and the
unloseable starter-deck immunity floor.

## Covered Invariants

1. **Monotone Milestone DAG & Reward Saturation** (`monotone_milestone_dag_self_cycle_diamond_and_reward_saturation`)
   - Rejects self-loop and 3-node indirect cycles, unknown milestone IDs, incomplete
     prerequisites, and out-of-range reward grants (`bounded_reward_grant`).
   - Allows same-book progression and diamond DAG convergence with saturating
     cumulative shard accounting and deterministic JSON round-trip.

2. **Lapidary Save Migration & Crash Isolation** (`lapidary_save_migration_mask_retention_and_crash_isolation`)
   - Verifies `merge_learned_design_mask` monotonicity, `recover_stash_on_crash` bounds
     at `u32::MAX`/`u64::MAX`, v1/v2-to-v3 upgrade defaults (`decklists_visible_default == false`),
     idempotent abrupt-exit recovery, and `verify_monotonic_retention` rejection on
     shrunk ID sets or cleared design bits.
   - Verifies `load_and_verify_lapidary_envelope_json` fails closed on inner payload
     schema mismatch, privacy flag tampering, and malformed JSON.

3. **Book 1-4B Spoiler Firewall** (`book_1_4b_spoiler_gate_blocks_all_obfuscations_and_unlocks_at_book_5a`)
   - Dynamically constructs probe tokens (zero literal gated strings in source).
   - Verifies book indices `0..=4` block plain, uppercase, leetspeak, zero-width /
     combining character, repeat-expanded, and bidi isolate/override reversed probes,
     scrubbing to `CAMPAIGN_SPOILER_MARKER` while keeping `Display` errors pure ASCII.
   - Verifies unlock at `CAMPAIGN_BOOK_5A_UNLOCK_INDEX` (`5`), `6`, and `u8::MAX`.

4. **Starter-Deck Immunity Floor & Canonical Determinism** (`starter_deck_immunity_floor_and_canonical_save_determinism`)
   - Verifies initialization clamping, `is_starter_and_design_safe` boundaries, and
     atomic fail-closed state preservation under `StarterFloorViolation` and
     `DesignShrinkViolation`.
   - Verifies `verify_campaign_spoiler_firewall` on canonical chapters and byte-identical
     checksummed save JSON round-trips.

## Coverage Note

- In `fold_confusable_ascii`, `'1'`, `'!'`, and `'|'` map uniquely to `'i'`, so leetspeak
  substitutions of `'i'` are caught (`n1h!lux`, `n|h1lux`), while using `'1'` in place of `'l'`
  folds to a double-`i` sequence rather than `'l'`.

## Verification Files

- `crates/ef-campaign-meta/tests/g140_campaign_meta_qa_tests.rs`
- `docs/game/G140_CAMPAIGN_META_QA.md`
