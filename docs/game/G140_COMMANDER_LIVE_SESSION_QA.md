# G140.153 Commander Live Session QA

## Scope

Adds integration QA coverage in
`crates/ef-commander-live-session/tests/g140_commander_live_session_qa_tests.rs`
(`#![forbid(unsafe_code)]`, pure ASCII, reusing the existing public API):

- **4-seat session transitions & hand redaction** (`four_seat_session_transitions_redaction_and_invalid_seat_bounds`):
  - Rejects invalid seat counts (`1`, `5`) and unknown viewer snapshot requests (`PlayerId(99)`) fail-closed.
  - Verifies opening hand size (`OPENING_HAND_SIZE`), strict opponent hand isolation across all 4 seats, and valid turn/active-player progression under bot stepping.
- **APNAP priority, auto-pass stack interrupts & privacy** (`live_priority_autopass_stack_interrupt_and_privacy_bounds`):
  - Out-of-range seat indices are rejected by `set_mode`; `YieldUntilEndOfTurn` auto-passes until `notify_stack_push` triggers `LiveHoldReason::StackInterrupt`.
  - `can_inspect_live_decklist` and `project_live_decklist_view` redact closed decklists for non-owner non-host viewers.
  - `settle_live_extraction_transition` preserves starter decks and permanent designs on failure.
- **Turn/phase bounds & replay digest determinism** (`turn_phase_bounds_and_replay_digest_determinism`):
  - Identical seeds produce identical step counts, turn numbers, phases, and `replay_digest`; distinct seeds diverge.
  - Repeated `run_commander_live_session_showcase()` reports match identically with pure-ASCII JSON export.
