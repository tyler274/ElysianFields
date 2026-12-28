# Bevy ECS MTG & Commander Rules Engine (`ef-bevy-rules-ecs`)

`crates/ef-bevy-rules-ecs` provides the authoritative, headless, `wasm32`-clean, `#![forbid(unsafe_code)]` Bevy `0.20.1` ECS-first rules engine plugin (`MtgRulesEcsPlugin`) for Magic: The Gathering and 4-player Commander.

## 1. Architecture Overview

The engine composes directly with existing verified workspace crates rather than duplicating domain logic:

- **`ef-mtg-rules`**: Canonical `PlayerId`, `ObjectId`, `ZoneKind`, `ManaCost`, `ManaPool`, `Phase`, `TurnOrder`, `FormatRules`, `LossReason`, `DestroyReason`, and differential parity oracle.
- **`ef-layer-dependency-solver`**: Pure CR 613.1–613.11 continuous-effect solver with CR 613.3 CDA partitioning, CR 613.6 multi-layer lock-in, and CR 613.8 Tarjan sink-SCC dependency-cycle breaking.
- **`ef-recursive-subgame-engine`**: CR 727 invariants (`MAX_SUBGAME_DEPTH = 4`, `LossPenalty`, `compute_life_loss`, `apply_life_penalty`, `SubgameOriginKind`, `SubgameOutcome`, `WishRejectionReason`).
- **`ef-replicon-commander-sync` + `bevy_replicon 0.45.11`**: Zero-leak 3-tier game-information separation and `SeatVisibilityFilter` (default deny-all mask `0`).

### Core ECS Entities & Components

| Archetype | Marker | Key Components |
| --- | --- | --- |
| Player seat | `PlayerSeat` | `LifeTotal(i32)`, `PoisonCounters(u32)`, `CommanderDamageLedger`, `ManaPoolComponent`, `Eliminated` |
| Zone | `ZoneEntity` | `kind: ZoneKind`, `owner: Option<Entity>` (`Battlefield`/`Stack` shared) |
| MTG object | `MtgObjectEntity` | `ObjectIdentity(u64)`, `Timestamp(u64)`, `ExternalObjectId`, `TokenStackCount(u64)` (default `1` for `[G81.6]` token coalescing), `PrintedCharacteristics`, `EffectiveCharacteristics`, `Owner`, `Controller`, `InZone`, `ZoneOrder(u32)`, `Tapped`, `SummoningSick`, `Counters`, `DamageMarked`, `AttachedTo`, `CommanderOf`, `CommanderTax`, `FaceDown`, `StackEntryData` |
| Continuous effect | `ContinuousEffectEntity` | `ObjectIdentity(u64)`, `Timestamp(u64)`, `ContinuousEffectData` |
| Pending trigger | `PendingTriggerEntity` | `PendingTriggerData` (source, controller, APNAP sequence) |

Per **CR 400.7**, every zone transition assigns a strictly fresh `ObjectIdentity` and monotonic `Timestamp` via `IdentityAllocator`, clearing battlefield-only status markers (`Tapped`, `SummoningSick`, `DamageMarked`, `AttachedTo`).

## 2. Dedicated Single-Threaded `RulesSchedule`

`MtgRulesEcsPlugin` registers a dedicated `RulesSchedule` configured with `ExecutorKind::SingleThreaded` and strictly chained `RulesSet` stages so every action executes deterministically:

```text
ValidateAction (CR 601.2 / 728 staging + atomic rollback)
  -> ApplyReplacements (CR 614 damage/zone rewrites)
  -> CommitAction (atomic ECS mutations + Bevy Observer events)
  -> EvaluateLayers (CR 613.1-613.11 via ef-layer-dependency-solver)
  -> StateBasedActionsLoop (CR 704.5 fixed-point, re-running layers until quiescent)
  -> FlushApnapTriggers (CR 603.3 APNAP ordering onto LIFO stack)
  -> UpdatePriorityAndAutoPass (CR 117 + Arena Smart Auto-Pass)
```

### Observer Events

Emitted atomically during execution and captured by `RulesEventLog`:

