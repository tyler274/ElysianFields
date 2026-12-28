# Bot AI Privacy Scoring and Integer Draw-Odds Bounds

Pure-Rust, zero-`unsafe`, `wasm32`-clean hardening module in
`crates/ef-mtg-bot-ai/src/privacy_scoring_and_bounds.rs`.

## Guarantees

1. **Privacy-Safe Scoring** (`score_bot_action_privacy_safe_pure`,
   `evaluate_privacy_safe_score`): Always zeros hidden hand scores, and zeros
   closed decklist contributions whenever `decklists_visible == false` or
   `DecklistVisibility != Open`. Reuses `ef_mtg_deckbuilder::DecklistVisibility`
   and `ef_core::digest::fnv1a_64` with zero new local hash helpers.
2. **Exact Pure-Integer Hypergeometric Draw Odds** (`hypergeom_at_least_exact_bps`):
   Zero floats; exact `0..=10_000` BPS endpoints for `k=0`, `successes=0`,
   `successes >= pop`, and `draws >= pop`, plus exact `u128` binomial sums up to
   `population = 100`.
3. **Bounded Lookahead Budget** (`LookaheadBudget`): Enforces a hard visited
   node ceiling preventing runaway search growth.

## Verification

- `cargo fmt -p ef-mtg-bot-ai -- --check`
- `cargo clippy -p ef-mtg-bot-ai --all-targets --offline --locked -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-mtg-bot-ai --offline --locked`
- `cargo test -p ef-mtg-bot-ai --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`

Two unconditional zero-escape `#[cfg(kani)]` harnesses verify zero hidden-input
leakage and bounded endpoint/lookahead invariants.
