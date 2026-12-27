# Mulligan Keep Score and London EV Delta Bounds

Pure-integer, zero-Bevy module in
`crates/ef-mulligan-keep-coach/src/opening_hand_keep_score_bounds.rs`.

## Guarantees

1. **Bounded opening-hand keep score (`evaluate_opening_hand_keep_score_pure`)**:
   - Reuses `MAX_SCORE_BPS` (`10_000`) and `digest::fnv1a_64`.
   - Scores land ratio (`0..=4_000`), 5-bit WUBRG color fixing (`0..=3_000`),
     and mana curve (`0..=3_000`) with hard sanity caps for zero-land
     (`<= 2_400`), all-land (`<= 2_600`), and uncastable-color (`<= 4_200`)
     hands.
2. **London mulligan expected-value delta (`london_mulligan_ev_delta_bps_pure`)**:
   - Bounds expected next-hand score in `0..=10_000` bps and EV delta in
     `[-10_000, 10_000]` bps.
   - Free mulligans never incur the per-card penalty, strictly dominating
     paid mulligans for identical deck baselines.
3. **Kani harnesses (zero assumption-escape primitives)**:
   - `prove_keep_score_bounded_and_structural_caps_hold`
   - `prove_london_mulligan_ev_delta_bounded_and_free_dominates`
