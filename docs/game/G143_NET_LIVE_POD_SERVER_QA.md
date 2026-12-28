# G143.46 Net Commander, Live Session, and Multiplayer Pod Server QA

## Scope
Wave `G143.46` audits hidden-info redaction per seat, Rule-0 override
enforcement, reconnect/disconnect/timeout lifecycle guards, and deterministic
packet/state digests across `ef-net-commander`, `ef-commander-live-session`,
and `ef-multiplayer-pod-server` with zero `Cargo.toml` / `Cargo.lock` edits.

## Added Tests
- `crates/ef-net-commander/tests/g143_net_commander_qa.rs` (2 tests)
  - Verifies unknown/unauthorized client rejections, authorized politics vote
    handling with zero cross-seat leaks, wire-frame byte-cap & monotonic
    sequence guards, and constant-time 32-byte reconnect token checks.
- `crates/ef-commander-live-session/tests/g143_commander_live_session_qa.rs` (2 tests)
  - Verifies Rule-0 admin authority and custom-deck policy rejections (house
    bans, restrictions, copy limits, basic land allowance), invalid ruleset
    rejection, custom starting life override, deterministic snapshot digests,
    and per-seat redaction.
- `crates/ef-multiplayer-pod-server/tests/g143_multiplayer_pod_server_qa.rs` (2 tests)
  - Verifies Rule-0 consensus lock & post-lock immutability, duplicate
    disconnect timestamp preservation & expired grace rejection, unique pod
    registry enforcement, 64-slot replay cursor boundaries, unanimous 4-seat
    Ante consensus digests, and paused clock reserve preservation.

## Notes
- No blocking defects uncovered in audited paths.

## Verification
Offline verification (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`, `nix develop --offline . --no-write-lock-file`):
- `cargo fmt -p ef-net-commander -p ef-commander-live-session -p ef-multiplayer-pod-server -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-net-commander -p ef-commander-live-session -p ef-multiplayer-pod-server --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-net-commander -p ef-commander-live-session -p ef-multiplayer-pod-server --lib --tests`: PASS (`101/101`)
  - `ef-commander-live-session`: `42/42` (`lib`: 0, `ascii_snapshot_tests`: 2, `g140_commander_live_session_audit_tests`: 3, `g140_commander_live_session_qa_tests`: 3, `g142_4p_autopass_swarm_qa`: 3, `g143_commander_live_session_qa`: 2, `g54_ruleset_tests`: 4, `live_session_tests`: 23, `priority_autopass_privacy_coord_tests`: 2)
  - `ef-multiplayer-pod-server`: `35/35` (`lib`: 0, `g140_multiplayer_pod_server_audit_tests`: 3, `g140_multiplayer_pod_server_qa_tests`: 4, `g142_privacy_reconnect_qa`: 3, `g143_multiplayer_pod_server_qa`: 2, `pod_isolation_and_replay_tests`: 3, `pod_server_tests`: 20)
  - `ef-net-commander`: `24/24` (`lib`: 0, `g140_net_commander_audit_tests`: 4, `g140_net_commander_qa_tests`: 3, `g142_net_commander_timer_qa`: 4, `g143_net_commander_qa`: 2, `net_commander`: 8, `wire_frame_fow_and_reconnect_token_bounds_tests`: 3)
- `python3 scripts/check_wall.py`: PASS (`3811 file(s) scanned, 0 violations`)
- Clean-room scan across the 4 new files: `CLEAN-ROOM OK: 4 files` (pure ASCII, zero forbidden paths/tokens/test prefixes).
