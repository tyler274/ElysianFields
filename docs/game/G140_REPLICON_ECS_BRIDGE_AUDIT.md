# G140.295 Audit Report: `replicon_ecs_bridge`

Pure-ASCII audit and hardening report for `crates/ef-arena-bevy-gui/src/replicon_ecs_bridge.rs` covering seat privacy and hidden-info defaults, reconnect sequence monotonicity, non-finite value hygiene, and clean disconnect resets.

## Scope

- Modified: `crates/ef-arena-bevy-gui/src/replicon_ecs_bridge.rs`
- Added: `crates/ef-arena-bevy-gui/tests/g140_replicon_ecs_bridge_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII, zero forbidden tokens)
- Zero `Cargo.toml`, `Cargo.lock`, or `assets/rules/` edits.

## Findings and Fixes

1. **Fail-open `RepliconNetworkStatus::default()`**:
   - Previously `#[derive(Default)]` initialized `visibility_filter_active` and `tier3_isolation_active` to `false`.
   - Fix: replaced derived `Default` with an explicit implementation setting `visibility_filter_active: true`, `tier3_isolation_active: true`, and canonical default `ecs_screen_state` / `ecs_turn_step` labels.
2. **Stale/regressed revision acceptance**:
   - Previously `sync_arena_snapshot_to_ecs_tabletop` only skipped `session.ui_revision == status.last_synced_revision`, allowing an older replayed revision (`< last_synced_revision`) to overwrite newer ECS state.
   - Fix: reject both regressed (`<`) and duplicate (`==`) revisions and expose read-only `RepliconNetworkStatus::last_synced_revision()`.
3. **Out-of-range seat index on client connect**:
   - Added `MAX_REPLICON_SEATS` (`4`) and rejected `requested_seat >= MAX_REPLICON_SEATS` in `connect_replicon_client_app` before creating an app or dialing the socket. Reused `MAX_REPLICON_SEATS` in `run_headless_replicon_pod_server_with_policy`.
4. **Clean disconnect reset**:
   - Added `RepliconNetworkStatus::reset_for_disconnect(&mut self)` transitioning `mode` to `Offline`, clearing peer address, seat assignment, violations, last error, card count, digest, and revision cursor, resetting screen/step labels to defaults, preserving `ecs_tabletop_mounted`, and re-asserting fail-closed `visibility_filter_active = true` and `tier3_isolation_active = true`.
5. **Pure-ASCII & non-finite hygiene**:
   - Verified zero non-ASCII bytes and zero floating-point arithmetic inside `replicon_ecs_bridge.rs`.

## Regression Coverage

`crates/ef-arena-bevy-gui/tests/g140_replicon_ecs_bridge_audit_tests.rs`:
1. `default_network_status_is_fail_closed_and_pure_ascii`
2. `connect_client_rejects_out_of_range_seat_before_dialing`
3. `sync_rejects_regressed_revisions_and_preserves_monotonic_state`
4. `reset_for_disconnect_clears_transient_state_and_keeps_security_fail_closed`

## Verification Gates

Run offline and locked via `nix develop` with `CARGO_BUILD_JOBS=2 -j 2`:
- `cargo fmt -p ef-arena-bevy-gui -- --check`
- `cargo clippy -j 2 -p ef-arena-bevy-gui --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-arena-bevy-gui --test g140_replicon_ecs_bridge_audit_tests --test g79_replicon_ecs_integration --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII, forbidden-path, and gated-token diff scan
