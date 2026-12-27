# Arena Draw-Odds Overlay and Offline Local-LLM Bot Contracts

This document specifies the MTG Arena-style hypergeometric draw-odds and
land-curve probability engine (`draw_odds`) and the offline deterministic HSR
character personality and local-LLM decision contract (`llm_personality`) in
`ef-mtg-bot-ai`.

Both modules are `#![forbid(unsafe_code)]`, `wasm32`-clean, free of Bevy
dependencies, and require zero live network calls.

## 1. Hypergeometric Draw-Odds Engine (`src/draw_odds.rs`)

`ef-mtg-bot-ai` exposes two complementary probability layers:

- **Exact integer basis points (`src/probability.rs`)**: `hypergeom_pmf_bps` and
  `hypergeom_at_least_k_bps` return deterministic integer basis points
  (`0..=10_000`) for fairness-critical tracking and compact overlay badges.
- **Overflow-safe `f64` overlay math (`src/draw_odds.rs`)**:
  - `ln_binom(n, k)` uses a direct log-ratio sum for small indices (`r <= 64`)
    and a 9-term Lanczos `ln(Gamma(x))` approximation (`g = 7`) for larger
    populations to avoid factorial overflow.
  - `hypergeom_pmf(N, K, n, x)` computes `P(X = x)` strictly inside `[0.0, 1.0]`.
  - `hypergeom_cdf(N, K, n, max_hits)` computes `P(X <= max_hits)` by summing the
    shorter tail for numerical stability.
  - `hypergeom_survival(N, K, n, min_hits)` computes `P(X >= min_hits)` by
    summing the shorter tail.
  - `hypergeom_expected_value(N, K, n)` computes `E[X] = n * K / N`.

Degenerate inputs (`N = 0`, `K = 0`, `K > N`, `n > N`) return clean finite
values (`0.0` or `1.0` where defined by empty-draw identities) with zero `NaN`,
zero `Inf`, and zero panics.

### Snapshot, Query, and Report Types

- `DrawOddsCategory`: `Land`, `Creature`, `Removal`, `Ramp`, `BoardWipe`,
  `Counterspell`, `ComboPiece`, and `SpecificCard(String)`.
- `LibraryOddsSnapshot`: holds player-known `remaining_library`, tracked
  `LibraryCardEntry` rows, `on_play`, and `opening_hand_size` (default `7`).
  Category and outs counts are clamped strictly to `remaining_library`.
- `DrawOddsQuery`: selects categories (defaults to the 7 standard categories),
  draw horizons (defaults to `[1, 2, 3, 5, 7]`), `on_play`,
  `current_lands_secured`, `min_target_hits`, and explicit
  `remaining_outs_card_ids`.
- `DrawOddsReport`: returns per-category multi-horizon probabilities
  (`at_least_one`, `at_least_two`, `exact_zero`, `expected_hits`), Turn `1..=7`
  land-curve odds, and remaining-outs odds.

### Land-Curve Modeling (Turns 1..=7)

- Pre-game (`compute_land_curve_odds`):
  - On the play: `cards_seen = opening_hand_size + (turn - 1)`.
  - On the draw: `cards_seen = opening_hand_size + turn`.
  - Evaluates `P(X >= turn)` from the full deck and land counts.
- Mid-game (`compute_remaining_land_curve_odds`):
  - Computes `lands_needed = turn.saturating_sub(current_lands_secured)` over
    upcoming draws from the remaining player-known library.

### Sample Odds (Verified Exact Hypergeometric Values)

60-card deck, 24 lands, 7-card opening hand:

- Turn 4 on the play (10 cards seen, >= 4 lands): `63.2%` (`0.6318`)
- Turn 4 on the draw (11 cards seen, >= 4 lands): `72.6%` (`0.7259`)
- 4-of combo piece in 60 cards: `n=1` `6.67%` (`0.0667`), `n=3` `19.0%`
  (`0.1899`), `n=5` `30.1%` (`0.3006`), `n=7` `40.0%` (`0.3995`)

99-card Commander deck, 36 lands, 7-card opening hand:

- Turn 4 on the play (10 cards seen, >= 4 lands): `52.7%` (`0.5269`)
- Turn 4 on the draw (11 cards seen, >= 4 lands): `62.1%` (`0.6209`)

