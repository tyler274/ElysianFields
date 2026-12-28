# Token Swarm ECS Scaling (`ef-bevy-rules-ecs` x `ef-gpu-ecs-swarms`)

Architecture and measured performance documentation for the unified token swarm scaling pipeline
connecting `ef-bevy-rules-ecs` (`MtgRulesEcsPlugin`, `TokenStackCount`, CR 613 layers, CR 704.5
SBAs, CR 603.3 APNAP triggers, `bevy_replicon 0.45.11`) directly to `ef-gpu-ecs-swarms`
(`TokenSwarmBucket`, copy-on-write split-on-divergence, `BatchedTriggerQueue`, fixed 64 B
`ReplicatedTokenBucket`, and `SwarmVisualBadge`).

See also [`MASSIVE_TOKEN_SWARM_SCALING.md`](./MASSIVE_TOKEN_SWARM_SCALING.md) for the standalone
`ef-gpu-ecs-swarms` design and GPU proxy compaction bank details.

## 1. Unified Architecture

- **Single authoritative DAG edge**: `ef-bevy-rules-ecs` depends on
  `ef-gpu-ecs-swarms = { workspace = true, features = ["bevy-plugin"] }` (no circular dependency,
  `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown` clean).
- **1 ECS entity per distinct bucket**:
  - `TokenSwarmRegistry` and `BatchedTriggerQueue` are initialized as resources by
    `MtgRulesEcsPlugin`, alongside `SwarmRulesStats`.
  - `spawn_token_swarm_bucket()` spawns or coalesces inside `TokenSwarmRegistry` and maintains
    strictly one `MtgObjectEntity` per distinct bucket carrying `TokenStackCount(count)`,
    `TokenSwarmBucketLink(bucket_id)`, and `SwarmVisualBadge`.
- **Copy-on-write split-on-divergence**:
  - `split_token_swarm_bucket()` atomically splits `N -> (N - k, k)` inside `TokenSwarmRegistry`,
    preserves deterministic `(timestamp, object_identity)` ordering, syncs `Tapped`,
    `SummoningSick`, `DamageMarked`, and `Counters`, and auto-re-coalesces identical
    attachment-free siblings.
  - Only components whose presence actually changed are inserted/removed to avoid redundant
    archetype moves on hot doubling/split paths.
- **O(distinct buckets) CR 613 layer projection**:
  - `evaluate_ecs_layers()` solves CR 613.1-613.11 via `ef-layer-dependency-solver` over one
    representative `MtgObjectEntity` per distinct bucket, then writes solved `(power, toughness)`
    back into both `TokenSwarmRegistry::apply_layer_projection()` and `SwarmVisualBadge::cr_613_stats`.
  - `apply_token_swarm_pt_sweep()` applies uniform P/T sweeps (e.g., `-1/-1` or `-2/-2` wraths)
    to `TokenSwarmRegistry` and records a matching Layer 7c `ContinuousEffectEntity`
    (`SwarmPtSweepEffect`) so subsequent CR 613 solves preserve the delta (CR 613.4c).
- **O(distinct buckets) CR 704.5 SBAs**:
  - `move_to_owners_graveyard()` and `apply_token_swarm_sba_sweep()` remove destroyed buckets from
    `TokenSwarmRegistry`, emit `SbaApplied`, and update `SwarmRulesStats`.
- **APNAP `BatchedTriggerQueue`**:
  - `enqueue_batched_trigger_apnap()` derives APNAP rank directly from `TurnOrderResource::apnap_order()`.
  - `flush_batched_triggers_as_stack_entries()` emits strictly one `StackEntryData` entity per
    collapsed batch carrying `TokenStackCount(entry.trigger_count)`.
  - `BatchedTriggerQueue::peel_one()` peels one LIFO trigger instance at a time for mid-batch
    responses, matching scalar LIFO execution with zero divergence.
