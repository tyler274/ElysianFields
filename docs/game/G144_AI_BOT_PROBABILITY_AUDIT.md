# G144 AI Bot and Probability Audit Report

## Scope

Deep audit and regression QA across three crates:

- `crates/ef-mtg-bot-ai`
- `crates/ef-commander-smart-bots`
- `crates/ef-commander-ai-playtest`

No `Cargo.toml`, `Cargo.lock`, production code, or rules corpus edits were required.

## Audit Findings

Zero blocking production defects found across the three crates.

### 1. `ef-mtg-bot-ai`

- `draw_odds.rs`: `hypergeom_pmf`, `hypergeom_cdf`, `hypergeom_survival`, `hypergeom_expected_value`, and `ln_binom` enforce domain guards (`successes_k > pop_n`, `draws_n > pop_n`, `pop_n == 0`), clamp outputs into `[0.0, 1.0]` with `clamp_unit`, and use Lanczos log-gamma with a direct fast path for `r <= 64`. `score_draw_plan_with_odds` sanitizes `NaN`/`Inf` inputs and sums via `sanitize_finite`.
- `probability.rs`: `BigUint`-backed `hypergeom_pmf_bps` and `hypergeom_at_least_k_bps` keep all probabilities in `0..=10_000` bps; `combine_independent_any_bps` clamps each input to `BPS_SCALE`.
- `mcts_commander.rs`: `CommanderMctsConfig::sanitized` clamps `simulations` (`1..=4_096`), `rollout_depth` (`1..=8`), `max_players` (`2..=8`), and replaces non-finite weights with finite defaults. `compute_uct_score` sanitizes `NaN`/`Inf` inputs and handles `child_visits == 0` / `parent_visits == 0`. `run_commander_soak` caps `games` at `MAX_SOAK_GAMES` (`1_000`) and divides by `games.max(1)`.
- `threat.rs`: sorts deterministically via `f32::total_cmp` and ascending `PlayerId`.
- **Added QA**: `crates/ef-mtg-bot-ai/tests/g144_bot_ai_probability_qa.rs` (2 tests):
  - `g144_hypergeom_unit_bounds_conservation_and_non_finite_plan_guards`
  - `g144_mcts_uct_sanitization_bounded_sims_and_soak_reproducibility`

### 2. `ef-commander-smart-bots`

- `probability_policy.rs`: `choose_mulligan_with_odds` clamps `remaining_lands` and `remaining_early_plays` to `remaining_library`, keeps all basis-point metrics in `0..=MAX_BPS` (`10_000`), and forces keep at `mulligans_taken >= 3` to prevent infinite mulligan loops. `evaluate_play_to_outs_line` clamps `interaction_threat_bps` to `MAX_BPS`, uses saturating arithmetic, and breaks ties by ascending `line_id`.
- `threat_eval_and_draw_odds_bounds.rs`: `bounded_hypergeom_at_least_k_clamped_bps` uses a mass-conserving fixed-point DP bounded to `MAX_HYPERGEOM_MIN_HITS` (`4`) with safe clamping on degenerate inputs.
- `simulator.rs`: `run_four_personality_match_bounded` enforces command step caps deterministically with identical `FourBotMatchReport` output for identical seeds.
- **Added QA**: `crates/ef-commander-smart-bots/tests/g144_smart_bots_probability_qa.rs` (2 tests):
  - `g144_mulligan_and_play_to_outs_clamp_bounds_and_break_ties`
  - `g144_clamped_hypergeom_bounds_and_bounded_match_determinism`

### 3. `ef-commander-ai-playtest`

- `fairness.rs`: `allocate_basis_points` apportions `TOTAL_BASIS_POINTS` (`10_000`) via largest remainder so seat win-rate shares sum to exactly `10_000` when `winners_decided > 0` (and `0` otherwise).
- `playtest_invariants_soak.rs`: rejects zero `matches_count` / `cycles_per_match`, bounds `max_consecutive_passes <= POD_SEAT_COUNT` (`4`), and preserves zero hidden-decklist leaks, zero starter losses, and zero learned-design losses.
- `complex_pod_qa_scenarios.rs`: deterministic pure-integer `hypergeom_at_least_one_bps` stays monotonic and bounded within `0..=SCORE_MAX_BPS` (`10_000`).
- **Added QA**: `crates/ef-commander-ai-playtest/tests/g144_ai_playtest_probability_qa.rs` (2 tests):
  - `g144_fairness_bps_conservation_and_seed_determinism`
  - `g144_soak_bounds_complex_pod_parity_and_hypergeom_monotonicity`

## Verification

Offline gates run with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-mtg-bot-ai -p ef-commander-smart-bots -p ef-commander-ai-playtest -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-mtg-bot-ai -p ef-commander-smart-bots -p ef-commander-ai-playtest --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-mtg-bot-ai -p ef-commander-smart-bots -p ef-commander-ai-playtest --lib --tests`: PASS (`150/150`):
  - `ef-commander-ai-playtest`: `37/37` (lib `18`, `complex_pod_qa_scenarios_tests` `5`, `g140_commander_ai_playtest_audit_tests` `3`, `g140_commander_ai_playtest_qa_tests` `3`, `g141_ai_playtest_qa` `3`, `g144_ai_playtest_probability_qa` `2`, `playtest_invariants_soak_tests` `3`)
  - `ef-commander-smart-bots`: `65/65` (lib `0`, `g140_commander_smart_bots_audit_tests` `3`, `g140_commander_smart_bots_qa_tests` `4`, `g141_smart_bots_qa` `4`, `g143_smart_bots_qa` `3`, `g144_smart_bots_probability_qa` `2`, `g94_swarm_bot_stress_tests` `5`, `privacy_odds_and_persona_policy_tests` `3`, `probability_policy_tests` `6`, `qa_bot_tutorial_perf_gate` `3`, `smart_bots_tests` `29`, `threat_eval_and_draw_odds_bounds_tests` `3`)
  - `ef-mtg-bot-ai`: `48/48` (lib `7`, `bot_ai` `7`, `draw_odds_and_llm_tests` `8`, `g140_bot_ai_odds_and_decision_qa_tests` `3`, `g140_mtg_bot_ai_audit_tests` `2`, `g140_mtg_bot_ai_qa_tests` `4`, `g142_bot_ai_fairness_qa` `3`, `g143_bot_ai_qa` `2`, `g144_bot_ai_probability_qa` `2`, `mcts_commander_tests` `6`, `mulligan_mana_and_combat_eval_bounds_tests` `2`, `privacy_scoring_and_bounds_tests` `2`)
- `python3 scripts/check_wall.py`: PASS (`3890 file(s) scanned, 0 violations`)
