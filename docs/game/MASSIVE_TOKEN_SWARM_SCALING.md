# Massive Token Swarm Scaling (`ef-gpu-ecs-swarms`)

This document describes the O(distinct buckets) massive token scaling architecture and the
opt-in Bevy `0.20.1` plugin (`EfGpuTokenSwarmPlugin`) implemented in `crates/ef-gpu-ecs-swarms`.

## 1. Motivation

Exponential token generators such as *Scute Swarm* (`1 -> 1,048,576` tokens across 20 landfalls)
and wide combat boards such as *Krenko, Mob Boss* (`10,000+` Goblin tokens) overwhelm naive
one-entity-per-token ECS simulations, CR 613 layer evaluators, replication channels, and 3D renderers.

`ef-gpu-ecs-swarms` solves this by keeping logical population counts in `u64` buckets and bounding
ECS entities, layer evaluations, trigger entries, wire packets, and GPU instanced draw proxies to
**O(distinct behavioral equivalence classes)**.

## 2. Bucket Coalescing (`TokenEquivalenceKey` & `TokenSwarmBucket`)

Identical unattached, untargeted tokens sharing the same `TokenEquivalenceKey` coalesce into one
`TokenSwarmBucket` with `count: u64`:

- `template_id: u64` — card/token template identifier.
- `controller: u32` / `owner: u32` — controlling and owning player seats.
- `flags: TokenStatusFlags` (`u8` bitfield) — `tapped`, `summoning_sick`, `attachment_free`, `targeted`.
- `counters_hash: u64` — deterministic FNV-1a 64-bit hash of `+1/+1`, `-1/-1`, and custom counters.
- `damage_marked: u32` — marked damage since cleanup.
- `combat_role: CombatRole` (`u8`) — `Idle`, `Attacking`, or `Blocking`.

Safety invariants:
- Checked/saturating `u64` arithmetic prevents silent overflow.
- Optional Rule-0 `max_tokens_per_bucket` cap fails closed with `SwarmError::BucketCapExceeded`.
- Tokens with `attachment_free == false` (enchanted/equipped) or `targeted == true` never coalesce
  with siblings.

## 3. Split-on-Divergence (Copy-on-Write)

`TokenSwarmRegistry::split_bucket(bucket_id, split_count, mutation)` atomically splits `N` tokens
into:

- Remainder `(N - k)` retaining the original `(bucket_id, timestamp, object_identity)`.
- Diverged subset `k` receiving the next monotonic `(bucket_id, timestamp, object_identity)` and
  applying `TokenMutation` (attack, block, tap, summoning sickness, target flag, damage,
  `+1/+1` / `-1/-1` counter cancellation per CR 704.5q, attach/detach, P/T delta, or batched steps).

After mutation or `clear_combat_and_damage()`, identical attachment-free siblings automatically
re-coalesce, preserving the earliest `(timestamp, object_identity)` ordering.

## 4. O(distinct buckets) Layers, SBAs, and Batched APNAP Triggers

- **`project_buckets_for_layers()`**: emits exactly 1 `LayerBucketDescriptor` per distinct bucket
  sorted deterministically by `(timestamp, object_identity)`. CR 613 evaluation scales with distinct
  buckets rather than total token count.
- **`apply_global_pt_sweep()` & `run_state_based_actions()`**: apply `-1/-1` sweeps and CR 704.5f /
  704.5g lethality checks in one O(distinct buckets) pass.
- **`BatchedTriggerQueue`**: collapses `N` identical ETB, dies, landfall, attack, upkeep, or custom
  triggers into a single APNAP stack entry (`trigger_count: u64`).
  - `resolve_top_batch()` pops an uncontested batch in O(1).
  - `peel_one()` peels exactly **1** trigger instance off the top of the APNAP stack (LIFO, highest
    `apnap_rank` first) when a player responds or interrupts mid-stack.

## 5. O(1) `bevy_replicon` Wire DTO (`ReplicatedTokenBucket`)

`ReplicatedTokenBucket` encodes each bucket into a fixed **64-byte** little-endian payload
(`REPLICATED_TOKEN_BUCKET_BYTES = 64`, strictly under the `96`-byte ceiling) regardless of whether
`count` is `10`, `1,000,000`, or `u64::MAX`. A 20-landfall Scute Swarm board replicates in **64 bytes**.

## 6. Arena Logarithmic 3D Stack Visual Summaries

`TokenSwarmVisualSummary` translates logical token counts into bounded 3D visual stacks:

- **Stack thickness**: `min(max_height, 1 + floor(log2(count)))` (integer-only via `leading_zeros()`).
- **Compact badge labels**: integer-only formatter producing `×12`, `×1.2K`, `×1.0M`, `×1.0B`.
- **Bounded GPU proxies**: total allocated proxy rows synced into `GpuSubEcs` never exceed
  `token_proxy_capacity`.

## 7. Opt-In Bevy `0.20.1` Plugin (`--features bevy-plugin`)

Enabling the optional `bevy-plugin` feature adds Bevy `Component` / `Resource` derives to
`TokenSwarmBucket`, `TokenSwarmRegistry`, `BatchedTriggerQueue`, and `TokenSwarmVisualSummary`, and
exports `EfGpuTokenSwarmPlugin`:

1. **`SwarmPluginSystemSet::SyncBuckets`**: reconciles `TokenSwarmBucket` entities (or
   `TokenSwarmRegistry` when no entities exist) into bounded SoA `GpuSubEcs` proxy slots.
2. **`SwarmPluginSystemSet::StepGpuSwarm`**: steps `GpuSubEcs` at fixed `dt`, runs ping-pong
   compaction, emits 48-byte `FrameStatGpu` telemetry records, executes periodic `sync_barrier`
   reclamation, enforces `<= 5%` (`MAX_CPU_OVERHEAD_BPS = 500`) host CPU overhead, and audits exact
   byte conservation via `audit_swarm_arena_conservation`.
3. **`SwarmPluginSystemSet::PublishSummary`**: refreshes the `TokenSwarmVisualSummary` resource.

Default (headless / formal-verification) builds keep zero Bevy dependency and `#![forbid(unsafe_code)]`.

## 8. Verification Commands

```bash
cargo test --offline -p ef-gpu-ecs-swarms
cargo test --offline -p ef-gpu-ecs-swarms --all-features
cargo check --offline -p ef-gpu-ecs-swarms --all-features --target wasm32-unknown-unknown
cargo clippy --offline -p ef-gpu-ecs-swarms --all-features --all-targets -- -D warnings
cargo fmt --check -p ef-gpu-ecs-swarms
```