- **Pure-ASCII `SwarmVisualBadge`**:
  - `SwarmVisualBadge` stores `count: u64`, `display_instances: u8` strictly clamped to `1..=5`
    (`display_instances_for_count`), pure-ASCII `formatted_badge` (`format_token_badge_ascii`:
    `"x1"`, `"x100"`, `"x1.2K"`, `"x10K"`, `"x1.0M"`, `"x1.0B"`), and `cr_613_stats: (i32, i32)`.
- **O(1) 64-byte `bevy_replicon 0.45.11` wire projection**:
  - `PublicTokenSwarmBucketComponent` stores the fixed 64-byte little-endian encoding of
    `ReplicatedTokenBucket` as two `[u8; 32]` fields (`wire_lo`, `wire_hi`), which postcard
    serializes as 64 contiguous raw bytes with zero length prefix regardless of token count.
  - Registered as Tier-1 public via `RulesReplicationProtocolPlugin` and emitted by
    `sync_rules_to_replication()` without replicating local `SwarmVisualBadge` state.

## 2. Measured Timings & Wire Budget

Measured in `opt-level=0` debug test builds (`cargo test --offline -p ef-bevy-rules-ecs --test swarm_rules_integration -- --nocapture` and `cargo test --offline -p ef-gpu-ecs-swarms -- --nocapture`):

| Benchmark | Workload | Result | Measured Time / Size |
| --- | --- | --- | --- |
| `scute_swarm_20_landfalls` (`ef-gpu-ecs-swarms`) | 1 -> 1,048,576 tokens, 20 landfalls, layer proj, DTO, SBA | 1 bucket, 1 layer desc | `592 us` (`0.59 ms`), `64 B` DTO |
| `krenko_split_sweep` (`ef-gpu-ecs-swarms`) | 10,000 Goblins, 3 CoW combat/damage splits, `-1/-1` wrath | 4 buckets -> 0 surviving | `516 us` (`0.52 ms`) |
| `g86_scute_1m_cow_wrath` (`ef-bevy-rules-ecs`) | 20 doublings (`1,048,576` tokens), Bolt (`100`) & `-1/-1` counter (`200`) CoW splits, CR 613 anthem (`+1/+1`), `-2/-2` wrath sweep + SBA | 3 buckets destroyed, `1,048,576` tokens swept, `0` surviving | `4,087 us` (`4.09 ms`) total (`double=594 us`, `cycle1=1,108 us`, `cycle2=467 us`, `wrath=1,197 us`) |
| `g86_krenko_10k_apnap` (`ef-bevy-rules-ecs`) | Scalar oracle parity `N=1..=16` (`0` divergence) + 10,000 Krenko Goblins with P1 Impact Tremors & P3 Soul Warden APNAP batching | 2 stack batches (`20,000` triggers flushed), `P1=40, P2=-9960, P3=40, P4=-9960` | `629 us` (`0.63 ms`) |
| `g86_replicon_wire` (`ef-bevy-rules-ecs`) | `bevy_replicon 0.45.11` `ServerPlugin` wire capture across `count` in `1, 10, 100, 1K, 10K, 100K, 1M, 1,048,576, 1B` | Exact `64 B` payload intact for client & spectator, **0 B growth** across `1..=10^9` | `dto_bytes=64`, `total_client_bytes=141`, `baseline_no_bucket=47`, `per_bucket_wire_delta=94` (`64 B` payload + `30 B` `bevy_replicon` entity/component framing) |

## 3. Verification Commands

```bash
cargo fmt --check -p ef-bevy-rules-ecs -p ef-gpu-ecs-swarms
cargo test --offline -p ef-bevy-rules-ecs -p ef-gpu-ecs-swarms
cargo clippy --offline -p ef-bevy-rules-ecs -p ef-gpu-ecs-swarms --all-targets -- -D warnings
cargo check --offline --target wasm32-unknown-unknown -p ef-bevy-rules-ecs -p ef-gpu-ecs-swarms
```
