# G140 Audit Report: `ef-quests-mastery-pass`

## Scope

Audited all 7 source files under `crates/ef-quests-mastery-pass/src/`:

- `lib.rs`
- `achievements.rs`
- `mastery.rs`
- `quests.rs`
- `store.rs`
- `quest_progress_and_reward_claim_bounds.rs`
- `lapidary_and_draft_tracks.rs`

Baseline invariants verified: `#![forbid(unsafe_code)]` at crate root, 100% pure ASCII across all 7 source files, zero floating-point arithmetic, zero `unsafe` blocks, zero production `unwrap()`/`expect()`/`panic!`, zero FS/network I/O, `ef_core::digest::{fnv1a_64, fnv1a_64_update}` reused, and all 4 zero-escape Kani harnesses intact.

## Findings and Remediations

1. **HIGH -- Zero-target quests could be claimed without progress (`quests.rs`, `lapidary_and_draft_tracks.rs`)**
   - Issue: Both `ActiveQuest::is_complete` and `LapidaryQuest::is_complete` checked only `self.progress >= self.target`, allowing a `target == 0` quest (e.g., from tampered JSON) to pass completion checks and grant rewards. `advance_milestone` likewise unlocked `target == 0` milestones on the first event.
   - Fix: Required `self.target > 0 && self.progress >= self.target` in both `is_complete` methods and added `ms.target > 0` in `advance_milestone`.

2. **HIGH -- Out-of-range Intaglio mastery tiers accepted if present in deserialized state (`lapidary_and_draft_tracks.rs`)**
   - Issue: `claim_mastery_tier` searched `self.mastery_tiers` without checking `1..=MAX_INTAGLIO_MASTERY_LEVEL`, allowing a tampered `level == 0` tier to be claimed.
   - Fix: Added explicit `level == 0 || level > MAX_INTAGLIO_MASTERY_LEVEL` validation returning `LapidaryTrackError::InvalidMasteryLevel`.

3. **MEDIUM -- Unbounded save JSON payload decoding (`store.rs`)**
   - Issue: `ProgressionStore::from_json` and `decode_and_verify_envelope` hashed and parsed arbitrarily large JSON payloads with no size limit.
   - Fix: Added `MAX_PROGRESSION_SAVE_BYTES = 512 * 1024` and rejected oversized payloads fail-closed before digesting or deserializing.

## Verification

Added regression suite `crates/ef-quests-mastery-pass/tests/g140_quests_mastery_pass_audit_tests.rs` (3 tests) and verified offline with `cargo fmt --check`, `cargo clippy --lib --tests --offline --locked -- -D warnings`, `cargo test --lib --tests --offline --locked`, `scripts/check_wall.py`, `scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`, and clean-room ASCII scans.
