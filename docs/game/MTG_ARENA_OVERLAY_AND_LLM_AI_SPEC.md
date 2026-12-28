# MTG Arena Overlay & LLM AI Specification

Status: Active Design Contract (`DAB-1836` / `G96.1`)
Crates: `ef-mtg-bot-ai::probability`, `ef-commander-smart-bots::probability_policy`
Format Scope: 100-card Commander, 60-card Constructed, 40-card Limited Draft
Safety Invariants: `#![forbid(unsafe_code)]`, `wasm32`-clean, offline-by-default, zero hidden-information cheating, pure ASCII

---

## 1. Purpose

This specification defines the single deterministic probability contract shared by:

1. The **Companion Overlay Layer** (drawing inspiration from Untapped.gg, MTGA Assistant, MTG Arena Tool, and 17Lands).
2. The **Competitive Commander AI Layer** (`ef-commander-smart-bots::probability_policy`).
3. The **Local LLM HSR Character Personality & Aeon Aha Dynamic Audio/Narration Director Layer**.

All probability values are represented as exact integer basis points (`u32` in `0..=10_000`, where `10_000 = 100.0%`). Floating-point math is excluded from the core engine so results are bit-identical across x86_64 and `wasm32-unknown-unknown` with zero `NaN` or `Inf` failure modes.

---

## 2. Companion Overlay Synthesis

| Overlay Feature | Reference Tools | Public Inputs Allowed | Engine Output |
| --- | --- | --- | --- |
| Remaining Decklist & Draw Odds | Untapped.gg, MTGA Assistant, MTG Arena Tool | Player's own known decklist minus player's own public zones and own hand | `DeckOddsSnapshot` with exact `%` draw-1 / next-3 / next-5 odds per card and `CardCategory` (`Land`, `Removal`, `Ramp`, `Threat`, `Draw`, `Interaction`, `Out`) |
| Opponent Seen-Cards & Interaction Estimator | Untapped.gg, MTG Arena Tool | Strictly public zones: battlefield, graveyard, exile, command zone, stack, revealed cards | `OpponentSeenTracker` reporting seen count, estimated remaining interaction, unseen pool size, and open-mana interaction threat in bps |
| Mulligan Land-Drop EV | Untapped.gg, MTGA Assistant | Opening hand composition plus remaining deck land and early-play counts | `MulliganOddsReport`: turn `1..=4` land-drop probability, early-play probability, `keep_ev_bps` vs London Mulligan `mulligan_ev_bps` |
| Limited Draft GIH / Synergy Ratings | 17Lands | Offline-cached card rating tables (GIH WR, IWD, archetype synergy deltas) | Optional overlay badge column sorted by synergy-adjusted pick EV; offline-only with zero network calls during match play |
| Collapsible Side-Rail Geometry | Untapped.gg, MTGA Assistant | Viewport aspect ratio, active phase, user expand/collapse toggle | Docked left/right rail (max 18% viewport width expanded, 48px icon strip collapsed), low-opacity backdrop, zero center-board or combat-math occlusion |

### 2.1 Non-Intrusive Side-Rail Layout Contract

- **Collapsed state (default on small/mobile viewports):** Compact pill strip showing `Next Land %`, `Next Out %`, and `Opp Interaction %`.
- **Expanded state:** Two tabbed drawers:
  - **My Deck:** Remaining cards grouped by `CardCategory`, displaying integer-rounded pure-ASCII percentages (e.g., `"42.3%"`, `"0.0%"`, `"100.0%"`).
  - **Table Reads:** Per-opponent seen cards grouped by `PublicZoneSource` (`Battlefield`, `Graveyard`, `Exile`, `CommandZone`, `Stack`, `Revealed`) and estimated probability of holding playable instant-speed interaction given public `hand_count` and `open_mana`.
- **Combat/stack yield rule:** When the stack is non-empty or blockers are declared, the rail auto-reduces opacity and never covers targeting arrows, life totals, or commander-damage badges.

### 2.2 Strict Public-Information Firewall

The overlay and AI MUST NEVER inspect hidden opponent hand identities or library ordering.

- `PublicZoneSource` intentionally omits `Hand` and `Library` variants so hidden zones cannot be recorded in `OpponentSeenTracker` at the type level.
- Opponent `hand_count` and `library_count` are used strictly as integer sample sizes for hypergeometric probability estimates against the unseen deck complement.
- Duplicate public transitions (for example, a spell moving `Stack -> Battlefield -> Graveyard`) are deduplicated by `ObjectId` so remaining-interaction counts never drift negative or double-count.

---

## 3. Exact Hypergeometric Math Contract

Implemented in `crates/ef-mtg-bot-ai/src/probability.rs`:

- `hypergeom_pmf_bps(pop_n, successes_k, draws_n, hits_x) -> u32`
  Exact `C(K, x) * C(N - K, n - x) / C(N, n)` rounded half-up to `0..=10_000`.
- `hypergeom_at_least_k_bps(pop_n, successes_k, draws_n, min_hits) -> u32`
  Exact cumulative tail sum computed over exact integer numerators before a single half-up division by `C(N, n)`.
- `next_n_draws_odds_bps(remaining_lib, remaining_hits, draws) -> u32`
  Exact probability of drawing at least 1 hit in the next `draws` cards (clamping `draws` and `remaining_hits` to `remaining_lib` for late-game library queries).
- `format_bps_percent(bps) -> String`
  Pure-ASCII tenths-percent formatter (e.g., `4234 -> "42.3%"`, `9995 -> "100.0%"`).

