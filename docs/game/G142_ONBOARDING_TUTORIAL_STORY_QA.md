# G142.35: Onboarding Quests, Tutorial & Story Campaign Spoiler QA

## Scope

Zero `Cargo.toml` or `Cargo.lock` edits; targeted QA regression coverage across:

1. **`crates/ef-arena-onboarding-quests`** (`tests/g142_onboarding_quests_qa.rs`):
   - Reward conservation across all challenge lessons and finales, idempotent duplicate completion/claim handling, unearned-reward and unknown-ID fail-closed rejections, schema/latency validation, JSON round-trip digest stability.
   - `CommanderFeatureQuestLedger` non-pay-to-win invariants (`pay_to_win_stat_bonus == 0`, `preserves_starter_decks`), commercial narrator UUID fallback, forged claimed-bit masking via `FeatureQuestLedgerMask::from_raw`, duplicate completion rejection, and deterministic `showcase_arena_onboarding()`.

2. **`crates/ef-mtg-tutorial`** (`tests/g142_tutorial_color_challenge_qa.rs`):
   - `GuidanceDirector` strict step monotonicity, mismatched `step_id` non-advancement, gentle recovery without advancing, deduplicated lesson completion, `MAX_DIRECTOR_SNAPSHOT_BYTES` enforcement, and pure-ASCII prompt/label checks.
   - `CommanderScenarioDeckState` APNAP 4-seat ordering, Commander tax and WUBRG color-identity cast checks, basis-point ratio clamping, out-of-range `InvalidStepIndex` / `Incorrect` / `AlreadyCompleted` handling, and pure-ASCII step labels.

3. **`crates/ef-story-campaign-ux`** (`tests/g142_story_campaign_spoiler_qa.rs`):
   - Pre-Book-5A Spoiler Firewall blocking plain, leetspeak/zero-width, circled-Latin, bidi-reversed, and soft-hyphen/repeat-obfuscated gated entity tokens via `text_contains_gated_name`, `scrub_lore_line_at_cursor`, and `filter_lore_entries_at_cursor`.
   - Book 5A+ unlock verification, invalid cursor bounds rejection, `StoryBranchState` monotonic cursor progression, flag/duplicate/depth ceilings (`MAX_STORY_BRANCH_DEPTH`), and deterministic `run_story_campaign_showcase()` parity across all five worlds.

## Bugs Uncovered

- None. All audited invariants passed on the existing implementation.

## Verification Summary

- `cargo fmt -p ef-arena-onboarding-quests -p ef-mtg-tutorial -p ef-story-campaign-ux -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-onboarding-quests -p ef-mtg-tutorial -p ef-story-campaign-ux --all-targets -- -D warnings`: PASS (0 warnings, 1.43s)
- `cargo test -j 2 --offline --locked -p ef-arena-onboarding-quests -p ef-mtg-tutorial -p ef-story-campaign-ux --lib --tests`: PASS (`86/86`: `ef-arena-onboarding-quests` `41/41`, `ef-mtg-tutorial` `19/19`, `ef-story-campaign-ux` `26/26`)
- `python3 scripts/check_wall.py`: PASS (`3659 file(s) scanned, 0 violations`)
