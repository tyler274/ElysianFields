# Cloud Run Pod Lifecycle and Graceful Drain

## Overview

`crates/ef-commander-dedicated-server/src/cloud_pod_lifecycle.rs` provides a zero-Bevy, `wasm32`-clean, pure-integer lifecycle controller for Cloud Run dedicated Commander pod hosts:

1. **Forward-Only Graceful `SIGTERM` Drain**: Transitions `Active -> Draining -> HandoffReady -> Terminated` (or `Draining -> Terminated`). Any phase other than `Active` strictly rejects new pod admissions.
2. **Bounded Reconnect Grace Window**: Tracks per-seat disconnect timestamps in integer ticks and rejects reconnects past `disconnect_tick + reconnect_grace_ticks` using overflow-safe arithmetic.
3. **Deterministic Idle Pod Eviction**: Evicts only pods with zero connected seats whose idle duration meets `idle_evict_ticks`, ordered by oldest `last_activity_tick` first and tie-broken by lowest `pod_id`.
4. **Canonical Handoff Digest**: `build_handoff_manifest` exports pods sorted by ascending `pod_id` and computes a 16-char lowercase hex FNV-1a 64-bit digest reusing `ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update}` (zero new local hash helpers).

## Formal Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses live in `cloud_pod_lifecycle.rs`:

- `prove_drain_blocks_admission_and_transitions_forward`: proves non-`Active` phases always reject new admissions and valid transitions never return to `Active` or leave `Terminated`.
- `prove_reconnect_grace_and_idle_eviction_exact`: proves reconnect grace window bounds and guarantees no pod with any connected seat can ever be evicted as idle.
