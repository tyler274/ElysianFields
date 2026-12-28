# G142.16 AI Odds, Fairness, and HSR Persona QA

Targeted offline regression coverage for `ef-mtg-bot-ai` and
`ef-live-ai-director` (`#![forbid(unsafe_code)]`, zero `Cargo.toml` /
`Cargo.lock` edits, zero runtime edits).

## Added Suites

1. `crates/ef-mtg-bot-ai/tests/g142_bot_ai_fairness_qa.rs` (3 tests):
   - `hypergeom_probability_boundaries_and_conservation`: verifies empty-deck,
     zero-outs, all-outs, and invalid-domain (`K > N`, `draws > N`) safety;
     exact PMF sum conservation and `CDF(x) + survival(x + 1) == 1.0` across
     Commander `(99, 36, 7)` and 60-card `(60, 4, 7)` queries; parity with
     integer `hypergeom_at_least_exact_bps`; and `PopulationTooLarge` at `101`.
   - `score_draw_plan_sanitizes_non_finite_heuristics_and_tracks_zero_outs`:
     feeds `NaN` / `INFINITY` heuristics and mana penalties across all 4
     `DrawPlanKind` variants, verifying strictly finite outputs in `[0.0, 1.0]`
     and negative `TutorTarget` adjustment on zero outs.
   - `fair_ai_hidden_info_isolation_spoiler_and_lookahead_budget`: verifies
     `hidden_hand_score` is unconditionally zeroed even under `Open`
     decklists, `closed_decklist_score` is zeroed under `Closed`, gated Book
     1-4B spoiler detection works via `concat!`, and `LookaheadBudget` halts
     strictly at `max_nodes`.
2. `crates/ef-live-ai-director/tests/g142_odds_persona_qa.rs` (3 tests):
   - `lazy_odds_cache_eviction_invalidation_and_hypergeom_bounds`: verifies
     `LazyOddsCache` capacity clamping (`0 -> 1`), oldest-entry eviction,
     digest-scoped invalidation, `at_least_one_bps + miss_all_bps == MAX_ODDS_BPS`,
     and `hypergeom_hit_bps_pure` bounds above `MAX_HYPERGEOM_POP`.
   - `banter_budget_cooldown_pod_cap_spoiler_and_commercial_gate`: verifies
     empty/oversized line rejection, non-monotonic tick rejection, cooldown and
     pod-cap enforcement, Book 1-4B spoiler scrubbing vs Book 5A+ pass-through,
     and `DIRECTOR_COMMERCIAL_FALLBACK_UUID` routing under `Commercial`.
   - `weather_reaction_thunder_bounds_and_deterministic_digests`: verifies
     `343 m/s` storm propagation clamping (`20_000` m, `1_500` ms lag,
     `u64::MAX` saturation), zero delay on non-storm weather, hidden-threat
     isolation, and deterministic 16-hex digests.

## Findings

Zero blocking bugs uncovered. Existing unconditional Kani proofs and
fail-closed runtime guards match every tested contract.

## Verification Gates

- `cargo fmt -p ef-mtg-bot-ai -p ef-live-ai-director -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-mtg-bot-ai -p ef-live-ai-director --all-targets -- -D warnings`: PASS (0 warnings, 3.21s)
- `cargo test -j 2 --offline --locked -p ef-mtg-bot-ai -p ef-live-ai-director --lib --tests`: PASS (`90/90`)
  - `ef-mtg-bot-ai`: `44/44` (lib `7`, `bot_ai` `7`,
    `draw_odds_and_llm_tests` `8`,
    `g140_bot_ai_odds_and_decision_qa_tests` `3`,
    `g140_mtg_bot_ai_audit_tests` `2`, `g140_mtg_bot_ai_qa_tests` `4`,
    `g142_bot_ai_fairness_qa` `3`, `mcts_commander_tests` `6`,
    `mulligan_mana_and_combat_eval_bounds_tests` `2`,
    `privacy_scoring_and_bounds_tests` `2`)
  - `ef-live-ai-director`: `46/46` (lib `0`,
    `g140_live_ai_director_audit_tests` `4`,
    `g140_live_ai_director_qa_tests` `6`, `g142_odds_persona_qa` `3`,
    `lazy_odds_cache_and_banter_budget_tests` `2`, `live_ai_director_tests` `18`,
    `llm_persona_tests` `8`, `weather_reactions_and_privacy_tests` `5`)
- `python3 scripts/check_wall.py`: PASS (`3644 file(s) scanned, 0 violations`)
