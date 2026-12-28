# Commander London Mulligan Odds Coach and Rule-0 Free-Mulligan UX

Extends `crates/ef-mulligan-keep-coach/` (`#![forbid(unsafe_code)]`,
`wasm32-unknown-unknown`-clean, zero `Cargo.toml`/`Cargo.lock` edits) with
`commander_mulligan_odds.rs`:

- **Exact hypergeometric keep/ship odds** (`hypergeom_pmf`,
  `hypergeom_at_least_bps`) computed in overflow-free log space for `N <= 1000`
  and quantized to integer basis points (`0..=10_000`).
- **Commander opening-hand evaluator** (`evaluate_commander_opening_hand`):
  reports `hit_3_lands_by_t3_bps`, `hit_ramp_by_t2_bps`,
  `hit_commander_curve_bps`, signed `keep_vs_ship_delta_bps`, `MulliganVerdict`,
  concise coaching tip, and deterministic `ef_core::digest::fnv1a_64` digest.
- **Rule-0 free-mulligan UX** (`MulliganFormatPolicy`, `FreeMulliganTracker`):
  distinguishes 4-player Commander (1 free mulligan + optional Rule-0 extras)
  from competitive Bo1/Bo3 strict London mulligans.
- **London bottom-selection heuristic** (`select_commander_london_bottoms`):
  preserves combo pieces (`combo_piece_ids`), unique commander color-fixing
  sources, cheap ramp, and a minimum 2-land floor while bottoming surplus lands
  or high-MV cards deterministically.

## Zero-Escape Kani Proof Harnesses (`COMMANDER_MULLIGAN_KANI_HARNESS_COUNT = 2`)

1. `proof_free_mulligan_and_bottom_count_conservation`: arbitrary `hand_len`,
   `mulligans`, and `free_allowed`; proves `bottom <= hand_len`,
   `kept + bottom == hand_len`, and Rule-0 free mulligans never increase
   bottom count.
2. `proof_odds_bps_bounded_and_combo_protection_flag`: arbitrary numerator,
   denominator, and mana value; proves basis-point odds stay `<= 10_000` and
   combo piece protection strictly outranks equal-MV non-combo cards.
