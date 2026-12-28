# G140 Bot AI Draw-Odds and Decision Scoring Integration QA

Integration QA suite added at
`crates/ef-mtg-bot-ai/tests/g140_bot_ai_odds_and_decision_qa_tests.rs` reusing the
existing public API of `ef-mtg-bot-ai`.

## Verified Invariants

1. **Hypergeometric Draw-Odds Bounds and Monotonicity**:
   - `hypergeom_at_least_k_bps`, `hypergeom_at_least_exact_bps`, `hypergeom_pmf`,
     `hypergeom_cdf`, and `hypergeom_survival` stay bounded in `[0.0, 1.0]` /
     `0..=10_000` bps and finite.
   - Non-decreasing in both remaining copies (`successes_k`) and draws (`draws_n`).
   - Safe on empty deck (`0`), zero outs, guaranteed draw, and oversized draw/copy
     inputs.
2. **Deterministic Tie-Breaking, Mana Reservation, and Lethal Detection**:
   - `select_best_bot_line` breaks equal expected-value ties by lowest `line_id`
     independently of input order, handles empty candidate slices, and honors reserved
     mana for sorcery-speed lines while keeping instant interaction eligible.
   - `detect_lethal_attack_pure` handles non-lethal, life-lethal, 21-commander-damage
     lethal, and saturating `u32::MAX` bounds cleanly.
3. **Persona Weights, Archetype Draw-Plan Scoring, and Privacy Safety**:
   - All entries from `all_hsr_personalities()` have finite weights in `[0.0, 1.0]` and
     pass `contains_restricted_spoiler` checks.
   - `score_draw_plan_with_odds` stays finite and bounded across all 10
     `DeckArchetype` values on empty, zero-out, and guaranteed snapshots.
   - `score_bot_action_privacy_safe_pure` zeroes hidden hands unconditionally and zeroes
     closed decklists when `decklists_visible == false`.
