# Complex Board-State QA Suite II: 4-Bot Commander Pod Scenarios

Module: `crates/ef-commander-ai-playtest/src/complex_pod_qa_scenarios.rs`
Tests: `crates/ef-commander-ai-playtest/tests/complex_pod_qa_scenarios_tests.rs`

Pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean multi-turn
4-bot Commander pod QA harness reusing
`ef_commander_lobby::{DecklistPrivacyMode, decklist_projection_mask}` and
`ef_match_controller::fnv1a_64` (zero duplicated visibility enums or local hash
helpers).

## Verified Scenarios

1. **`Closed` vs `Open` Decklist Visibility Redaction**:
   - Projects all `4 x 4` owner/viewer pairs across `HostValidationOnly`,
     `RevealCommandersOnly`, and `FullOpenDecklists`.
   - Non-owner viewers receive empty `exposed_card_ids` under `Closed` modes;
     owning seats always retain full visibility.
2. **Lobby-Admin Custom Banlist Override Segregation**:
   - Builds order-independent `PodBanlistProfile` digests via
     `ef_match_controller::fnv1a_64` over deduplicated sorted ban IDs.
   - `can_pair_banlist_pods` strictly segregates standard vs custom override pods.
3. **Commander Tax & Exact 21 Lethal Damage**:
   - `compute_commander_tax(recast_count)` enforces `+2` per recast.
   - `CommanderDamageLedger` tracks combat damage per
     `(attacker_commander, defender)` pair in a fixed `4 x 4` matrix:
     `11 + 10` from two different commanders is NOT lethal, while `21` from a
     single commander eliminates the defender.
4. **Draw-Odds-Informed Bot Keep Scoring Monotonicity**:
   - `hypergeom_at_least_one_bps` computes exact `u128` GCD-cancelled
     hypergeometric draw odds (`0..=10_000` bps).
   - `score_bot_keep_action_bps` is monotonically non-decreasing in land odds,
     threat odds, and curve fit (`0..=10_000` bps).
5. **Replay Hash Determinism**:
   - `run_complex_pod_qa_suite` executes two independent passes over identical
     inputs and asserts matching non-zero `replay_digest`.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`COMPLEX_POD_QA_KANI_HARNESS_COUNT == 2`):

1. `verify_commander_tax_and_lethal_damage_exact`
2. `verify_visibility_mask_and_keep_score_monotonicity`
