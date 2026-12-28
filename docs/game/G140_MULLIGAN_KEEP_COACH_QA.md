# G140 Mulligan Keep Coach QA

Integration QA suite `crates/ef-mulligan-keep-coach/tests/g140_mulligan_keep_coach_qa_tests.rs`
validates three contracts strictly through the public API of `ef-mulligan-keep-coach`
(`#![forbid(unsafe_code)]`, pure ASCII):

1. **London keep-score bounds, sanity caps, and EV deltas**:
   Verifies component ceilings (`4_000`/`3_000`/`3_000` BPS), zero-land, all-land, and
   uncastable-color sanity caps, free-vs-paid mulligan EV dominance, `AUTO_KEEP_FLOOR_BPS`
   auto-keep gating, and sensitivity of `opening_hand_score_digest`.
2. **Commander hypergeometric odds, free mulligans, and combo bottom protection**:
   Verifies `prob_to_bps` handling of `NaN`/`Inf`/out-of-range values, exact PMF summation
   to `1.0`, `FreeMulliganTracker` transitions and bottom-count conservation, combo-piece
   and minimum-land protection during `select_commander_london_bottoms`, and deterministic
   `evaluate_commander_opening_hand` output.
3. **Showcase determinism and JSON round-tripping**:
   Verifies repeat equality, non-zero digest, strong-keep verdict, and serde JSON round-trip
   for `showcase_mulligan_keep_coach()`.
