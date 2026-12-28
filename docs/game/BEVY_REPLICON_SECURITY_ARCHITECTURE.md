# Bevy Replicon `0.45.11` Security Architecture

Elysian Fields pairs **Bevy `0.20.1`** with **`bevy_replicon 0.45.11`** to run
authoritative 4-player Commander + spectator pods with strict fail-closed
hidden-information isolation. The security architecture spans three pure-Rust
`#![forbid(unsafe_code)]` crates wired into the Desktop GUI and CLI runner:

- [`ef-bevy-ecs-tabletop`](../../crates/ef-bevy-ecs-tabletop/src/lib.rs) —
  headless ECS tabletop world (`CardEntity`, `TapState`, `avian3d 0.8.0`
  physics, `bevy_picking` observers, `bevy_curve` arcs, `bevy_a11y` nodes,
  `States`).
- [`ef-replicon-transport`](../../crates/ef-replicon-transport/src/lib.rs) —
  `EFNT`-framed non-blocking TCP and WebSocket adapter transport, DoS caps,
  constant-time token auth, and reconnect binding recovery.
- [`ef-replicon-commander-sync`](../../crates/ef-replicon-commander-sync/src/lib.rs) —
  3-tier ECS entity separation, `SeatVisibilityFilter` replication guards,
  `FromClient<CommanderNetAction>` validator, and wire-byte canary auditing.
- [`replicon_ecs_bridge.rs`](../../crates/ef-arena-bevy-gui/src/replicon_ecs_bridge.rs) —
  Desktop GUI integration (`RepliconEcsBridgePlugin`, `RepliconNetworkStatus`,
  `build_replicon_authoritative_server_app`, `connect_replicon_client_app`) and
  the `--serve-replicon <ADDR>` CLI entry point in
  [`ef-game-app/src/main.rs`](../../crates/ef-game-app/src/main.rs).

---

## 1. Three-Tier ECS Entity Separation

`CommanderRepliconProtocolPlugin` registers an identical replication schema on
both server and client apps so `bevy_replicon`'s `ProtocolHasher` matches.
Every game-state component belongs to exactly one visibility tier:

| Tier | Visibility | Components | Replication Rule |
| --- | --- | --- | --- |
| **Tier 1 — Public** | All 4 seated players + spectators | `PublicBattlefieldPermanent`, `PublicStackEntry`, `PublicSeatSummary`, `PublicTurnPhase`, `PublicGraveyardEntry`, `PublicExileEntry`, `PublicCardBackCount` | Registered via `app.replicate::<T>()`. Counts (`PublicCardBackCount`) reveal zone cardinality without card identities. |
| **Tier 2 — Private** | Authorized seat mask only | `PrivateHandCard`, `PrivateScryBuffer`, `PrivateFaceDownSecret`, `PrivateAllianceWhisper` | Require `SeatVisibilityFilter` (`#[component(immutable)]`, default `seat_mask: 0` = deny-all). Registered via `app.replicate_filtered::<T, With<SeatVisibilityFilter>>()`. |
| **Tier 3 — Server-Only Secrets** | **Zero** clients, **zero** spectators | `AuthoritativeLibraryDeck`, `HiddenRngSeed`, `ReconnectSecretToken` | Never registered for replication. Any entity accidentally carrying `Replicated` is actively stripped before `ServerSystems::Send`. |

### `SeatVisibilityFilter` Fail-Closed Semantics

- `SeatVisibilityFilter::default()` and `SeatVisibilityFilter::server_only()` set
  `seat_mask = 0`, denying **all** clients and spectators.
- `SeatVisibilityFilter::owner_only(owner)` sets bit `1 << owner.index()`.
- `SeatVisibilityFilter::whisper(from, to)` sets only the sender and recipient bits.
- `SeatVisibilityFilter::alliance(members)` requires at least 2 distinct seats and
  masks off any bits outside `0..4` (`VALID_SEAT_BITS_MASK`).
