# Rule-0 Conflict, Starter Floor, and 4-Seat Parity Gate

Pure-Rust, zero-`unsafe`, `wasm32`-clean gate module in
`crates/ef-format-ruleset-engine/src/rule0_conflict_and_parity_gate.rs`.

## Guarantees

1. **Conflict Rejection** (`canonicalize_rule0_overrides`): Normalizes,
   deduplicates, and sorts allowed/banned override names independently of input
   order, rejecting empty names and any allowed/banned overlap.
2. **Starter-Deck Legality Floor** (`evaluate_starter_floor_pure`): Keeps
   starter decks legal unless the pod admin explicitly blocks them.
3. **4-Seat Ruleset and Visibility Parity** (`verify_four_seat_ruleset_parity`):
   Reuses `crate::overrides::DecklistVisibility` (zero duplicate enums) and
   `ef_commander_live_session::fnv1a_64` (zero new local hash helpers) while
   enforcing unique seat indices `0..4` and identical format, visibility, and
   ruleset hash across the pod.

## Verification

- `cargo fmt -p ef-format-ruleset-engine -- --check`
- `cargo clippy -p ef-format-ruleset-engine --all-targets --offline --locked -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-format-ruleset-engine --offline --locked`
- `cargo test -p ef-format-ruleset-engine --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`

Two unconditional zero-escape `#[cfg(kani)]` harnesses verify starter-deck
floor protection and mismatch rejection.
