# G144 ECS Rules, Rules Bridge, Permutation Matrix, and Politics HUD Audit Report

## Scope

Deep audit and regression QA across four crates:

- `crates/ef-bevy-rules-ecs`
- `crates/ef-commander-rules-bridge`
- `crates/ef-commander-permutation-matrix`
- `crates/ef-commander-politics-hud`

No `Cargo.toml`, `Cargo.lock`, production code, or rules corpus edits were required.

## Audit Findings

Zero blocking production defects found across the four crates. All four crates use pure-integer bounds and fail-closed validation with zero floating-point arithmetic.

### 1. `ef-bevy-rules-ecs`

- Verified CR 613 layer/sublayer ordering key injection and bounds (`1..=7`, `b'a'..=b'e'`), SBA iteration cap clamping (`1..=1_024`), trigger-queue cap clamping (`1..=4_096`), and exact trigger admission conservation (`admitted + dropped == requested`).
- **Added QA**: `crates/ef-bevy-rules-ecs/tests/g144_rules_ecs_bounds_qa.rs` (1 test).

### 2. `ef-commander-rules-bridge`

- Verified `next_priority_seat_pure` seat-count bounds (`2..=6`), mutually exclusive `ResolveStackTop` vs `AdvancePhase` auto-pass termination, `validate_legal_action_index_pure` fail-closed guards, and deterministic `showcase_rules_bridge` execution.
- **Added QA**: `crates/ef-commander-rules-bridge/tests/g144_rules_bridge_bounds_qa.rs` (1 test).

### 3. `ef-commander-permutation-matrix`

- Verified `clamp_permutation_budget_pure` cap (`MAX_PERMUTATION_BUDGET == 1_000_000`), `cartesian_product_saturating` overflow safety, `coverage_bps_checked_pure` zero-total and covered-exceeds-total guards, and deterministic showcase report digests.
- **Added QA**: `crates/ef-commander-permutation-matrix/tests/g144_permutation_matrix_bounds_qa.rs` (1 test).

### 4. `ef-commander-politics-hud`

- Verified political deal duration bounds (`1..=12` turns), self-deal rejection, overflow-safe `is_deal_expired_pure`, goad non-goader attack legality, exclusive Monarch/Initiative crown conservation via `verify_trackers_crown_conservation`, and deterministic `showcase_commander_politics_hud` digests.
- **Added QA**: `crates/ef-commander-politics-hud/tests/g144_politics_hud_bounds_qa.rs` (1 test).

## Verification

Offline gates run with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-bevy-rules-ecs -p ef-commander-rules-bridge -p ef-commander-permutation-matrix -p ef-commander-politics-hud -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-bevy-rules-ecs -p ef-commander-rules-bridge -p ef-commander-permutation-matrix -p ef-commander-politics-hud --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-bevy-rules-ecs -p ef-commander-rules-bridge -p ef-commander-permutation-matrix -p ef-commander-politics-hud --lib --tests`: PASS (`175/175`):
  - `ef-bevy-rules-ecs`: `34/34` (lib `3`, `g140_bevy_rules_ecs_audit_tests` `3`, `g140_bevy_rules_ecs_qa_tests` `3`, `g144_rules_ecs_bounds_qa` `1`, `g94_rules_ecs_sba_tests` `4`, `g95_dfc_saga_pw_ecs_tests` `3`, `layer_order_and_sba_bounds_tests` `2`, `rules_ecs_tests` `10`, `swarm_3d_bridge_integration` `2`, `swarm_rules_integration` `3`)
  - `ef-commander-permutation-matrix`: `37/37` (lib `0`, `card_corpus_coverage_and_permutation_bounds_tests` `2`, `g140_commander_permutation_matrix_audit_tests` `4`, `g140_commander_permutation_matrix_qa_tests` `3`, `g141_permutation_matrix_qa` `3`, `g143_permutation_coverage_qa` `2`, `g144_permutation_matrix_bounds_qa` `1`, `permutation_matrix` `22`)
  - `ef-commander-politics-hud`: `54/54` (lib `0`, `bevy_plugin_tests` `0`, `deal_escrow_and_monarch_bounds_tests` `3`, `g140_commander_politics_hud_audit_tests` `3`, `g140_commander_politics_hud_qa_tests` `4`, `g143_politics_hud_qa` `3`, `g144_politics_hud_bounds_qa` `1`, `politics_edge_qa` `11`, `politics_hud_tests` `29`)
  - `ef-commander-rules-bridge`: `50/50` (lib `33`, `g140_commander_rules_bridge_audit_tests` `8`, `g140_commander_rules_bridge_qa_tests` `3`, `g143_commander_bridge_qa` `3`, `g144_rules_bridge_bounds_qa` `1`, `rules_action_and_priority_bounds_tests` `2`)
- `python3 scripts/check_wall.py`: PASS (`3988 file(s) scanned, 0 violations`)
