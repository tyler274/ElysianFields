# G140.386 Arena Onboarding Quests Audit

## Scope

Audited and hardened `crates/ef-arena-onboarding-quests/src/` (7 Rust files):

- `bevy_plugin.rs`
- `catalog.rs`
- `commander_feature_quests.rs`
- `lib.rs`
- `progress.rs`
- `tests.rs`
- `types.rs`

Branch: `feat/g140-arena-onboarding-quests-audit` (base `f441181d`). No `Cargo.toml`, `Cargo.lock`, or rules files were modified. No new hash helpers were added.

## Findings and Fixes

1. **`crates/ef-arena-onboarding-quests/src/progress.rs`** (`OnboardingProgress::validate`, `OnboardingProgress::record_lesson_completion`)
   - `validate` previously checked only that IDs in `completed_challenges` and `claimed_rewards` existed in `catalog`, allowing tampered saves to claim valid rewards with zero completed lessons or record completed challenges without completing their lessons.
   - Added cross-field consistency checks:
     - Every challenge in `completed_challenges` must have all constituent lessons present in `completed_lessons` (otherwise returns `OnboardingError::CounterMismatch`).
     - Every reward in `claimed_rewards` must pass `self.is_reward_earned(catalog, reward_id)` (otherwise returns `OnboardingError::RewardNotEarned`).
   - In `record_lesson_completion`, set `challenge_completed = self.completed_challenges.insert(...)` so idempotent replay of a lesson in an already-completed challenge no longer re-reports `challenge_completed = true`.

2. **`crates/ef-arena-onboarding-quests/src/types.rs`** (`FRAME_NARRATOR_NAME`, `OnboardingCatalog::total_node_count`)
   - Replaced literal middle dot `U+00B7` inside `FRAME_NARRATOR_NAME` with `\u{00B7}` escape (preserving the exact runtime string while keeping source pure ASCII).
   - Replaced unchecked `.sum()` in `total_node_count` with `.fold(0_usize, usize::saturating_add)`.

3. **`crates/ef-arena-onboarding-quests/src/bevy_plugin.rs` & `src/catalog.rs`** (doc comments)
   - Replaced literal `U+00B7` in doc comments with ASCII `-` so all 7 `src/*.rs` files are 100% pure ASCII.

4. **Static Checks**
   - Verified `#![forbid(unsafe_code)]`, 0 non-ASCII bytes across all 7 `src/*.rs` files post-fix, Commercial narrator UUID `00613a3b-6460-4b4c-81df-13b06418310e` preserved, and intact zero-escape `#[cfg(kani)]` harnesses in `commander_feature_quests.rs`.

## Regression Tests

Added `crates/ef-arena-onboarding-quests/tests/g140_arena_onboarding_quests_audit_tests.rs` (3 tests):

- `validate_rejects_unearned_claimed_reward_and_incomplete_challenge`
- `replaying_last_lesson_does_not_reemit_challenge_completed`
- `frame_narrator_constants_match_contract`

## Offline Verification Gates

Executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-arena-onboarding-quests -- --check`: PASS
- `cargo clippy -j 2 -p ef-arena-onboarding-quests --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 1.44s)
- `cargo test -j 2 -p ef-arena-onboarding-quests --lib --test g140_arena_onboarding_quests_audit_tests --test g140_arena_onboarding_quests_qa_tests --test commander_feature_quests_tests --offline --locked`: PASS (37/37; build 3.82s)
  - `src/lib.rs` unit tests: 28 passed; 0 failed; 0 ignored (0.02s)
  - `tests/commander_feature_quests_tests.rs`: 3 passed; 0 failed; 0 ignored (0.00s)
  - `tests/g140_arena_onboarding_quests_audit_tests.rs`: 3 passed; 0 failed; 0 ignored (0.00s)
  - `tests/g140_arena_onboarding_quests_qa_tests.rs`: 3 passed; 0 failed; 0 ignored (0.00s)
- `python3 scripts/check_wall.py`: PASS (`3330 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`, `Direct External Deps=0`, `Merge Candidates=0`)
