# G142.12 Four-Player Commander Auto-Pass and Swarm Stress QA

Targeted headless regression coverage across `ef-commander-live-session` and
`ef-commander-lobby` (`#![forbid(unsafe_code)]`, zero `Cargo.toml` /
`Cargo.lock` edits, zero `ef-arena-bevy-gui` edits, zero runtime edits).

## Added Suite

- `crates/ef-commander-live-session/tests/g142_4p_autopass_swarm_qa.rs` (3 tests):
  1. `four_player_autopass_skips_zero_action_seats_and_holds_responder`:
     - Rejects out-of-range `set_mode(4, ...)`.
     - Confirms seats with zero legal actions auto-pass with
       `LivePassReason::NoLegalActions`, while a responder with legal actions
       retains priority (`LiveHoldReason::HasLegalActions`) and downstream seats
       remain unvisited.
     - Verifies `notify_stack_push` wakes every non-acting seat under
       `YieldUntilEndOfTurn` sequentially, preserving unconsumed interrupts on
       downstream seats and resetting consumed yields to
       `SmartAutoPassNoLegalMoves`.
     - Verifies `begin_new_turn()` clears yields/interrupts, all-zero pass
       returns `waiting_seat == None`, and `digest_hex` is deterministic 16-char
       lowercase hex.
  2. `four_player_session_privacy_commander_damage_parity_and_concede`:
     - Runs a full 4-seat `CommanderLiveSession` across all 4 starter decks
       (`AstralExpress`, `BelobogCitadel`, `XianzhouLuofu`, `PenaconyReverie`).
     - Confirms strict private hand isolation (zero opponent hand `ObjectId`s
       appear in public zones or other players' hands).
     - Confirms 1:1 parity between `commander_damage_matrix` and
       `commander_damage_entries`.
     - Confirms `Concede` clears legal actions for the conceded seat while
       surviving seats stay active across 40 deterministic priority passes.
  3. `extreme_counts_swarm_projection_and_safety_transition_conservation`:
     - Stresses `LivePriorityCoordinator` with `u64::MAX` stack revisions and
       `u32::MAX` legal action counts.
     - Confirms `settle_live_extraction_transition` preserves
       `starter_decks_intact` and `permanent_designs_count` under `u32::MAX`
       shard saturation.
     - Exhaustively verifies all 8 `(is_owner, is_host_validator, decklists_visible)`
       combinations for `can_inspect_live_decklist` and
       `project_live_decklist_view` over a `10_000`-entry decklist.

## Verification Gates

- `cargo fmt -p ef-commander-live-session -p ef-commander-lobby -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-commander-live-session -p ef-commander-lobby --all-targets -- -D warnings`: PASS (0 warnings, 0.53s)
- `cargo test -j 2 --offline --locked -p ef-commander-live-session -p ef-commander-lobby --lib --tests`: PASS (`80/80`)
  - `ef-commander-live-session`: `40/40` (lib `0`, `ascii_snapshot_tests` `2`,
    `g140_commander_live_session_audit_tests` `3`,
    `g140_commander_live_session_qa_tests` `3`,
    `g142_4p_autopass_swarm_qa` `3`, `g54_ruleset_tests` `4`,
    `live_session_tests` `23`, `priority_autopass_privacy_coord_tests` `2`)
  - `ef-commander-lobby`: `40/40` (lib `0`,
    `ante_consensus_handshake_tests` `2`, `auto_pass_and_visibility_tests` `5`,
    `g140_commander_lobby_audit_tests` `3`,
    `g140_hidden_info_and_autopass_qa_tests` `3`,
    `g140_lobby_privacy_audit_tests` `3`, `g141_lobby_qa` `4`,
    `lobby_privacy_bracket_and_ante_audit_tests` `2`, `lobby_tests` `16`,
    `lobby_visibility_rule0_and_ready_bounds_tests` `2`)
- `python3 scripts/check_wall.py`: PASS (`3639 file(s) scanned, 0 violations`)