- Spectators spawn with `SpectatorClient` and **no** `ClientSeat` component, so
  visibility checks against Tier-2 entities always return `false`.
- `PostUpdate` guards (`audit_tier3_isolation`, `audit_tier2_filter_guard`) run
  `.before(ServerSystems::Send)` every tick: Tier-3 leaks strip `Replicated`,
  and missing/tampered Tier-2 filters are locked fail-closed and recorded in
  `SecurityAuditLog`.
- Optional `SpectatorDelayBuffer` withholds public spectator frames until the
  configured delay tick window elapses.

---

## 2. `EFNT` TCP + WebSocket Adapter Framing, DoS Caps & Auth

[`ef-replicon-transport`](../../crates/ef-replicon-transport/src/lib.rs) wraps
`bevy_replicon` channel payloads inside checksum-verified 36-byte `EFNT`
envelopes reused identically by TCP and WebSocket peers via the
`WebSocketFrameTransport` trait (and `LoopbackWsServerTransport` test endpoint):

- **Channel separation**: Control messages (`AuthHello`, `AuthAccepted`,
  `AuthRejected`, `Reconnect`, `Reconnected`, `Ping`, `Pong`, `Bye`) travel as
  JSON on `CHANNEL_CONTROL`; opaque `bevy_replicon` payloads travel on
  `CHANNEL_SYNC` prefixed by a little-endian `u16` Replicon channel index
  (`DATA_CHANNEL_PREFIX_LEN = 2`).
- **DoS & memory bounds**:
  - `DEFAULT_MAX_FRAME_BYTES` = 64 KiB (`ef_commander_tcp_net::MAX_PAYLOAD_BYTES`).
  - `MAX_FRAME_BYTES` = 1 MiB hard ceiling (matching the WebSocket gateway).
  - `DEFAULT_MAX_INBOUND_BUFFER_BYTES` = 256 KiB per-connection unread cap.
  - Configurable `max_seats` (`1..=4`), `max_connections` (default `16`), and
    `unauth_idle_timeout` (default `5 s`).
  - Oversized frames, inbound buffer overflows, bad magic/version/checksums,
    out-of-bounds Replicon channel IDs, and unauthenticated data sends are
    rejected fail-closed and counted in `TransportStats` with a rolling FNV-1a
    64-bit telemetry digest.
- **Constant-time authentication**:
  - `SessionToken::parse` enforces non-empty printable ASCII tokens capped at
    `MAX_TOKEN_BYTES = 128`.
  - `SessionToken::ct_eq` and `AuthPolicy::PreShared` compare token bytes with
    branchless XOR accumulation (`ct_eq_bytes`) to eliminate timing side channels.
  - `AuthPolicy::OpenUnique` accepts well-formed unique tokens for local/LAN play;
    `AuthPolicy::PreShared` enforces an explicit allowlist.
- **Reconnect restoration**:
  - Accepted handshakes bind a seat index to a persistent `bevy_replicon`
    `NetworkId` inside `AuthTable` and return a server-issued `reconnect_token`.
  - `ControlMessage::Reconnect` verifies the token, rejects stale/unknown or
    conflicting claims, and restores the seat's persistent `NetworkId` on a new
    ECS client entity while preserving `SeatVisibilityFilter` bindings.

---

## 3. `FromClient<CommanderNetAction>` Validator & `postcard` Wire Safety

Client actions arrive exclusively as `FromClient<CommanderNetAction>` events on
`Channel::Ordered` and are inspected by the server-authoritative
`validate_client_action` observer before entering `ValidatedActionQueue`:

- **Identity & role binding**: Spectators (`SpectatorClient`) and
  unauthenticated clients are denied every action. Seated clients must supply a
  `claimed_seat` matching their server-assigned `ClientSeat`; spoofs are
  rejected and logged in `SecurityAuditLog`.
