# Commander Onboarding Lessons

This document specifies the 4-module, 12-step pure-Rust interactive onboarding
track in
`crates/ef-interactive-tutorial-flow/src/commander_onboarding_lessons.rs`
(default features only, zero Bevy dependency, `wasm32`-clean).

## 1. Curriculum Modules

1. `AutoPassAndStackInterrupt`:
   - `select_smart_auto_pass`
   - `hold_on_stack_interrupt`
   - `toggle_full_control`
2. `ManaFontAndKeywordPopovers`:
   - `inspect_mana_cost`
   - `open_keyword_popover`
   - `open_nested_keyword`
3. `AnteStarterAndGemRetention`:
   - `confirm_starter_lock`
   - `save_gem_design`
   - `inspect_raid_satchel`
4. `Rule0PrivacyAndBanlist`:
   - `toggle_decklist_privacy`
   - `inspect_banlist_badge`
   - `confirm_rule0_ready`

## 2. Deterministic FSM & Starter Protection

`OnboardingTrackState`:

- Tracks completed steps with a monotonic 12-bit mask (`latch_completed_step`).
- Mistaken actions emit `OnboardingStepOutcome::RetryHint` with zero penalty.
- `skip_module` and `skip_entire_tutorial` preserve `starter_decks_intact`,
  `learned_designs_retained`, and any previously completed steps.
- `digest_hex()` produces a deterministic 16-hex-char FNV-1a 64-bit digest.

## 3. Formal Harnesses (`#[cfg(kani)]`)

Two unconditional (zero assumption-escape) harnesses reside in
`crates/ef-interactive-tutorial-flow/src/commander_onboarding_lessons.rs`:

1. `prove_lesson_progress_monotonic`: proves completion masks and counts are
   strictly monotonically non-decreasing.
2. `prove_skipping_tutorial_never_strips_starters`: proves skipping any module
   or the full tutorial never reduces starter decks or learned gem designs.
