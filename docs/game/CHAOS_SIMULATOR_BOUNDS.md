# Commander Chaos Simulator Bounds

Pure-integer, `#![forbid(unsafe_code)]`, `wasm32`-clean invariants for `crates/ef-commander-chaos-simulator/src/chaos_pod_turn_cap_and_seed_bounds.rs`.

## Invariants

- **Pod player bounds**: `MIN_CHAOS_POD_PLAYERS` (`2`) through `MAX_CHAOS_POD_PLAYERS` (`6`), clamped by `clamp_pod_player_count_pure` and rejected fail-closed in `BoundedChaosPod::new`.
- **Turn cap bounds**: `MIN_CHAOS_TURN_CAP` (`1`) through `MAX_CHAOS_TURN_CAP` (`200`), advancing monotonically via `advance_pod_turn_pure` and terminating with `TurnCapReached`.
- **Deterministic seed derivation**: reuses `crate::sim::derive_pod_seed`, `crate::sim::SplitMix64`, and `crate::sim::fnv1a_64`, plus overflow-free `mix_turn_seed_pure`.
- **Token-spawn storm conservation**: `allocate_storm_tokens_pure` enforces `new_active <= cap`, `granted + dropped == requested`, and `active_tokens + total_tokens_destroyed == total_tokens_granted`.
- **Fail-closed termination**: hitting the token storm cap transitions to `TokenStormCapExceeded`; dropping to `<= 1` alive player terminates with `SingleSurvivor` or `AllEliminated`. Further transitions return `PodAlreadyTerminated`.

## Proof Harnesses

- `kani_pod_player_turn_cap_and_seed_bounds` (unconditional, zero assumption escapes)
- `kani_token_storm_budget_and_cap_invariants` (unconditional, zero assumption escapes)

## Verification

- `cargo fmt -p ef-commander-chaos-simulator -- --check`
- `cargo clippy -j 2 -p ef-commander-chaos-simulator --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-commander-chaos-simulator --offline --locked`
- `cargo test -j 2 -p ef-commander-chaos-simulator --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
