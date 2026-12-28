# G141.40 Tutorial Flow & Campaign Coach QA

Crates:
- `crates/ef-interactive-tutorial-flow` (`tests/g141_tutorial_flow_qa.rs`)
- `crates/ef-tutorial-campaign-coach` (`tests/g141_tutorial_coach_qa.rs`)

## Verified Invariants

### `ef-interactive-tutorial-flow`
1. **4-module / 12-step Commander onboarding track (`commander_onboarding_lessons.rs`)**:
   - Rejects out-of-range step index (`TOTAL_ONBOARDING_STEPS`) without altering state digest.
   - Wrong actions return zero-penalty `RetryHint` without latching completion bits.
   - Valid step actions latch monotonically and idempotently (`AlreadyCompleted` on repeat) with deterministic digests.
   - `skip_module`, `skip_entire_tutorial`, `latch_completed_step`, and `model_skip_tutorial_transition` never reduce `starter_decks_intact` or `learned_designs_retained`.
2. **5-chapter showcase determinism & hygiene**:
   - `showcase_interactive_tutorial` is bit-identical across runs, serializes to pure ASCII, and contains zero gated v4.x spoiler tokens.

### `ef-tutorial-campaign-coach`
1. **Step gating, hint cooldown, and confirmed skip-all (`step_gate_and_skip_unlock_bounds.rs`)**:
   - Rejects `total_steps == 0` and `> MAX_TUTORIAL_STEPS` (`32`), prerequisite skips (`PrerequisiteNotMet`), out-of-range steps, and duplicate completions.
   - Clamps hint cooldowns to `[500, 60_000]` ms, enforces cooldown on rapid re-requests, and fails closed on clock rollback (`now_ms < last_hint_ms`).
   - `try_skip_all_tutorial_pure` requires `confirmed == true` and preserves `completed_mask`, `starter_vault_cards`, and `starter_vault_intact`.
2. **Story-to-Commander tactics spoiler firewall (`story_to_commander_tactics.rs`)**:
   - Clamps book indices to `0..=MAX_STORY_BOOK_INDEX` (`8`) and gates `< STORY_BOOK_5A_INDEX` (`5`).
   - Redacts gated v4.x tokens to `TACTICS_SPOILER_MARKER` (`[REDACTED_SPOILER]`) in Books `0..=4`, bounds all tip priorities to `<= MAX_HINT_PRIORITY_BPS` (`10_000`), and emits pure-ASCII deterministic tips.
3. **Campaign coach showcase**:
   - `run_tutorial_campaign_coach_showcase` is deterministic, pure ASCII, and spoiler-free.

## Notes (Zero Fabricated Claims)

1. **Commercial narrator fallback UUID location**: Neither `ef-interactive-tutorial-flow` nor `ef-tutorial-campaign-coach` embeds or resolves the Commercial narrator voice UUID directly (`ef-interactive-tutorial-flow` stores abstract `NarratorPersona` enums; concrete voice fallback UUID routing lives in the voice-cast/audio bridge crates).
2. **Non-blocking DRY note**: `crates/ef-interactive-tutorial-flow/src/commander_onboarding_lessons.rs` defines a local `onboarding_fnv1a_64` helper (zero new crate deps).

## Verification Results

- `cargo fmt -p ef-interactive-tutorial-flow -p ef-tutorial-campaign-coach -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-interactive-tutorial-flow -p ef-tutorial-campaign-coach --all-targets -- -D warnings`: PASS (0 warnings, 1.29s)
- `cargo test -j 2 --offline --locked -p ef-interactive-tutorial-flow -p ef-tutorial-campaign-coach --lib --tests`: PASS (73/73: `ef-interactive-tutorial-flow` 39/39, `ef-tutorial-campaign-coach` 34/34)
- `python3 scripts/check_wall.py`: PASS (3548 file(s) scanned, 0 violations)
