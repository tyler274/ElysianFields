# G140.43 Bevy Rules ECS QA

## Scope

Adds integration QA (`crates/ef-bevy-rules-ecs/tests/g140_bevy_rules_ecs_qa_tests.rs`)
exercising the Bevy `0.20.1` authoritative rules engine plugin:

- **CR 704.5 SBA fixed-point enforcement**: confirms `ZeroOrLessLife` elimination on a 4-seat
  Commander pod, `CR 704.5d` evaporation of non-battlefield tokens while keeping battlefield tokens
  and real cards intact, and `RulesEventLog` recording.
- **CR 613 layer ordering & bounds**: verifies strict monotonic `cr613_layer_sort_key_pure` across
  layers `1..=7`, fail-closed `step_sba_iteration_pure` cap enforcement, and exact trigger queue
  conservation (`admitted + dropped == requested`).
- **4-seat APNAP ordering**: verifies `apnap_rank_for_player` places every active player at rank
  `0` and yields a complete `0..4` permutation across the pod.
