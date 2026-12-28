# G140 Audit: `ef-mtg-bot-ai`

- **Crate**: `crates/ef-mtg-bot-ai`
- **Branch**: `feat/g140-mtg-bot-ai-audit`
- **Scope**: `src/` hardening + focused audit regression test suite (zero `Cargo.toml` / `Cargo.lock` changes).

## Findings and Fixes

1. **Obfuscated spoiler-scrub bypass (`src/llm_personality.rs`)**:
   - `contains_restricted_spoiler` detected tokens split by zero-width formatting characters, control characters, whitespace, or separator punctuation, whereas `scrub_spoiler_text` converted non-printable bytes to spaces and only matched contiguous substrings. Inputs such as zero-width-split or hyphen-split tokens therefore stayed flagged after scrubbing.
   - Added `match_obfuscated_spoiler_span` inside `scrub_spoiler_text` so any split/obfuscated match spanning ignored characters is replaced end-to-end with `"[redacted]"`, guaranteeing pure printable ASCII and `!contains_restricted_spoiler(&scrub_spoiler_text(s))`.

2. **Signed `i32::MIN` negation overflow, truncating cast, and soak cap (`src/mcts_commander.rs`)**:
   - `compute_threat_alignment` previously evaluated `(-cand.life_delta).clamp(0, 25)` and `simulate_rollout_value` / `apply_soak_action` evaluated `(-cand.life_delta) as u32 / 2`, which overflow/panic when `cand.life_delta == i32::MIN`. Replaced with `saturating_neg()` and `unsigned_abs() / 2`.
   - `apply_soak_action` now uses `saturating_add(cand.power_delta).max(0)` on `total_power`.
   - `build_threat_table` now uses `u32::try_from(b.cards_in_hand).unwrap_or(u32::MAX).min(7)` instead of truncating `as u32`.
   - Added `pub const MAX_SOAK_GAMES: u32 = 1_000;` ceiling in `run_commander_soak` to bound allocations and runtime on extreme inputs.

3. **Tail-term overflow guard (`src/draw_odds.rs`)**:
   - Switched `(max_hits - min_possible) + 1` in `hypergeom_cdf` and `(max_possible - min_hits) + 1` in `hypergeom_survival` to `.saturating_add(1)`.

4. **Verified invariants**:
   - `#![forbid(unsafe_code)]` enabled at crate root (`src/lib.rs`).
   - All 10 `src/*.rs` files are pure ASCII with zero production `unwrap()` / `expect()` / `panic!` calls and all float sorts using `.total_cmp`.
   - Zero hidden-info leaks in `OpponentSeenTracker` (`Closed` mode fails closed), `redact_opponent_deck_view`, and `LocalLlmBotPrompt::build`.
   - All 6 unconditional zero-escape `#[cfg(kani)]` harnesses across `mcts_commander.rs`, `mulligan_mana_and_combat_eval_bounds.rs`, and `privacy_scoring_and_bounds.rs` remain untouched.
   - Zero new local hash helpers (existing `ef_core::digest::fnv1a_64` reuse preserved).

## Verification

Added `crates/ef-mtg-bot-ai/tests/g140_mtg_bot_ai_audit_tests.rs` (2 tests) covering zero-width/punctuation/whitespace-split spoiler scrubbing and extreme `i32::MIN`/`i32::MAX`/`NaN`/`Inf` MCTS planning under `HostValidationOnly` privacy.
