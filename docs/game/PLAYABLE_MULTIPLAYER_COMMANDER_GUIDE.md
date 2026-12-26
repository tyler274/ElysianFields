# Playable Multiplayer Commander Guide

Operator, player, and QA guide for the live 4-player MTG Arena–style Commander client built across:

- [`ef-commander-live-session`](../../crates/ef-commander-live-session/src/lib.rs) — authoritative 2–4 player rules-enforced Commander engine (`ef-mtg-rules`) with 4 legal 100-card decks, London Mulligan, `+2` Command Zone tax, APNAP priority, LIFO stack, 21 lethal commander damage, and strict per-seat snapshot redaction.
- [`ef-commander-tcp-net`](../../crates/ef-commander-tcp-net/src/lib.rs) — real `std::net` `EFNT`-framed multi-client TCP pod server and non-blocking client with FNV-1a checksums, reconnect tokens, and fail-closed frame validation.
- [`ef-arena-gui-state`](../../crates/ef-arena-gui-state/src/lib.rs) — pure-Rust headless MTG Arena GUI ViewModel and interaction reducer.
- [`ef-arena-bevy-gui`](../../crates/ef-arena-bevy-gui/src/lib.rs) — Bevy `0.20.1` desktop/web GUI shell.
- [`ef-arena-gui-e2e`](../../crates/ef-arena-gui-e2e/src/lib.rs) — real loopback TCP 4-player E2E verification harness connecting rules, TCP transport, redaction auditing, and GUI projection.

Related documentation:

- [MULTIPLAYER_ARENA_GUI_CLONE.md](MULTIPLAYER_ARENA_GUI_CLONE.md)
- [MULTIPLAYER_POD_AUDIO_AND_REPLAY.md](MULTIPLAYER_POD_AUDIO_AND_REPLAY.md)
- [ARENA_UX_AND_RULES_PARITY.md](ARENA_UX_AND_RULES_PARITY.md)
- [BEVY_3D_TABLETOP_RUNTIME.md](BEVY_3D_TABLETOP_RUNTIME.md)

---

## 1. Launch Commands

> **Status Note**: The GUI and dedicated pod CLI flags below define the G52 launch interface for the multiplayer Commander shell. Use the offline verification commands in Section 6 to run the live loopback TCP E2E suite today.

### 1.1 Launch the Desktop GUI (Solo or Menu)

```bash
cargo run --offline -p ef-game-app --features native-window -- \
  --gui \
  --name Stelle
```

### 1.2 Host a Multiplayer Pod (GUI Host + up to 3 Remote Players or Bots)

```bash
cargo run --offline -p ef-game-app --features native-window -- \
  --gui \
  --host-pod 0.0.0.0:7788 \
  --seats 4 \
  --bots 3 \
  --name Stelle
```

### 1.3 Join a Hosted Pod

```bash
cargo run --offline -p ef-game-app --features native-window -- \
  --gui \
  --connect 127.0.0.1:7788 \
  --name March
```

### 1.4 Run a Dedicated Headless Pod Server

```bash
cargo run --offline -p ef-game-app -- \
  --serve-pod 0.0.0.0:7788 \
  --seats 4 \
  --bots 3
```

| Flag | Default | Description |
| --- | --- | --- |
| `--gui` | off | Launch the Bevy `0.20.1` MTG Arena Commander GUI window. |
| `--host-pod <addr:port>` | none | Bind an authoritative `EFNT` TCP pod server inside the GUI host process. |
| `--connect <addr:port>` | none | Connect directly to an existing `EFNT` TCP pod server as a remote seat. |
| `--serve-pod <addr:port>` | none | Run a headless dedicated pod server with zero windowing requirements. |
| `--seats <1..=4>` | `4` | Maximum pod seat capacity. |
| `--bots <0..=3>` | `0` | Number of open seats filled automatically by deterministic AI bots when starting. |
| `--name <display>` | `Trailblazer` | Player display name shown on table plates, lobby cards, and action logs. |

---

## 2. Keyboard & Mouse Shortcuts

| Input | Context | Action |
| --- | --- | --- |
| `Space` | Lobby (Host, ready) | **Start Match** once `>= 2` occupied seats are ready. |
| `Space` | Mulligan Modal | **Keep Hand** when the exact bottom-N selection is satisfied. |
| `Space` | Live Tabletop (Priority, empty stack) | **Pass Priority** in APNAP order. |
| `Space` | Live Tabletop (Priority, non-empty stack) | **Resolve** top item of the LIFO stack. |
| `Space` | Declare Attackers | **Confirm Attackers (N)** or **Skip Attackers**. |
| `Space` | Declare Blockers | **Confirm Blockers (N)** or **No Blocks**. |
| `Esc` | Target Selection Mode | Cancel targeting without spending mana or committing the spell. |
| `Esc` | Card Inspector pinned | Clear the pinned card inspector panel. |
| Right-click | Target Selection Mode | Cancel targeting cleanly. |
| Click / Hover | Any visible card | Preview card frame/oracle text (pin locks inspection until `Esc`). |
| Phase Stop Pill | Stop Bar (`UPK`..`END`) | Toggle automatic stop on that turn step. |

---

## 3. Built-In 100-Card Commander Decks

All four starter decks validate strictly against `ef_mtg_rules::validate_commander_deck` (exact 100 cards, legendary commander eligibility, singleton non-basics, and color-identity subset rules).

