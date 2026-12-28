# G134 Proof Ratchet VII Sweep Report

Verification sweep covering all 9 new G134.3-G134.11 modules (18 unconditional
`#[cfg(kani)]` harnesses).

## Ratchet Bump

- `formal/proof-ratchet.json`: `kani_harnesses` bumped `458` -> **`476`** (`+18`).
- `verus_proof_fns`: `76` (unchanged).
- `lean_theorems`: `123` (unchanged).
- `forbid_unsafe_game_crates`: `181`.

## Audited Modules & Harnesses (0 Escape Primitives)

| Module | Harnesses | Escapes |
| --- | --- | --- |
| `crates/ef-roguelike-core/src/map_dag_and_relic_synergy_bounds.rs` | `proof_hp_conservation_always_in_zero_to_max`, `proof_boss_gate_and_relic_stack_cap_fail_closed` | 0 |
| `crates/ef-roguelike-pvpve/src/betrayal_extraction_and_loot_split_bounds.rs` | `kani_extraction_timer_conserved_monotonic`, `kani_loot_split_exact_sum_and_starter_immunity` | 0 |
| `crates/ef-mtg-oracle/src/oracle_cost_and_trigger_parser_bounds.rs` | `verify_mana_cost_envelope_and_pip_values`, `verify_trigger_mask_injective_and_bounded` | 0 |
| `crates/ef-net-commander/src/wire_frame_fow_and_reconnect_token_bounds.rs` | `proof_wire_frame_cap_and_strict_monotonic_seq`, `proof_constant_time_token_eq_exact` | 0 |
| `crates/ef-currency-wars/src/currency_conversion_and_sink_bounds.rs` | `verify_currency_conversion_and_sink_conservation`, `verify_faucet_daily_and_season_caps_fail_closed` | 0 |
| `crates/ef-mtg-subgames/src/subgame_stack_depth_and_return_bounds.rs` | `prove_subgame_depth_cap_push_pop_conserved`, `prove_subgame_return_restores_owner_and_life_safe` | 0 |
| `crates/ef-story-duel/src/encounter_script_and_checkpoint_bounds.rs` | `kani_script_step_monotonic_and_bounded`, `kani_dialogue_gate_blocks_future_and_pre_5a_spoilers` | 0 |
| `crates/ef-match-controller/src/priority_pass_and_turn_clock_bounds.rs` | `kani_priority_ring_rotation_and_pass_advance_bounds`, `kani_turn_clock_conservation_and_monotonic_bounds` | 0 |
| `crates/ef-tabletop-audio-haptics/src/haptic_pulse_and_sfx_polyphony_bounds.rs` | `kani_haptic_pulse_bounds_and_cooldown_throttle`, `kani_sfx_polyphony_cap_and_strict_priority_stealing` | 0 |

Static code-only scan (comments stripped) checked all 18 harnesses for
unconditional proof-escape primitives with **`0` hits**.

## Gate Results

- `python3 scripts/check_proof_ratchet.py`: PASS (`kani_harnesses=476, verus_proof_fns=76, lean_theorems=123, forbid_unsafe_game_crates=181`).
- `python3 scripts/check_wall.py`: PASS.
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS.
