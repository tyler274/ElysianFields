# G140.14 MTG Rules Combat, Stack, and Replacement QA

Integration QA suite in `crates/ef-mtg-rules/tests/g140_combat_stack_replacement_qa_tests.rs` exercising the headless pure-Rust MTG and Commander rules kernel (`#![forbid(unsafe_code)]`).

## Covered Flows

1. **LIFO stack & APNAP ordering** (`stack_lifo_and_apnap_trigger_resolution_order`): verifies `Stack` top-down iteration, `remove_by_player` LIFO preservation, and `push_triggers_apnap` ordering so the active player's triggers sit on the bottom and resolve last.
2. **Combat keyword resolution** (`combat_keywords_flying_reach_first_strike_deathtouch_trample_lifelink`): verifies `Flying` vs ground rejection and `Reach` acceptance, `First Strike` sub-step sequencing preventing counter-damage from a slain blocker, `Deathtouch` lethal assignment (`1` damage) combined with `Trample` spillover (`5` damage), `Lifelink` life gain (`6`), and automatic `CommanderTracker` combat damage recording.
3. **Replacement effects & state-based actions** (`replacement_effects_and_sbas_zero_toughness_lethal_commander_and_life`): verifies `CommanderDeathOrExileToCommandZone` (`CR 903.9a`), `PreventDamage` (`CR 615.1`), one-shot `ShieldPreventAllOnce` consumption (`CR 614.1`), and `check_state_based_actions`/`apply_sba` for zero toughness, lethal marked damage, zero-or-less life, and `LETHAL_COMMANDER_DAMAGE` (`21`).
