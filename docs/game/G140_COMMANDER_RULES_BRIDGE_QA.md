# G140.112: `ef-commander-rules-bridge` QA Verification

## Scope
Integration QA suite in `crates/ef-commander-rules-bridge/tests/g140_commander_rules_bridge_qa_tests.rs` exercising the public API of `ef-commander-rules-bridge` with zero source edits and zero new dependencies.

## Verified Invariants
- **Priority Rotation, Auto-Pass Termination, and Legal-Action Bounds**:
  - `next_priority_seat_pure` rotates cleanly across all valid pod sizes (`MIN_POD_SEATS..=MAX_POD_SEATS`, `2..=6`) and fails closed on out-of-range seat counts or seat indices.
  - `step_priority_pass_pure` emits `PassToNextSeat` for passes `1..seat_count`, then mutually exclusively resolves the stack top (`ResolveStackTop`) when non-empty or advances the phase (`AdvancePhase`) when empty, including saturated `u8::MAX` pass streaks.
  - `validate_legal_action_index_pure` rejects zero legal actions (`NoLegalActions`) and out-of-bounds indices including `usize::MAX`.
- **CR 601 Commander Tax and CR 903.9a Command-Zone Replacement**:
  - Casting a registered commander from the command zone records progressive commander tax (`0 -> 2 -> 4`) and increases `total_mana_spent` on re-cast.
  - Moving a commander from the battlefield to exile or graveyard produces a `PendingCommandZoneChoice`; `MoveToCommandZone` returns the commander to command while `StayInZone` preserves the destination zone.
  - Unknown choice IDs fail closed with `BridgeError::UnknownCommandZoneChoice`.
- **Showcase, APNAP Determinism, Pure ASCII, and Serde Round-Trip**:
  - `showcase_rules_bridge()` produces deterministic, pure-ASCII JSON-round-trippable summaries verifying 4-player pod state, Phyrexian life cost, APNAP triggers, Monarch transfer, CR 903.9a choice generation, and politics deals.
  - Independent 4-player `CommanderRulesBridge` executions with out-of-order APNAP triggers, stack resolution, and turn advance produce byte-identical pure-ASCII JSON state that round-trips cleanly.
