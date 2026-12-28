# MCTS + Hypergeometric Draw-Odds Commander AI Benchmark

Pure-ASCII architectural summary and measured CPU soak benchmark for
`crates/ef-mtg-bot-ai/src/mcts_commander.rs`. The crate enforces
`#![forbid(unsafe_code)]`, performs zero external network I/O, and compiles
cleanly for `wasm32-unknown-unknown` with zero new dependencies.

## 1. Architecture

1. **Privacy Redaction (`CommanderDeckPrivacy`, `OpponentDeckView`)**
   - `HostValidationOnly` (default, maps from `DecklistVisibility::Closed`):
     exposes neither opponent commander names nor registered decklist cards.
   - `RevealCommandersOnly`: reveals commander names while keeping decklists
     strictly empty.
   - `FullOpenDecklists` (maps from `DecklistVisibility::Open`): reveals
     registered decklist cards while keeping library draw order and hidden hand
     contents excluded.
   - `CommanderMctsPlanner::plan_turn` accepts only `OpponentDeckView` values
     produced by `redact_opponent_deck_view`, preventing direct access to
     host-side hidden decklist inputs.

2. **Hypergeometric Draw-Odds Weighting (`DrawOddsContext`)**
   - Reuses exact overflow-safe integer basis-point combinatorics from
     `probability.rs` (`next_n_draws_odds_bps`, `BPS_SCALE`).
   - Computes `(removal_bps, combo_bps, land_bps, interaction_bps)` for the
     evaluator's own library and estimates each opponent's interaction holding
     probability solely from public remaining library counts and prior/observed
     interaction copies.

3. **4-Player Threat Table & Sandbagging (`ThreatTable`, `compute_archenemy_exposure`)**
   - Composes `evaluate_multiplayer_threats` (commander damage approaching 21,
     board power, combo assembly, open mana, Monarch CR 724, Initiative CR 725,
     Goad CR 701.15) with redacted opponent interaction odds and crown pressure.
   - `compute_public_threat_proxy` mirrors multiplayer table focus-fire
     perception, and `compute_archenemy_exposure` measures how far ahead of the
     strongest alive opponent the evaluator sits.
   - In 3+ player pods, the planner penalizes premature threat spikes and holds
     interaction or plays land while opponents trade damage, then pivots to
     lethal targeting and closing pressure once opponents weaken or 1v1 begins.

4. **Finite UCT/MCTS Search (`CommanderMctsPlanner`, `compute_uct_score`)**
   - Sanitizes non-finite `f64` inputs (`NaN`, `+Inf`, `-Inf`) to `0.0`, clamps
     mean values to `[0.0, 1.0]`, and assigns a finite ceiling
     (`UNVISITED_UCT_BASE + clamped_c`) to unvisited candidates.
   - Filters goad-illegal `AttackTarget` candidates whenever non-goader
     opponents remain (CR 701.15).
   - Models opponent target selection by highest public threat proxy during
     bounded rollouts (`rollout_depth` clamped `1..=8`, `simulations` clamped
     `1..=4096`).

5. **Formal Verification (`#[cfg(kani)]`)**
   - `verify_uct_score_finite_and_bounded`: proves the integer-scaled BPS UCT
     model stays bounded in `0..=20_000` with zero overflow or division-by-zero
     and prioritizes unvisited actions.
   - `verify_privacy_redaction_blocks_hidden_cards`: proves hidden decklists are
     never exposed under `HostValidationOnly` or `RevealCommandersOnly` and
     commanders are never exposed under `HostValidationOnly`.

## 2. Measured 100-Game 4-Player Commander Soak (CPU Only)

Run via `cargo test --offline -j 2 -p ef-mtg-bot-ai -- --nocapture`
(Linux x86_64, `dev` profile `[unoptimized + debuginfo]`, NOT GPU,
`CommanderDeckPrivacy::HostValidationOnly`, `simulations = 48`,
`rollout_depth = 3`, `draw_odds_weight = 0.35`, `politics_weight = 0.25`,
seed `0xCAFE_BABE_1234_5678`, rotated starting seat and rotated archetypes):

| Metric | Before Sandbagging (`[G117.3]`) | After Sandbagging (`[G119.3]`) |
| --- | --- | --- |
| Games played | `100` | `100` |
| MCTS wins (Seat 0) | `6` (`6.0%`) | **`96` (`96.0%`)** |
| Baseline heuristic wins (Seats 1, 2, 3) | `[43, 11, 40]` | `[0, 0, 4]` |
| Average turns per game | `11.72` | `11.86` |
| Max turns observed | `13` (cap `30`) | `13` (cap `30`) |
| Total decisions evaluated | `3638` | `3683` |
| Panics / NaNs / hangs | `0` | `0` |
| Single-decision CPU latency `p50` (`n=200`, dev) | `51.5 us` | `79.9 us` |
| Single-decision CPU latency `p95` (`n=200`, dev) | `61.0 us` | `83.6 us` |
| Single-decision CPU latency `p99` (`n=200`, dev) | `89.6 us` | `91.7 us` |

### Why Sandbagging Flipped the 4-Player Soak

Before tuning, the planner greedily assembled early combo pieces while all
three baseline seats were healthy, drawing immediate 3v1 focus-fire. Modeling
each opponent's threat-proxy targeting inside rollouts plus adding
`compute_archenemy_exposure` and lethal-finish target evaluation allows the
MCTS bot to stay below the table leader's visible threat profile during turns
2-5, preserve life and interactive mana while baselines trade down, and close
out weakened seats into winning 1v1 endgames -- all under `80 us` `p50` on CPU
with zero changes to baseline bot logic.

## 3. Verification Commands

Run offline with `CARGO_BUILD_JOBS=2` and `-j 2`:

```bash
cargo fmt -p ef-mtg-bot-ai -- --check
cargo clippy --offline -j 2 -p ef-mtg-bot-ai --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-mtg-bot-ai
cargo test --offline -j 2 -p ef-mtg-bot-ai -- --nocapture
python3 scripts/check_wall.py
```
