# Commander Bot Privacy-Safe Odds, Deal Heuristic & Persona Envelope

## Overview

`crates/ef-commander-smart-bots/src/privacy_odds_and_persona_policy.rs` adds
three pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean
safeguards reusing `BotPersonality` and `ef_commander_live_session::fnv1a_64`
(`ef_core::digest::fnv1a_64`).

## Subsystems

1. **Privacy-Aware Hypergeometric Estimator (`estimate_public_only_threat_bps`)**
   - Uses `u128` fixed-point survival probability (`hypergeom_at_least_one_bps`)
     to bound `P(draw >= 1 target)` strictly in `0..=10_000` BPS.
   - When `decklists_visible == false`, `private_decklist_threat_bps` and
     `hidden_hand_threat_bps` are never read, guaranteeing zero hidden-zone
     leakage.
2. **Ante & Political Deal Heuristic (`evaluate_deal_proposal`)**
   - Unconditionally rejects deals that put unloseable starter decks
     (`RejectedStarterDeckProtected`) or permanent learned gem designs
     (`RejectedLearnedDesignProtected`) at risk, or propose Ante wagers when
     the bot is not opted in (`RejectedAnteNotOptedIn`).
   - Refuses deals feeding an imminent table leader (`>= 8_000` BPS threat)
     and differentiates acceptance margins across all five `BotPersonality`
     archetypes.
3. **Local-LLM Persona Prompt Envelope (`build_persona_prompt_envelope`)**
   - Enforces pure-ASCII, length-capped (`512` chars) offline prompts.
   - Runs `scrub_persona_spoilers` blocking gated late-arc aliases (including
     leetspeak, separator-punctuated, repeated-letter, and cross-whitespace
     obfuscations) prior to Book 5A (`spoiler_book_index < 6`).
   - Emits deterministic 16-hex FNV-1a envelope digests.

## Formal Kani Harnesses (`BOT_PRIVACY_KANI_HARNESS_COUNT = 2`)

Both harnesses are unconditional (zero assumption-escape primitives):

1. `proof_hidden_zones_zero_leak_when_decklists_hidden`
   - Verifies that two arbitrary pairs of private decklist and hidden hand
     inputs yield bit-exact identical estimates when
     `decklists_visible == false`.
2. `proof_threat_and_draw_scores_always_bounded_bps`
   - Verifies that `threat_bps` and `draw_hit_prob_bps` stay strictly within
     `0..=10_000` for all inputs.

## Verification

Offline verification covers:

- `cargo fmt -p ef-commander-smart-bots -- --check`
- `cargo clippy --offline -j 2 -p ef-commander-smart-bots --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-commander-smart-bots`
- `cargo test --offline -j 2 -p ef-commander-smart-bots -- --nocapture`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII scan (zero `U+2014`, zero absolute home-dir paths,
  zero AI attribution).
