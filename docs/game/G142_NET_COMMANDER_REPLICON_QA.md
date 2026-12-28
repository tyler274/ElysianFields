# G142.33 Net Commander and Replicon Sync Privacy QA Report

Scope: targeted regression QA audit across `crates/ef-net-commander` and `crates/ef-replicon-commander-sync`, with zero `Cargo.toml` / `Cargo.lock` edits and zero production code changes required (no defects uncovered in the audited code paths).

## New Regression Test Suites

- `crates/ef-net-commander/tests/g142_net_commander_timer_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests):
  - `four_player_priority_rotation_and_pure_coop_gate_hold_strictly` -- verifies 4-player Commander priority starts at seat 1, rejects out-of-turn `PassPriority`, rotates cleanly through all 4 seats without skipping any player, and rejects `SubmitPvPvEAction` with `NetCommandError::PvPvENotActive` on `PureCoOp` tables.
  - `wire_sequence_tracker_and_reconnect_token_enforce_exact_bounds` -- verifies independent per-seat sequence tracking across `MAX_POD_SEATS = 4`, replay (`==`) and rollback (`<`) rejection without watermark mutation, `u64::MAX` saturation, empty-frame rejection, and constant-time 32-byte reconnect token checks (exact match, length mismatch, single-bit flip).
  - `reconnect_sync_is_deterministic_and_zero_leak_for_every_seat` -- verifies `RequestRedactedSync` returns byte-identical JSON across repeated calls per seat, passes `verify_snapshot_zero_cross_seat_leak`, keeps viewer's own hand `Public`, and keeps opponent hands and all libraries `HiddenCount`.
  - `tampered_snapshot_rejects_viewer_mismatch_hand_leak_and_library_leak` -- verifies `verify_snapshot_zero_cross_seat_leak` fails closed on `ViewerMismatch`, `CrossSeatHandLeak`, and `LibraryLeak`.

- `crates/ef-replicon-commander-sync/tests/g142_replicon_sync_privacy_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests):
  - `autopass_sync_holds_priority_for_players_with_legal_actions` -- verifies `advance_priority_and_sync` auto-passes seats with zero legal actions and holds priority on the first seat with an instant-speed legal action, syncing `PublicAutoPassStatus`.
  - `closed_decklist_delta_bundle_redacts_hidden_zones_and_seals_deterministic_digests` -- verifies closed-decklist `build_replicated_pod_delta_bundle` across all 4 seats plus spectator (`None`) yields zero canary leaks in `hand_cards`, `library_order`, `face_down_cards`, and `private_decklist` with identical `digest_fnv1a64` across repeated runs; open decklists expose only `private_decklist` while keeping live hidden zones redacted.
  - `delta_sync_guard_rejects_stale_ticks_oob_seats_and_designs_at_risk` -- verifies `SeatOutOfRange` for seat `4`, atomic `ProtectedEscrowViolation` when `designs_at_risk > 0` without advancing the tick cursor, and `StaleOrReplayedTick` rejection for ticks `<= last_seen_tick`.
  - `wire_exposure_predicates_and_missing_authorized_delivery_fail_closed` -- verifies `can_wire_expose_decklist_card` across all 3 `DecklistPrivacyMode` values, `can_wire_expose_deal_terms` high-bit masking against spectators and OOB seats, and `audit_wire_matrix` returning `MISSING_AUTHORIZED` when an authorized canary is absent.

## Audit Findings & Scope Boundaries

- No blocking defects found in `ef-net-commander` or `ef-replicon-commander-sync`.
- Wall-clock turn-timer state machines reside in sibling crates (`ef-commander-lobby` / `ef-commander-dedicated-server`) rather than `ef-net-commander`; priority holding and auto-pass rotation in this crate pair are driven via `GameAction::PassPriority` (`ef-net-commander`) and `advance_priority_and_sync` (`ef-replicon-commander-sync`).

## Verification Results

- `cargo fmt -p ef-net-commander -p ef-replicon-commander-sync -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-net-commander -p ef-replicon-commander-sync --all-targets -- -D warnings`: PASS
- `cargo test -j 2 --offline --locked -p ef-net-commander -p ef-replicon-commander-sync --lib --tests`:
  - `ef-net-commander`: **22 passed, 0 failed, 0 ignored** (`lib`: 0, `g140_net_commander_audit_tests`: 4, `g140_net_commander_qa_tests`: 3, `g142_net_commander_timer_qa`: 4, `net_commander`: 8, `wire_frame_fow_and_reconnect_token_bounds_tests`: 3)
  - `ef-replicon-commander-sync`: **60 passed, 0 failed, 0 ignored** (`lib`: 0, `adversarial_zero_leak`: 33, `delta_fow_and_escrow_sync_tests`: 3, `g120_e2e_commander_soak`: 1, `g140_replicon_commander_sync_audit_tests`: 4, `g140_replicon_commander_sync_qa_tests`: 3, `g142_replicon_sync_privacy_qa`: 4, `g95_multiplayer_qa`: 6, `privacy_autopass_ante_sync_tests`: 6)
  - Combined total: **82 passed, 0 failed, 0 ignored**
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3658 file(s) scanned, 0 violations.`
