# G140.152 Multiplayer Pod Server QA (`ef-multiplayer-pod-server`)

Status: PASS
Crate: `crates/ef-multiplayer-pod-server`
Test File: `crates/ef-multiplayer-pod-server/tests/g140_multiplayer_pod_server_qa_tests.rs`

## Scope Verified

- **Room lifecycle, capacity bounds, and Rule-0 gating**: Rejects `3`- and `7`-seat configs (`InvalidSeatCount`), registers `4..=6`-seat pods on `PodDirectoryHost`, rejects duplicate/missing pod IDs, duplicate/out-of-range seats, locking/starting before unanimous Rule-0 votes, voting after `lock_rule0()`, and starting with unready seats.
- **Host validator and decklist visibility matrix**: Verifies `redact_pod_seat_snapshot` across all 3 `DecklistPrivacyMode` variants (`HostValidationOnly`, `RevealCommandersOnly`, `FullOpenDecklists`) for both host validators (`commanders` + `decklist_cards` visible, `hand_cards` + `library_top` redacted) and spectators (privacy-bounded, owner zones always hidden). Also verifies `validate_pod_command_scope` rejects zero `pod_id`, duplicate seat bindings, foreign pod bindings, and unknown seats.
- **Reconnect anti-replay window and token bounds**: Tests exact `RECONNECT_REPLAY_WINDOW_SIZE` (`64`) forward-jump and stale edges (`delta = 64` accept, `65` reject; `age = 63` accept, `64` reject), deterministic fixed-length `derive_pod_resume_token` (`RESUME_TOKEN_HEX_LEN`), and fail-closed `PodMismatch` and `SequenceAhead` rejections on `PodServer::reconnect_seat`.
- **Clock validation, extensions, and deterministic showcase/digest**: Rejects invalid `ClockConfig` values and empty seat lists, verifies `grant_extension` -> `ClockEvent::ExtensionConsumed` and `on_action_completed` increment/rope reset, asserts byte-identical pure-ASCII `run_multiplayer_pod_server_showcase()` / `run_multiplayer_pod_server_showcase_json()` with all reconnect, timeout, and security checks `true`, and verifies deterministic `evaluate_four_seat_ante_consensus` digests.

## Verification Gates

Run offline via `nix develop /home/luluco/code/hsr_by_brando -c` with `CARGO_BUILD_JOBS=2`:

- `cargo fmt -p ef-multiplayer-pod-server -- --check`
- `cargo clippy -j 2 -p ef-multiplayer-pod-server --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-multiplayer-pod-server --offline --locked`
- `cargo test -j 2 -p ef-multiplayer-pod-server --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Pure-ASCII and clean-room scan on the two owned files.
