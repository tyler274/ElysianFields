# Bevy ECS-First Tabletop Architecture

Elysian Fields uses **Bevy `0.20.1`** as its unified, clean-room ECS foundation
across desktop, browser (`wasm32-unknown-unknown`), and headless CI verification.
[`ef-bevy-ecs-tabletop`](../../crates/ef-bevy-ecs-tabletop/src/lib.rs) defines
the headless ECS-first tabletop plugin so rules integration, interaction logic,
card physics, targeting arcs, turn states, and screen-reader metadata run
identically without a GPU or OS window.

## Stack Overview

| Layer | Crate / Module | Responsibility |
| --- | --- | --- |
| Rules Kernel | [`ef-mtg-rules`](../../crates/ef-mtg-rules/src/lib.rs) | Pure MTG & Commander domain types (`ObjectId`, `PlayerId`, `ZoneKind`, `Phase`, `TapState`), CR 500–514 turn sequence, CR 704.5 SBAs, and legality validation. |
| Authoritative Session | [`ef-commander-live-session`](../../crates/ef-commander-live-session/src/lib.rs) | 2–4 player match engine producing hidden-info-redacted `RedactedTableSnapshot` payloads and deterministic `fnv1a_64` digests. |
| Multiplayer Replication | `bevy_replicon 0.45.11` | Authoritative server-to-client snapshot replication and transport framing (`ef-net-commander`, `ef-net-transport`). |
| Headless Tabletop ECS | [`ef-bevy-ecs-tabletop`](../../crates/ef-bevy-ecs-tabletop/src/lib.rs) | Core ECS card components, `avian3d` card physics, `bevy_state` screen/turn machines, `Observer` + `bevy_picking` interactions, `bevy_curve` Bezier targeting arcs, and `bevy_a11y` / `accesskit` sync. |
| 3D Motion & Presentation | [`ef-bevy-table-3d`](../../crates/ef-bevy-table-3d/src/lib.rs), [`ef-bevy-renderer`](../../crates/ef-bevy-renderer/src/lib.rs) | Rig animation clips, clarity curve transitions, camera framing, and GPU render graph extraction. |
| Desktop / Web Shell | [`ef-arena-bevy-gui`](../../crates/ef-arena-bevy-gui/Cargo.toml) | Windowed client shell layering HUD layout, fonts, and GPU backends onto the same ECS plugin. |

## Data & Control Flow

```text
RedactedTableSnapshot (ef-commander-live-session / bevy_replicon 0.45.11)
        │
        ▼
ingest_redacted_snapshot  ──►  CardEntityIndex (1 Entity per ObjectId)
        │
        ├──► NextState<TabletopScreenState> / NextState<TurnStepState> (bevy_state)
        │
        ▼
TabletopEcsPlugin (Update schedule, chained)
  1. step_card_physics_and_transforms  (avian3d 0.8.0 RigidBody/Collider + damped spring height)
  2. sync_targeting_arcs               (bevy_curve CubicBezier sampling + duplicate arc pruning)
  3. sync_card_accessibility_nodes     (bevy_a11y / accesskit 0.24.1 labels, roles, states)

PointerOver / PointerOut / PointerClick / PointerDragStart / PointerDragDrop (bevy_picking)
        │
        ▼ (global Observers)
CardHovered / CardClicked / CardDragStarted / CardDroppedOnTarget (EntityEvent)
        │
        ▼
CardHoverState / CardFocusState / TapState / TargetingSource / TargetingArcEntity
```

## Core Subsystems

### 1. ECS Components & `avian3d 0.8.0` Card Physics

Every card on the tabletop is represented by a single ECS entity indexed by
`ObjectId` inside `CardEntityIndex`:

- **Identity & Zone**: `CardEntity` (`object_id`, `oracle_name`, `seat`, `zone: CardZone`)
  mirrors `ef_mtg_rules::ZoneKind` (Ante excluded).
- **Orientation & Interaction State**: `TapState` (`Untapped` at `0°`, `Tapped`
  at `-90°` Y-axis), `CardHoverState` (`Idle`, `Hovered`, `Dragged`),
  `CardFocusState` (`Unfocused`, `Focused`, `Inspected`).
