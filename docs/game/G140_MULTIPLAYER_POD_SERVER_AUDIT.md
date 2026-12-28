# G140 Multiplayer Pod Server Audit

Hardening audit for `crates/ef-multiplayer-pod-server/src/`:

## Findings & Fixes
1. **Eliminated-seat reconnect resurrection (`pod.rs`)**: `PodServer::reconnect_seat` now rejects seats with `eliminated == true` (`Err(PodServerError::SeatEliminated { seat })`) and increments `reconnects_rejected`, preventing timeout-eliminated seats from reconnecting.
2. **Duplicate-disconnect grace-window extension (`pod.rs`)**: `PodServer::disconnect_seat` now returns `Ok(current_seq)` without overwriting `disconnected_at_ms` when a seat is already `SeatConnection::Disconnected`, blocking indefinite grace-window resets.
3. **Empty-needle false positive (`pod.rs`)**: `PodView::exposes_secret("")` now returns `false` immediately instead of matching every JSON payload.
4. **Saturating aggregation (`host.rs`)**: Switched `PodDirectoryHost::total_seated_players` from `.sum()` to `.fold(0_usize, usize::saturating_add)`.
5. **Pure-ASCII source hygiene (`replicon_plugin.rs`)**: Replaced `U+2014` em-dashes in comments with ASCII `-` so all `src/*.rs` files are 100% pure ASCII.
6. **Regression tests (`tests/g140_multiplayer_pod_server_audit_tests.rs`)**: 3 tests covering duplicate-disconnect grace preservation, eliminated-seat reconnect rejection, and hidden-zone/token redaction plus empty-needle handling.