- **Turn & timing authority**: `TurnAuthorityState` rejects out-of-turn casts,
  priority passes without priority, and sorcery-speed actions outside main
  phase with an empty stack.
- **Hidden-zone peek prevention**: `NetTargetRef::HiddenZoneEntity` requests
  targeting opponent hands, scry buffers, face-down permanents, or libraries are
  rejected before touching game state.
- **Chat & whisper enforcement**: Whispers reject self-targeting and sender
  spoofs; alliance whispers require sender membership and at least 2 distinct
  seats. `NetMessageFirewall` validates text length, strips/rejects control
  characters, and enforces `SpoilerFirewall` constraints.
- **`postcard` wire-format safety**:
  - `bevy_replicon` serializes registered components and events using compact
    binary `postcard` framing with no self-describing arbitrary type tags or
    dynamic eval paths.
  - Every `CHANNEL_SYNC` envelope is bounded by `max_frame_bytes` and checked
    against `max_replicon_channels` before reaching `ServerMessages` or
    `ClientMessages`, preventing unbounded allocation or channel confusion.

---

## 4. Adversarial Zero-Leak Verification Evidence

[`adversarial_zero_leak.rs`](../../crates/ef-replicon-commander-sync/tests/adversarial_zero_leak.rs)
drives a real headless 4-player + 1-spectator Bevy `0.20.1` +
`bevy_replicon 0.45.11` server, captures the raw outbound byte buffers per
client directly from `ServerMessages` via `ServerWireCapture`, and scans every
`(client, secret_canary)` pair with `audit_wire_matrix`:

- **`t11_full_adversarial_4p_plus_spectator_wire_byte_canary_matrix`**:
  - Verified across initial spawn tick **and** subsequent change/update tick.
  - **`28`** authorized canary hits verified.
  - **`157`** unauthorized `(client, canary)` pairs checked — **`0` leaked bytes**.
- Targeted matrix coverage in the same suite verifies:
  - Private hands (`64` unauthorized pairs = `0` bytes leaked), scry buffers
    (`16` pairs = `0` bytes), face-down secrets (`16` pairs = `0` bytes).
  - 2-seat and 3-seat alliance whispers (`3` and `2` pairs = `0` bytes), 1-to-1
    whispers (`3` pairs = `0` bytes).
  - Tier-3 library decks (`20` pairs = `0` bytes), hidden RNG seeds (`15` pairs
    = `0` bytes), reconnect secret tokens (`20` pairs = `0` bytes).
  - Dynamic mutation, visibility revocation, missing/stripped
    `SeatVisibilityFilter`, accidental `Replicated` on Tier-3, spoofed seats,
    spectator actions, unauthenticated sends, hidden-zone target peeks, and
    late-joining spectators.

---

## 5. Desktop GUI & CLI Integration

- Inside `ArenaBevyGuiPlugin`, `RepliconEcsBridgePlugin` mounts
  `TabletopEcsPlugin` alongside `TransformPlugin` and `avian3d`
  `PhysicsPlugins`, synchronizing every `RedactedTableSnapshot` into ECS
  entities (`CardEntity`, `TapState`, `TabletopCardPhysics`,
  `TabletopScreenState`, `TurnStepState`, `TargetingArcSamples`,
  `AccessibilityNode`) via `sync_arena_snapshot_to_ecs_tabletop`.
- `RepliconNetworkStatus` exposes live mode, sync count, card count, screen/step
  labels, FNV-1a ECS digest, filter/isolation flags, and security violation
  counts.
- Launch a headless authoritative server directly from `ef-game-app`:

  ```bash
  ef-game-app --serve-replicon 127.0.0.1:7790 --seats 4
  ```

## Related Documentation

- [Bevy ECS-First Architecture](./BEVY_ECS_FIRST_ARCHITECTURE.md)
- [Dedicated Multiplayer Arena UX](./DEDICATED_MULTIPLAYER_ARENA_UX.md)
