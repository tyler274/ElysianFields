# G140.185 Tutorial Campaign Coach QA

## Scope

Adds integration QA coverage in
`crates/ef-tutorial-campaign-coach/tests/g140_tutorial_campaign_coach_qa_tests.rs`
(`#![forbid(unsafe_code)]`, pure ASCII, reusing the existing public API):

- **Step gating & vault preservation** (`step_gating_prerequisite_skip_and_vault_preservation_hold`):
  - Rejects `0` and `> MAX_TUTORIAL_STEPS` totals, prerequisite skips (`PrerequisiteNotMet`), out-of-range steps (`OutOfRangeStep`), duplicate completions (`AlreadyCompleted`), and unconfirmed skips (`SkipNotConfirmed`).
  - Confirmed skip-all unlocks downstream features while keeping `starter_vault_cards` and `starter_vault_intact` unchanged.
- **Hint cooldown clamping & tier ceiling** (`hint_cooldown_clamping_and_ceiling_escalation_hold`):
  - `clamp_hint_cooldown_ms_pure` clamps extreme inputs into `[MIN_HINT_COOLDOWN_MS, MAX_HINT_COOLDOWN_MS]`.
  - Cooldown throttling blocks early and backwards-clock retries.
  - Tiers escalate `Nudge -> Highlight -> Explain -> AutoDemonstrate` and clamp at `AutoDemonstrate`.
- **Persistence checksums, spoiler bounds & showcase determinism** (`showcase_persistence_digest_and_tactics_spoiler_bounds_hold`):
  - Repeated `run_tutorial_campaign_coach_showcase()` runs match identically with verified hint escalation, undo parity, save profile checksum, and non-zero report digest.
  - Pure-ASCII showcase JSON and bounded story-book spoiler gating (`STORY_BOOK_5A_INDEX`) and hint priority bps (`<= MAX_HINT_PRIORITY_BPS`).
