# G140.69 Arena GUI E2E Scenario Assertions and Trace Digest QA

Integration QA suite in `crates/ef-arena-gui-e2e/tests/g140_arena_gui_e2e_qa_tests.rs` verifying E2E step caps, monotonic progression, assertion accounting conservation, wire seat and deck-ID adapter round-trips, and deterministic trace digests across the 4-player loopback TCP showcase (`#![forbid(unsafe_code)]`).

## Covered Flows

1. **Step cap and assertion accounting** (`e2e_step_cap_monotonic_progression_and_assertion_conservation_hold`): checks clamping bounds, strictly monotonic `advance_e2e_step_pure`, fail-closed `NonMonotonicStep` / `StepCapExhausted`, and `E2eAssertionAccounting` conservation (`passed + failed + skipped == total`).
2. **Wire seat and deck-ID adapter round-trips** (`wire_seat_and_deck_id_adapters_roundtrip_strictly`): confirms bijective mapping between wire seats `0..4` and `PlayerId(1..=4)`, pure-ASCII round-trip of canonical `DeckId` wire IDs, and deterministic fallback to `DeckId::AstralExpress` on unknown deck strings.
3. **Deterministic showcase trace digest** (`showcase_loopback_scenario_trace_digest_is_deterministic_and_verified`): runs `run_arena_gui_e2e_showcase()` twice and asserts identical non-zero `outcome_digest`, `redaction_verified`, `reconnect_verified`, `adversarial_frames_rejected`, `MatchSummary` terminal screen, winner seat `0`, and `run_arena_gui_e2e_showcase_json()` round-trip parity.
