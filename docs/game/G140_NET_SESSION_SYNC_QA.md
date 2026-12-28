# G140.158 Net Session Sync QA (`ef-net-session-sync`)

Status: PASS
Crate: `crates/ef-net-session-sync`
Test File: `crates/ef-net-session-sync/tests/g140_net_session_sync_qa_tests.rs`

## Scope Verified

- **Session packet flow and delta byte bounds**: `SESSION_SYNC_BOUNDS_KANI_HARNESS_COUNT == 2`, `SessionPacketFlowState::new(0)` clamps `max_in_flight` to `1`, first sequence `0` is accepted when `!has_seq` and rejected on replay, oversized deltas (`MAX_DELTA_BYTES + 1`) fail without mutating state, `check_packet_flow_conservation_pure` handles `u64::MAX` without overflow via `u128` sums, `drop_one` fails closed on empty window, serde round-trip holds, and all `SessionSyncBoundsError` messages are pure ASCII.
- **Checkpoint interval and monotonic sequence**: `AuthoritativeSyncCoordinator` auto-captures a second checkpoint after `checkpoint_interval` (`2`) delta batches covering `CastCommander`, `AdjustLife`, `ExileFaceUp`, and `AdvanceTurn`; `validate_monotonic_sequence` passes; unknown seat disconnect/reconnect fail cleanly; all 5 `SyncEnvelopeKind` variants round-trip as `snake_case` JSON.
- **Stale, out-of-order, and unredacted rejection**: `SessionSyncEnvelope::validate_against` rejects `seq == prev`, `seq < prev`, and checksum mismatch; `audit_packet` blocks `hidden_zones_redacted = false` and increments `redaction_leaks_blocked`; `verify_redaction` rejects unknown `seat_index` and foreign cards smuggled into `own_hand`; `poll_spectator` rejects unregistered spectators.
- **Deterministic digests and checksums**: `compute_payload_digest` is deterministic and sensitive to delta mutations; `compute_authoritative_checksum` is sensitive to `active_seat` and `turn_number`; `run_net_session_sync_showcase()` emits identical `report_digest` and pure-ASCII round-tripping JSON.

## Verification Gates

Run offline via `nix develop /home/luluco/code/hsr_by_brando -c` with `CARGO_BUILD_JOBS=2`:

- `cargo fmt -p ef-net-session-sync -- --check`
- `cargo clippy -j 2 -p ef-net-session-sync --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-net-session-sync --offline --locked`
- `cargo test -j 2 -p ef-net-session-sync --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Pure-ASCII and clean-room scan on the two owned files.