- `ZoneChanged` (records `old_identity` and fresh CR 400.7 `new_identity`)
- `SpellCast`
- `DamageDealt`
- `PhaseChanged`
- `CombatResolved`
- `SbaApplied`
- `TriggerFlushed`

## 3. Comprehensive Rules Coverage

- **CR 117 / CR 500–514**: Full 12-step turn structure (`TurnPhase` and `TurnStep` Bevy `States`), APNAP turn order, mana pool emptying at step transitions, untap/draw/cleanup turn-based actions, and Arena-semantics `SmartAutoPassPolicy` (auto-passes players with zero legal non-pass actions while players with legal plays retain priority).
- **CR 400.7**: Fresh `ObjectIdentity` assigned on every zone transition.
- **CR 601.2 / CR 728.1**: Pre-action `StagingRollbackSnapshot` guarantees illegal casts and land plays roll back with zero leaked mana, tax, land-drop, or zone mutation.
- **CR 603.3**: `FlushApnapTriggers` pushes pending triggers onto the LIFO stack in APNAP order (active player first/bottom, non-active players on top to resolve first).
- **CR 613.1–613.11 / CR 613.8**: `EvaluateLayers` sorts continuous effects by `(Timestamp, ObjectIdentity)` and delegates to `ef_layer_dependency_solver::solve_layers`. Handles `Blood Moon` + `Urborg`, `Humility` + `Opalescence`, and dependency cycles identically to the pure solver.
- **CR 614**: `ReplacementRegistry` rewrites damage (`MultiplyDamage`, `PreventDamage`) and zone transitions (`CommanderRedirectToCommandZone`, CR 903.9a) before commit.
- **CR 704.5**: Fixed-point loop re-running CR 613 layers after every batch until quiescent:
  - 0 or less life (704.5a)
  - Failed empty-library draw (704.5b)
  - 10+ poison counters (704.5c)
  - 21+ single-commander combat damage (903.10a)
  - 0 or less effective toughness (704.5f)
  - Lethal marked damage (704.5g)
  - Legend rule duplicate removal (704.5j)
  - Unattached Aura removal (704.5m)
  - Invalid Equipment detachment (704.5n)
  - `+1/+1` and `-1/-1` counter annihilation (704.5q)
- **CR 727**: `SubgameWorldStack(Vec<World>)` parks each suspended parent in an isolated Bevy `World` (hard-capped at `depth 0..=4`), resets child life/tax/damage scopes independently, rejects sideboard wishes targeting cards in suspended parent games (`WishRejectionReason::InSuspendedParentGame`), and unwinds CR 727.4 penalties (`HalveLifeRoundedUp`) on return.

## 4. `bevy_replicon 0.45.11` 3-Tier Visibility Model

`RulesReplicationProtocolPlugin` enforces strict game-information separation across all network clients and spectators:

| Tier | Registration | Components | Visibility |
| --- | --- | --- | --- |
| **Tier 1 (Public)** | `replicate::<T>()` | `PublicBattlefieldComponent`, `PublicStackComponent`, `PublicGraveyardComponent`, `PublicExileComponent`, `PublicLifeComponent`, `PublicTurnStateComponent` | All seated players & spectators |
| **Tier 2 (Private)** | `replicate_filtered::<T, With<SeatVisibilityFilter>>()` | `PrivateHandComponent`, `PrivateFaceDownComponent`, `PrivateScryComponent` | Owning seat only via `SeatVisibilityFilter` (default deny-all mask `0`) |
| **Tier 3 (Server-Only)** | **Never registered** | `ServerLibraryDeckComponent`, `ServerRngSeedComponent` | Authoritative server only; runtime guard strips accidental `Replicated` before `ServerSystems::Send` |

Runtime guards `audit_rules_tier3_isolation` and `audit_rules_tier2_filter_guard` run before `ServerSystems::Send` and log any remediation into `RulesSecurityAuditLog`.

## 5. Verification

```bash
cargo test --offline -p ef-bevy-rules-ecs
cargo check --offline -p ef-bevy-rules-ecs --target wasm32-unknown-unknown
cargo clippy --offline -p ef-bevy-rules-ecs --all-targets -- -D warnings
cargo fmt --check -p ef-bevy-rules-ecs
```
