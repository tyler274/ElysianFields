# G140.67 -- Roguelike UI Relic Slots, Currency Spend, and ASCII HUD Snapshot QA

Integration QA for `ef-roguelike-ui` verifying relic-slot capacity bounds, choice menu
index validation, run-currency spend conservation, headless Bevy UI app bootstrap, and
pure-ASCII HUD/AccessKit snapshot invariants.

## Added Tests

File: `crates/ef-roguelike-ui/tests/g140_roguelike_ui_qa_tests.rs`

1. `relic_slot_full_equip_unequip_cycle_and_choice_boundaries`: tests integer clamp
   helpers, idempotency of `clamp_max_relic_slots`, full `0..=MAX_RELIC_SLOTS` equip and
   drain cycles with fail-closed overflow/underflow errors, and `validate_choice_index`
   boundary behavior.
2. `currency_spend_conservation_and_interest_breakpoints`: verifies strictly increasing
   `INTEREST_THRESHOLDS`, idempotent `clamp_run_currency`, sequential checked and
   saturating spend conservation (`remaining + paid == initial`), and `u64::MAX` safety.
3. `headless_app_and_ascii_hud_snapshot_invariants`: verifies
   `build_headless_roguelike_ui_app()` initializes `RoguelikeUiConfig` and
   `RoguelikeUiState`, checks pure-ASCII deterministic `CurrencyShopViewModel` snapshots
   at every interest breakpoint, and checks pure-ASCII JSON roundtrip for all
   `RoguelikeOnboardingHints` guidance levels.
