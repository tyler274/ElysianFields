# Asset Swap Orchestrator Rollback & Slot Bounds

Pure-integer, `wasm32`-clean atomic asset-swap slot reservation and rollback
bounds in `ef-asset-swap-orchestrator::swap_rollback_and_slot_bounds`.

## Design Invariants

- **Slot cap bounds**: Enforces `1..=MAX_SWAP_SLOTS_CAP` (`32`) with exact
  `active_slots <= cap` accounting across reservations and releases.
- **Distinct active handles**: Rejects assigning an asset handle already live in
  another reserved slot (`DuplicateHandle`).
- **Deterministic atomic rollback**: Failed swaps leave the previous handle
  intact, keep the slot reserved, and clear transient `backup_handle` /
  `swap_pending` flags with zero orphan state.
- **Monotonic swap epoch**: Every finalized commit or rollback advances `epoch`
  by `1` and fails closed on `u64::MAX` overflow (`SwapEpochOverflow`).
- **Formal verification**: Two unconditional `#[cfg(kani)]` harnesses prove
  atomic rollback restoration, distinct handle isolation, and monotonic epoch
  progression.
