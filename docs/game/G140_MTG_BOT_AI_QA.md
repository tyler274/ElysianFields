# G140.143: MTG Bot AI Legal Policy, Odds Bounds & Determinism QA

Scope: headless pure-Rust QA coverage for `crates/ef-mtg-bot-ai` complementing
`g140_bot_ai_odds_and_decision_qa_tests.rs` across empty legal sets, mana
reservation / search-depth bounds, privacy-safe receipts, hypergeometric error
guards, threat tie-breaking, and CR 701.15 Goad compliance.

## Covered Invariants

1. **Empty Legal Sets & Empty Seat Panic-Freedom** (`empty_legal_sets_and_empty_seat_lists_are_panic_free`)
   - Verifies `choose_multiplayer_action` with `LegalActionFlags::NONE` and empty
     seat lists across all archetypes returns `PassPriority` with pure-ASCII rationale.
   - Verifies `evaluate_multiplayer_threats` on empty and solo-evaluator slices,
     `select_best_bot_line` on empty candidates, and ASCII `BotAiError` strings.

2. **Mana Reservation, Search Depth & Line Scoring Bounds** (`mana_reservation_search_depth_and_line_scoring_bounds_hold`)
   - Verifies `compute_mana_reservation_pure` conservation across `0`, capped, and
     `u16::MAX` inputs.
   - Verifies `clamp_search_depth_pure`, monotonic `step_search_depth_pure`,
     `clamp_odds_bps_pure`, and overflow-free `score_draw_odds_line_pure` at `i32::MIN`/`i32::MAX`.

3. **Privacy Receipts, Hypergeometric Endpoints & Lookahead Budget** (`privacy_receipt_hypergeom_endpoints_and_lookahead_budget_hold`)
   - Verifies `evaluate_privacy_safe_score` strips hidden hands unconditionally and
     closed decklists unless `DecklistVisibility::Open`, emitting deterministic 16-hex digests.
   - Verifies `hypergeom_at_least_exact_bps` population ceiling error, `step_lookahead_budget_pure`
     termination at `DEFAULT_MAX_LOOKAHEAD_NODES`, `combine_independent_any_bps`, and
     pure-ASCII `format_bps_percent`.

4. **Threat Tie-Breaking, Combo Hold & Goad Compliance** (`threat_tiebreak_combo_hold_goad_and_seed_determinism_hold`)
   - Verifies order-independent ascending `PlayerId` tie-breaking, evaluator exclusion,
     CR 701.15 non-goader attack restrictions, and deterministic `HoldInteraction` selection
     against a combo opponent with open mana.

## Verification Files

- `crates/ef-mtg-bot-ai/tests/g140_mtg_bot_ai_qa_tests.rs`
- `docs/game/G140_MTG_BOT_AI_QA.md`