- **Semantic Tags**: `ManaSourceTag`, `TargetableTag`, `CommanderTag`.
- **Targeting State**: `TargetingSource` tracks active target locking and pointer coordinates.
- **Physical Layout & Motion**: `TabletopCardSlot` holds the deterministic rest
  anchor; `TabletopCardPhysics` pairs with `avian3d 0.8.0`
  `RigidBody::Kinematic` and `Collider::cuboid(CARD_WIDTH, CARD_THICKNESS, CARD_HEIGHT)`
  to run damped harmonic spring hover lift, settle, and tabletop slam recoil
  with strict non-finite and floor-tunneling guards.

### 2. `bevy_state` Screen & Turn Step State Machines

- **`TabletopScreenState`**: `MainMenu`, `Deckbuilder`, `LobbyRule0`,
  `Mulligan`, `InMatch`, `ColorChallenge`, and `MatchSummary`, with direct
  mapping from `ef_commander_live_session::SessionPhase`.
- **`TurnStepState`**: all 12 CR 500–514 turn steps (`Untap`, `Upkeep`, `Draw`,
  `PrecombatMain`, `BeginningOfCombat`, `DeclareAttackers`, `DeclareBlockers`,
  `CombatDamage`, `EndOfCombat`, `PostcombatMain`, `End`, `Cleanup`) with exact
  bidirectional conversion to `ef_mtg_rules::Phase` and priority checks.

### 3. `Observer`-Driven `bevy_picking` Interaction Pipeline

Pointer input from `bevy_picking` (`PointerOver`, `PointerOut`, `PointerClick`,
`PointerDragStart`, `PointerDragDrop`) is bridged via Bevy global `Observer`
systems to domain `EntityEvent` types:

- `CardHovered` updates `CardHoverState` and raises/lowers the card's spring target height.
- `CardClicked` maintains exclusive `CardFocusState::Focused` and optionally
  toggles `TapState` with a tabletop slam pulse.
- `CardDragStarted` enters `CardHoverState::Dragged`, attaches `TargetingSource`,
  and spawns or reuses a single canonical `TargetingArcEntity`.
- `CardDroppedOnTarget` validates `TargetableTag`, locks `TargetingSource`,
  slams the source card back to the mat, and records accepted/rejected outcomes
  in `TabletopInteractionLog`.

### 4. `bevy_curve` / `bevy_gizmos` Cubic Bezier Targeting Arcs

`sample_cubic_bezier_arc` builds a `bevy::curve::cubic_splines::CubicBezier`
curve from `[p0, p1, p2, p3]` with symmetric elevated control handles reaching
`midpoint.y + apex_height` at `t = 0.5`. `sync_targeting_arcs` keeps endpoints
aligned with live `Transform`s, prunes any duplicate arcs sharing the same
source `Entity`, and publishes sampled polylines in `TargetingArcSamples` ready
for `bevy_gizmos` or GPU ribbon renderers.

### 5. `bevy_a11y` / `accesskit 0.24.1` Screen-Reader Sync

`sync_card_accessibility_nodes` updates `bevy::a11y::AccessibilityNode` on every
card entity each tick with `accesskit::Role::Button`, a descriptive label
(`"<name> (<zone>, seat <n>)"`, plus `[commander]` when applicable), `Toggled`
state matching `TapState`, `selected` state matching focus/inspection,
`state_description` (`tapped`/`untapped`, `hovered`/`dragging`,
`focused`/`inspected`), and role metadata (`mana source`, `legal target`).

## Determinism & Verification

- **No Duplicate Entity IDs**: `CardEntityIndex` maps each `ObjectId` to one
  ECS `Entity`, and `TargetingArcSamples` maps each source `Entity` to one
  canonical arc.
- **Deterministic Snapshot Digest**: `export_ecs_snapshot` emits a sorted,
  serializable `EcsTabletopSnapshot`, and `ecs_snapshot_digest` computes a
  stable 64-bit FNV-1a hash using `ef_commander_live_session::fnv1a_64`.
- **Headless Test Suite**: `cargo test --offline -p ef-bevy-ecs-tabletop` runs
  30 headless `App::new()` ECS tests covering state machines, zone transitions,
  tap rotations, `avian3d` spring/slam physics, `Observer` and `bevy_picking`
  dispatch, cubic Bezier sampling, `accesskit` node sync, and deterministic
  snapshot digests.

## Related Documentation

- [Bevy 3D Tabletop Runtime (`ef-bevy-table-3d`)](./BEVY_3D_TABLETOP_RUNTIME.md)
- [Bevy Live Renderer Architecture](./BEVY_LIVE_RENDERER_ARCHITECTURE.md)