Arithmetic uses an internal zero-dependency, exact little-endian `BigUint` with binary-search half-up division. Even 100-card Commander binomials such as `C(99, 50)` execute deterministically in microseconds with zero overflow and zero floating-point drift.

---

## 4. Competitive Commander AI Integration

Implemented in `crates/ef-commander-smart-bots/src/probability_policy.rs`:

1. **London Mulligan Keep EV (`choose_mulligan_with_odds`)**
   - Evaluates exact turn `1..=4` land-drop probabilities using opening-hand lands and remaining library counts.
   - Evaluates early-play probability (MV <= 2 spell or ramp source by turn 2).
   - Factors Commander's free first mulligan (`mulligans_taken == 0`) so marginal 7-card hands ship aggressively when a fresh 7 beats the current keep EV, while later mulligans account for London bottoming cost.
   - Produces deterministic `keep_ev_bps`, `mulligan_ev_bps`, `land_drop_odds_bps: [u32; 4]`, `early_play_odds_bps`, and pure-ASCII rationale.

2. **Playing to Outs (`evaluate_play_to_outs_line`)**
   - Accepts candidate lines with immediate board/tempo value (`immediate_value_bps`), `outs_unlocked`, `remaining_library`, `draws_available`, and `exposes_to_interaction`.
   - Computes exact `draw_out_bps` via `next_n_draws_odds_bps`.
   - **Behind posture:** Upweights lines that maximize draw-to-outs probability (e.g., card draw, selection, board-wipe outs) rather than low-ceiling stalling lines.
   - **Ahead posture:** Downweights high-variance lines exposed to opponent interaction (`interaction_threat_bps`) to protect the winning board state.

3. **Opponent Interaction Threat (`estimate_opponent_interaction_threat`)**
   - Populates `OpponentSeenTracker` strictly from `RedactedTableSnapshot` public zones (`battlefield`, `graveyard`, `exile_zone`, `command_zone`, `stack_top_to_bottom`).
   - Uses each opponent's public `hand_count` and `estimate_open_mana` to calculate per-seat `hand_interaction_bps` and `playable_interaction_bps`.
   - Computes table-wide `any_opponent_holds_bps` as the exact complement product `1 - prod(1 - p_i)` in integer basis points.

4. **Information-Set Rollout Scoring**
   - Future rollout evaluators sample unseen opponent cards strictly from the remaining public complement `(deck_prior - seen_public_cards)` rather than oracle peeking.
   - Candidate action utilities combine immediate board EV, out-draw equity, and expected punishment cost weighted by `any_opponent_holds_bps`.

---

## 5. Local LLM HSR Personality & Aeon Aha Dynamic Audio/Narration Bridge

Exact probabilities feed an optional, offline-first narration and table-talk director without altering deterministic game logic:

### 5.1 Telemetry Packet (Read-Only Input to Director)

```json
{
  "seat": 1,
  "personality": "herta_combo_control",
  "turn_number": 5,
  "decision_kind": "hold_interaction",
  "next_land_bps": 3840,
  "next_out_bps": 2410,
  "opponent_interaction_bps": 6120,
  "mulligan_keep_ev_bps": 7250,
  "behind_posture": false,
  "narrator_fallback_uuid": "00613a3b-6460-4b4c-81df-13b06418310e"
}
```

### 5.2 Personality Conditioning Rules

- **Herta (Combo/Control):** Quotes exact odds when holding mana or punishing low-probability topdecks.
- **Bronya (Tempo/Midrange):** Comments on curve consistency (`land_drop_odds_bps`) and protecting leading boards.
- **Jing Yuan (Token/Aggro):** Focuses on lethal clock windows and ignoring low-probability opponent blowouts.
- **Aventurine (High-Roll/Politics):** Celebrates narrow draw-to-outs hits (`next_out_bps < 1500`) and bluffs against open mana.
- **Stelle (Opportunist):** Deadpan reactions to tapped-out tables and improbable topdecks.

### 5.3 Aeon Aha Narrator, Licensing, and Spoiler Firewall

- **Canonical fallback lock:** Under `DistributionProfile::Commercial`, any non-commercial cloned voice asset MUST fail closed and fall back to an OmniVoice `design_prompt` or the canonical commercial-safe narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e` (`Aha - Calibre narrator`).
- **Dynamic audio cues:** When `next_out_bps` drops below `1500` while behind or `opponent_interaction_bps` exceeds `6000` on a decisive turn, the audio director may escalate tension stems and trigger an Aeon Aha commentary beat.
- **Spoiler firewall:** Narration prompts and generated overlay commentary for Books 1-4B MUST remain strictly spoiler-safe and never expose future-volume entity identities or endgame secrets.
- **Offline determinism:** If no local LLM runtime is configured or enabled, the director falls back deterministically to the character's static pure-ASCII bark pool with zero network requests and zero impact on match legality or `replay_digest`.

---

## 6. Verification Checklist

1. Exact closed-form hypergeometric checks: Vandermonde PMF sum equals `100.0%`, boundary identities (`draws = 0`, `hits = 0`, `hits = pop_n`, pigeonhole guarantees), and 100-card Commander stress queries without overflow.
2. Public-info invariance: swapping hidden opponent hand identities or reordering opponent libraries yields bit-identical `OpponentSeenTracker` counts, `InteractionThreatEstimate`, and AI decisions.
3. Strategic EV benchmark: deterministic 4-player Commander simulations verify zero rejected commands, strict redaction integrity, and measurable EV advantage of probability-driven policies over naive/random baselines.
4. Pure-ASCII docs, `#![forbid(unsafe_code)]`, `clippy -D warnings`, and `wasm32-unknown-unknown` build cleanliness.
