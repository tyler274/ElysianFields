# G140.175: `ef-replicon-commander-sync` QA Verification

## Scope
Integration QA suite in `crates/ef-replicon-commander-sync/tests/g140_replicon_commander_sync_qa_tests.rs` exercising the public API of `ef-replicon-commander-sync` with zero source edits, zero new dependencies, and zero live sockets.

## Verified Invariants
- **Channel Separation and `SeatVisibilityFilter` Redaction**:
  - `SeatVisibilityFilter` enforces default-deny `server_only()`, `owner_only()`, `whisper()`, and `alliance()` masks with reversible `revoke_seat`/`grant_seat` operations.
  - `can_wire_expose_decklist_card`, `can_wire_expose_deal_terms`, and model checks preserve zero unauthorized leakage across seats and spectators.
- **Per-Seat Delta Redaction and Escrow Protection**:
  - `build_replicated_pod_delta_bundle` exposes hidden zones and closed decklists only to the owning seat while redacting all 16 secret canaries from opponents and spectators and keeping counts intact.
  - `project_seat_delta_for_recipient` fails closed with `ProtectedEscrowViolation` whenever starters or learned designs are at risk.
- **Reconnect Monotonic Sequence Bounds and Deterministic JSON Serialization**:
  - `DeltaSyncGuard::accept_tick` and `accept_monotonic_delta_tick` reject zero/stale/replayed ticks including `u64::MAX` replays and out-of-range seats.
  - Identical `ReplicatedPodDeltaBundle` builds produce byte-identical pure-ASCII JSON that round-trips cleanly.
