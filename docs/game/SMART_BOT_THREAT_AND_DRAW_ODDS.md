# Smart Bot 4-Player Threat Evaluation & Bounded Draw Odds

Pure-integer, zero-Bevy, `wasm32`-clean Commander threat ranking and bounded
hypergeometric draw-odds helpers in `ef-commander-smart-bots::threat_eval_and_draw_odds_bounds`.

## Design Invariants

- **Strict public-info input**: `OpponentThreatInput` accepts only public zone
  counts (life total, commander damage, battlefield power/evasion, visible combo
  pieces/tutors, hand count, extra draws, Monarch crown, truce flag).
- **Bounded factor caps** (summing to `10_000` BPS before optional Monarch/truce
  modifiers and final clamp to `0..=10_000`):
  - Commander damage proximity: `0..=3_500` BPS (urgent override at `URGENT_COMMANDER_DAMAGE_THRESHOLD`, lethal at CR 903.10a `21`).
  - Board power & evasion: `0..=2_500` BPS.
  - Public combo pieces & tutors/engines: `0..=2_500` BPS.
  - Card advantage (hand size + extra draws): `0..=1_500` BPS.
  - Truce discount (`1_200` BPS) is suppressed whenever an opponent reaches
    urgent commander damage.
- **Deterministic 4-player pod ranking**: `evaluate_four_player_pod_threats`
  excludes the viewer and eliminated seats, sorts descending by `total_bps`, and
  breaks ties by ascending `seat_index`.
- **Bounded integer hypergeometric draw odds**:
  - `min_hits == 1` delegates directly to `hypergeom_at_least_one_bps`.
  - `min_hits` in `2..=4` uses a mass-conserving fixed-point `u128` DP with
    scale `1_000_000_000` and zero floats, zero overflow, and safe denominators.
  - `evaluate_draw_odds_checked` fails closed on zero population, `successes > population`,
    `draws > 20`, or `min_hits > 4`.
- **Formal verification**: Two unconditional `#[cfg(kani)]` harnesses prove
  component bounds, monotonicity, urgent-truce suppression, draw-odds
  boundedness, and threshold monotonicity.
