# Interactive Duel: Turn, Action Menu & Replay Log Bounds

Pure-integer bounds for legal-action menu selection, monotonic turn-counter
progression with hard ceiling, and bounded replay-log append capping in
`crates/ef-interactive-duel/src/interactive_turn_and_action_menu_bounds.rs`.

## Components

- **Legal-action menu indexing (`select_legal_action_index_pure`, `clamp_legal_action_index_pure`, `validate_action_menu_selection`)**:
  Fails closed on empty menus and out-of-bounds indices while guaranteeing
  clamped selection strictly inside `0..action_count`.
- **Turn-counter monotonicity (`advance_turn_monotonic_pure`, `clamp_turn_number_pure`)**:
  Enforces strictly increasing steps up to `MAX_INTERACTIVE_TURN_NUMBER = 200`
  without overflow.
- **Bounded replay log (`BoundedReplayLog`, `bounded_replay_len_pure`)**:
  Enforces `1..=MAX_REPLAY_LOG_ENTRIES` (`1_024`, default `256`), evicting the
  oldest entries on overflow while preserving `len + total_evicted == total_appended`.

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_action_menu_and_replay_cap_bounds`
- `proof_turn_counter_monotonic_and_ceiling_safe`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p ef-interactive-duel -- --check`
- `cargo clippy -p ef-interactive-duel --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-interactive-duel --offline --locked -j 2`
- `cargo test -p ef-interactive-duel --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
