# G143.30 Bot AI, Tutorial, and Arena UX QA

## Scope
Wave `G143.30` audits deterministic AI scoring and legal-action safety,
tutorial step progression and hesitation/skip bounds, and explainer/keyword
ASCII HUD formatting across `ef-mtg-bot-ai`, `ef-mtg-tutorial`, and
`ef-arena-ux` with zero `Cargo.toml` / `Cargo.lock` edits.

## Added Tests
- `crates/ef-mtg-bot-ai/tests/g143_bot_ai_qa.rs`
  - Verifies empty-seat handling, evaluator exclusion, and deterministic
    top-threat ranking in `evaluate_multiplayer_threats`.
  - Verifies `choose_multiplayer_action` honors `LegalActionFlags` strictly,
    is deterministic across repeated seeds, bounds search/mana-reserve
    conservation helpers, and scrubs gated spoiler tokens to pure ASCII.
- `crates/ef-mtg-tutorial/tests/g143_tutorial_ux_qa.rs`
  - Verifies hesitation threshold triggers, switching across all
    `GuidanceLevel::ALL` tiers, malformed snapshot JSON rejection, and
    deterministic `CommanderScenarioDeckState` progression and digest parity.
- `crates/ef-arena-ux/tests/g143_arena_ux_explainer_qa.rs`
  - Verifies `tokenize_mana_cost`, bounded `build_explainer_stack_bounded`
    (depth/card caps + pure ASCII), `fit_oracle_text` height clamping on
    overflow, `tokenize_ascii_stats`, and pure-ASCII `build_action_tooltip`
    output across all `GuidanceLevel::ALL` tiers.

## Notes
- No blocking defects uncovered in audited paths.

## Verification
- Offline verification results (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`):
  - `cargo fmt -p ef-mtg-bot-ai -p ef-mtg-tutorial -p ef-arena-ux -- --check`: PASS
  - `cargo clippy -j 2 --offline --locked -p ef-mtg-bot-ai -p ef-mtg-tutorial -p ef-arena-ux --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test -j 2 --offline --locked -p ef-mtg-bot-ai -p ef-mtg-tutorial -p ef-arena-ux --lib --tests`: PASS (97/97)
    - `ef-arena-ux`: 30/30 (lib 0, `arena_ux` 9, `bevy_plugin_tests` 0, `card_anatomy_tests` 5, `g140_arena_ux_audit_tests` 4, `g140_arena_ux_qa_tests` 3, `g141_arena_ux_qa` 4, `g143_arena_ux_explainer_qa` 2, `mulligan_and_turn_stop_ux_tests` 3)
    - `ef-mtg-bot-ai`: 46/46 (lib 7, `bot_ai` 7, `draw_odds_and_llm_tests` 8, `g140_bot_ai_odds_and_decision_qa_tests` 3, `g140_mtg_bot_ai_audit_tests` 2, `g140_mtg_bot_ai_qa_tests` 4, `g142_bot_ai_fairness_qa` 3, `g143_bot_ai_qa` 2, `mcts_commander_tests` 6, `mulligan_mana_and_combat_eval_bounds_tests` 2, `privacy_scoring_and_bounds_tests` 2)
    - `ef-mtg-tutorial`: 21/21 (lib 0, `commander_priority_scenarios_tests` 3, `g140_mtg_tutorial_audit_tests` 3, `g140_mtg_tutorial_qa_tests` 3, `g142_tutorial_color_challenge_qa` 2, `g143_tutorial_ux_qa` 2, `tutorial_flow` 8)
  - `python3 scripts/check_wall.py`: PASS (3768 files scanned, 0 violations)
  - Clean-room scan: PASS (0 violations across all 4 added files)
