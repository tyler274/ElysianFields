# G140.79 -- Arena Onboarding Quests Unlock and Reward Claim QA

Integration QA for `ef-arena-onboarding-quests` verifying full five-color progression,
mode unlock gates, idempotent reward claims, veteran 0 ms skip, save/resume tamper
validation, commercial voice fallback contracts, and feature quest ledger clamping.

## Added Tests

File: `crates/ef-arena-onboarding-quests/tests/g140_arena_onboarding_quests_qa_tests.rs`

1. `full_five_color_progression_unlock_gates_and_idempotent_rewards`: verifies fresh
   initial state, unearned-reward rejection, idempotent completion and reward claims
   across all 25 nodes and 5 challenges, starter deck grants, mode unlocks, and JSON
   digest roundtrip parity.
2. `veteran_skip_zero_ms_unlock_and_tamper_validation_fail_closed`: verifies veteran
   0 ms fast-path skip grants all 5 starter decks and unlocks skip-enabled modes, and
   checks fail-closed validation against schema drift, non-zero veteran skip latency,
   and unknown lesson/reward/deck IDs.
3. `commercial_voice_fallback_and_showcase_determinism`: verifies commercial-profile
   fallback to the locked frame narrator voice ID/name on cloned lines, deterministic
   `showcase_arena_onboarding()` output, and `CommanderFeatureQuestLedger` mask
   clamping and idempotent claim parity.