### Bot Heuristic Integration

`score_draw_plan_with_odds(snapshot, candidate, archetype)` scores four
decision kinds (`MulliganKeep`, `MulliganShip`, `TutorTarget`, `CantripSelect`)
by combining the caller's baseline score with exact hypergeometric hit odds,
Turn `1..=target_land_turn` land-curve probability, expected hits, archetype
weights (`combo_focus`, `interaction_hold`), and mana expenditure penalty.

## 2. Offline HSR Personalities and Local-LLM Contracts (`src/llm_personality.rs`)

No HTTP clients or live network calls exist anywhere in `ef-mtg-bot-ai`.
Optional local-LLM orchestration interacts exclusively through a deterministic
JSON contract.

### Eight Canonical HSR Bot Personas

`HsrBotCharacter` defines deterministic play-style weights (`aggression`,
`tempo`, `combo_patience`, `politics_betrayal`, `bluffing`), faction metadata,
default Commander archetypes, and deterministic template banter across 10
`MatchBanterEvent` variants:

- `Kafka` (Stellaron Hunters, velvet measured tone, high bluff/politics)
- `SilverWolf` (Stellaron Hunters, dry gamer tone, high tempo/bluff)
- `Jingliu` (Xianzhou Luofu, icy precise tone, peak aggression)
- `Herta` (Genius Society, brisk dismissive tone, peak combo patience)
- `Aventurine` (IPC, silky gambler tone, peak politics/bluff)
- `Firefly` (Stellaron Hunters, earnest resolved tone, strong aggression)
- `FuXuan` (Divination Commission, solemn analytical tone, high patience)
- `Stelle` (Astral Express, deadpan grounded tone, balanced pragmatism)

### Fail-Closed Prompt Construction (`LocalLlmBotPrompt`)

`LocalLlmBotPrompt::build(req)` enforces information fairness and clean text:

- **Hidden state always dropped**: `hidden_hand_cards`, `hidden_library_order`,
  and `opponent_secret_notes` never enter `opponents` or `user_prompt_json` in
  either visibility mode.
- **Closed visibility redaction**: mirrors `DecklistVisibility::Closed` via
  `DecklistVisibilityMode::Closed`. When `Closed` is active,
  `open_decklist_remaining` is forced to `None` and omitted from JSON, and
  `closed_visibility_redacted` is set to `true`.
- **Open visibility**: permits only public `open_decklist_remaining` copy counts
  while keeping opponent hands and library order strictly hidden.
- **Spoiler firewall and ASCII hygiene**: all user-facing strings, legal
  descriptions, banter lines, and prompts are scrubbed with `scrub_spoiler_text`
  (case-insensitive restricted-token redaction plus printable ASCII filtering).

### Strict Decision Validation and Deterministic Fallback

`parse_or_fallback_bot_decision(raw_json, prompt, fallback, character, seed)`
accepts a `LocalLlmBotDecision` JSON payload only when all gates pass:

1. Valid JSON matching schema version `LLM_CONTRACT_VERSION` (`1`).
2. Zero restricted spoiler tokens in `action_id`, `card_id`, `banter_line`, or
   `reasoning_short`.
3. Non-empty printable ASCII `banter_line`.
4. `action_id` exists in `prompt.legal_action_ids` and matches the corresponding
   `LegalActionOption`.
5. `action_kind` matches the whitelisted option.
6. `target_player` matches the whitelisted option and never targets `bot_seat`.
7. `card_id` matches the whitelisted option and `prompt.legal_card_ids`.

Any failure rejects the payload with a typed `DecisionFallbackReason` and
returns the deterministic engine `fallback` paired with the character's
`MatchBanterEvent::IllegalActionFallback` template line.

## 3. Verification

Run offline verification for `ef-mtg-bot-ai`:

```sh
CARGO_BUILD_JOBS=2 cargo fmt -p ef-mtg-bot-ai -- --check
CARGO_BUILD_JOBS=2 cargo clippy --offline -j 2 -p ef-mtg-bot-ai --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p ef-mtg-bot-ai
python3 scripts/check_wall.py
```
