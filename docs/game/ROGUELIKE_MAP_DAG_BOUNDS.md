# Roguelike Map DAG & Relic Synergy Bounds

Module: `crates/ef-roguelike-core/src/map_dag_and_relic_synergy_bounds.rs`

Pure-integer, zero-float, zero-`unsafe`, `wasm32`-clean guards for roguelike
DAG acyclicity, boss reachability, boss-gate keys, relic stack/synergy caps,
and overflow-safe HP conservation.

## Guarantees

1. **DAG Acyclicity & Boss Reachability**: `validate_roguelike_map_dag` checks
   unique IDs (`1..=64`), edge validity, full-graph acyclicity (including
   disconnected components), and boss reachability from `start_node_id`.
2. **Boss Gate & Relic Caps**: `check_boss_gate` enforces `held >= required`;
   `BoundedRelicInventory` caps distinct slots at `16`, stacks per relic at `5`,
   and synergy bonus at `5_000` bps.
3. **HP Conservation**: `apply_hp_delta_pure` and `RunHpState` clamp every
   damage/heal operation strictly inside `0..=max_hp`.

## Formal Proof Harnesses

- `proof_hp_conservation_always_in_zero_to_max` (zero escapes)
- `proof_boss_gate_and_relic_stack_cap_fail_closed` (zero escapes)
