# Replicon Delta-Sync, FoW Replication Guard & Ante Escrow

Module: `crates/ef-replicon-commander-sync/src/delta_fow_and_escrow_sync.rs`

Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean, pure-integer (zero floating-point math), and strictly ASCII. Zero new crate dependencies added.

## 1. Monotonic Delta Tick Guard

`DeltaSyncGuard` tracks the highest accepted tick per seat in a 4-player Commander pod and rejects any stale or replayed packet (`incoming_tick <= last_seen_tick`) via `accept_monotonic_delta_tick`.

## 2. Fog-of-War Replication Guard

- `should_replicate_hidden_zone(owner, recipient)`: strictly restricts live `hand_cards`, `library_order`, and `face_down_cards` to `recipient == Some(owner)`.
- `should_replicate_private_decklist(owner, recipient, decklists_visible)`: strips `private_decklist` whenever `recipient != Some(owner)` and `decklists_visible == false` (retaining opaque counts only).
- `build_replicated_pod_delta_bundle` seals the projected 4-seat bundle with `ef_mtg_politics::compute_ledger_digest_64` (zero new `fn fnv1a_*` helpers).

## 3. Ante Escrow Safety Invariant

`EscrowReplicationStatus::verify_safe()` fails closed (`DeltaSyncError::ProtectedEscrowViolation`) if `starters_at_risk != 0` or `designs_at_risk != 0`.

## 4. Formal Kani Harnesses (Zero Escape)

Located in `kani_proofs` inside `delta_fow_and_escrow_sync.rs` (no assumption escapes):

1. `kani_stale_or_replayed_delta_tick_rejected`: proves `accept_monotonic_delta_tick(last_seen, incoming)` returns `false` whenever `incoming <= last_seen`.
2. `kani_non_owner_snapshot_omits_private_decklist_when_hidden`: proves non-owner and spectator views always omit live hidden zones and strictly omit `private_decklist` when `decklists_visible == false`.
