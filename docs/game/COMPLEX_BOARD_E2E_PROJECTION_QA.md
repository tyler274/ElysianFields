# Complex Board-State 4-Player Loopback E2E & GUI Projection QA

Real 4-player loopback TCP E2E harness exercising `LoopbackPodHarness` and
`apply_snapshot_to_gui_state` projections in
`crates/ef-arena-gui-e2e/src/complex_board_e2e_qa.rs`.

## Verified Invariants

1. **Byte-for-Byte Hidden-Info Redaction**
   - Audits all raw TCP snapshot payloads via `audit_wire_redaction()` and
     cross-checks projected `LocalPlayerView` vs `OpponentPanelView` across
     all 4 seats (`0..4`) to prove zero hand card IDs leak to non-owners.

2. **Cross-Seat Banner & Counter Parity**
   - Confirms all 4 projected `GuiTableView` states agree identically on
     `turn_number`, `active_seat`, `priority_seat`, `current_phase`,
     `combat_mode`, `stack.len()`, and every seat's `life`,
     `commander_damage_taken`, `library_count`, `hand_count`,
     `graveyard_count`, and `exile_count`.

3. **Smart Auto-Pass Safety & Out-of-Turn Rejection**
   - Confirms `seat_has_interactive_legal_action` holds priority whenever any
     non-pass legal action exists.
   - Verifies out-of-turn `ClientCommand::PassPriority` is rejected fail-closed
     over real TCP.

4. **Disconnect & Reconnect Zero-Desync Recovery**
   - Rejects a bogus reconnect token fail-closed, reconnects Seat 2 with its
     authentic token, and proves identical `replay_digest`, canonical public
     seat counters, banner parity, and stack/phase/priority state.

## Offline Verification

Run with `CARGO_BUILD_JOBS=2 -j 2`:

- `cargo fmt -p ef-arena-gui-e2e -- --check`
- `cargo clippy -p ef-arena-gui-e2e --all-targets --offline --locked -- -D warnings`
- `cargo test -p ef-arena-gui-e2e --offline --locked --test complex_board_e2e_qa_tests -- --nocapture`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