| Deck ID (Wire / GUI) | Title | Commander | Colors | Archetype & Keywords |
| --- | --- | --- | --- | --- |
| `astral_express` / `astral-express` | **Astral Express — Trailblaze Skyfleet** | *Himeko, Trailblaze Navigator* (`4/4`, `{2}{W}{U}`) | `WU` (Azorius) | Flyers, vigilance tempo, blink value, and instant-speed interaction. |
| `belobog_citadel` / `belobog-bastion` | **Belobog Citadel — Silvermane Bastion** | *Gepard, Bastion Marshal* (`5/5`, `{2}{W}{R}`) | `WR` (Boros) | First strike, vigilance, defensive walls, and aggressive commander damage pressure. |
| `xianzhou_luofu` / `xianzhou-vanguard` | **Xianzhou Luofu — Cloud Knight Vanguard** | *Jing Yuan, Lightning Vanguard* (`6/6`, `{3}{B}{G}`) | `BG` (Golgari) | Trample, menace, deathtouch threats, and graveyard-backed attrition. |
| `penacony_reverie` / `penacony-velvet` | **Penacony Reverie — Memoryscape Nocturne** | *Black Swan, Dream Archivist* (`4/5`, `{2}{U}{B}`) | `UB` (Dimir) | Flying, lifelink, counter-tempo, and card-advantage control. |

---

## 4. Network Protocol & Redaction Guarantees

- **Wire Framing**: `EFNT` v1 36-byte little-endian header with magic prefix, protocol version, seat ID (`0..=3` or `0xFF`), channel ID, sequence/ack counters, bounded `payload_len`, and FNV-1a 64-bit checksum.
- **Per-Seat Redaction**: Every `RedactedTableSnapshot` is serialized separately per connected socket:
  - `viewer_hand` contains **only** the receiving seat's own hand cards.
  - Opponent seats expose strictly `hand_count` and `library_count` (never card IDs, names, or library ordering).
- **Reconnect Tokens**: Each seat receives a unique secret token on `Welcome`. Disconnecting preserves the seat and game state; reconnecting with the wrong token fails closed with `WireMessage::Error`, while the valid token restores the seat and returns a catch-up snapshot matching the authoritative `replay_digest`.
- **Fail-Closed Framing**: Corrupt magic, bad protocol version, invalid/spoofed seat headers, tampered checksums, and oversized payload declarations increment `rejected_frame_count()` and drop only the offending socket without disrupting the active 4-player match.

---

## 5. Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| Connection refused on `--connect` | Host or `--serve-pod` is not bound on the specified IP/port, or firewall blocks TCP. | Verify host printed the bound address (e.g. `0.0.0.0:7788`), allow TCP port `7788`, and retry with `127.0.0.1:7788` for local testing. |
| `only host seat 0 may start the match` | A non-host seat clicked **Start Match**. | Wait for seat `0` (host crown) to start once all occupied seats toggle **Ready**. |
| `Select exactly N distinct card(s) from your hand to put on the bottom` | Paid London Mulligan requires returning `N` cards before keeping. | Note that the **first** Commander mulligan is free (`bottom 0`); subsequent mulligans require toggling exactly `N` cards before pressing `Space` / **Keep Hand**. |
| `CR 903.8` Commander Tax toast | Untapped mana sources cover the base commander cost but not the `+2` tax per prior Command Zone cast. | Play an additional land or wait until enough mana sources are untapped. |
| `invalid seat or reconnect token` | Reconnect attempted with a stale or mistyped token. | Ensure the client reuses the exact `reconnect_token` delivered in its initial `Welcome` event. |
| Frame rejected with `payload too large` | Snapshot JSON exceeded `max_payload_bytes`. | Use the E2E default `1 MiB` (`DEFAULT_E2E_MAX_PAYLOAD_BYTES`) ceiling on pod servers serving long late-game Commander matches. |

---

## 6. Offline Verification & QA Checklist

Run the full offline verification suite for the loopback TCP E2E harness:

```bash
cargo fmt -p ef-arena-gui-e2e -- --check
cargo clippy --offline -p ef-arena-gui-e2e --all-targets -- -D warnings
cargo test --offline -p ef-arena-gui-e2e
```

### Pre-Release QA Checklist

- [ ] **Mulligan Flow**: Free first Commander mulligan (`bottom 0`), paid London Mulligan (`bottom N`), wrong count rejected with toast, transitions to `LiveTabletop` once all seats keep.
- [ ] **Mana & Commander Tax**: Second land drop rejected (`CR 305.2`), commander death returns to Command Zone (`CR 903.9a`), `+2` recast tax enforced (`CR 903.8`).
- [ ] **Priority & LIFO Stack**: Out-of-turn spell/pass rejected (`CR 117.1`), instants resolve strictly top-to-bottom (LIFO).
- [ ] **Combat & Win Conditions**: Summoning sickness enforced (`CR 302.6`), flying/reach (`CR 702.9`) and menace (`CR 702.111`) validated, multi-opponent combat works, 21 commander damage eliminates and reports victory reason.
- [ ] **Wire Hidden-Info Redaction**: Zero opponent hand `ObjectId`s, unique hidden card names, or library ordering arrays appear in any raw JSON snapshot delivered over TCP.
- [ ] **Disconnect & Reconnect**: Dropping a client notifies surviving peers; wrong reconnect token rejected; valid token delivers catch-up snapshot with matching `replay_digest`.
- [ ] **Adversarial Robustness**: Bad magic, tampered checksum, wrong protocol version, spoofed seat header, and oversized payload declarations rejected cleanly while the 4 legitimate seats finish the game.
- [ ] **AI Bot Fill & Completion**: `1 human + 3 bots` match starts, plays, and concludes through `MatchSummary` and rematch readiness.
- [ ] **Keyboard Shortcuts**: `Space` drives contextual primary action; `Esc` / right-click cancels targeting or clears pinned inspector.
