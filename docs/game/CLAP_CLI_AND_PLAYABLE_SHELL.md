# Clap 4.6 CLI and Playable Shell

This document summarizes the declarative `clap 4.6` command-line architecture shared by `ef-cli` and `ef-game-app`, alongside the pure-Rust `#![forbid(unsafe_code)]`, `wasm32`-clean [`ef-playable-shell`](../../crates/ef-playable-shell/src/lib.rs) crate.

Related design specifications:

- [ARCHITECTURE.md](ARCHITECTURE.md)
- [PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md](PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md)
- [VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md](VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md)
- [ENDGAME_ROGUELIKE.md](ENDGAME_ROGUELIKE.md)
- [ROGUELIKE_ENDGAME_AND_PVPVE.md](ROGUELIKE_ENDGAME_AND_PVPVE.md)

## 1. Declarative `clap 4.6` CLI Architecture

Both developer binaries migrate from imperative hand-rolled flag loops to declarative `clap 4.6` derive structs (`#[derive(Parser)]`, `#[derive(Subcommand)]`, and `#[derive(ValueEnum)]`):

| Binary | Crate Entrypoint | Role | Key Derive Features |
| --- | --- | --- | --- |
| `ef-cli` | [`crates/ef-engine-mcp/src/cli.rs`](../../crates/ef-engine-mcp/src/cli.rs) | 94-tool developer & CI verification CLI (`ci verify --json`, `cr`, `engine`, `corpus`, `perf`, `scene`, `qa`, etc.) | Global `--json` flag (`global = true`) accepted before or after subcommands, typed `ValueEnum` presets, automatic per-subcommand `--help`, and typo suggestions |
| `ef-game-app` | [`crates/ef-game-app/src/main.rs`](../../crates/ef-game-app/src/main.rs) | Headless vertical-slice runner (`--headless-vertical-slice`, `--render-offscreen`) | Strict flag validation with exit code `2` on invalid input, automatic `-h`/`--help`, deterministic JSON stdout |

Both CLIs preserve backwards compatibility with existing invocation shapes, exit codes, and JSON payloads consumed by CI gates and integration tests.

## 2. Six-Mode Playable Shell Launcher

[`crates/ef-playable-shell/src/launcher.rs`](../../crates/ef-playable-shell/src/launcher.rs) provides `PlayableShell`, a deterministic state-machine launcher uniting all six player-facing modes behind a single `ShellCommand` API without introducing windowing or GPU-backend dependencies:

| Menu Slot | `LaunchModeId` | Integrated Crate | Contract Verified at Launch |
| --- | --- | --- | --- |
| 1 | `StoryCampaign` | `ef-hsr-story-campaign-complete` | 23 volumes (7 main books + 16 novellas), 51 acts, 416 unique planar cards, Spoiler Firewall audit, Commercial narrator fallback gate |
| 2 | `ArenaMatch` | `ef-arena-playable-slice` | Onboarding/tutorial/match/rematch loop, 1,000-token swarm clarity across 5 WCAG profiles, conflict-free ECS schedule |
| 3 | `CommanderPod` | `PlayableShell` pod validator | Strict `4..=6` player seat count and Rule 0 bracket `1..=5` validation with FNV-1a pod digest |
| 4 | `RoguelikeEndgame` | `ef-roguelike-run-engine` | Seeded branching run executed at the profile's unlocked `ef-meta-progression` Ascension tier |
| 5 | `PvpveBetrayal` | `ef-pvpve-betrayal-engine` | 4-player Co-Op + Trashy Raccoon betrayal raid with verified gold/shard economy conservation |
| 6 | `TheaterArchive` | `ef-hsr-story-campaign-complete` | 51-act stage-play replay enforcing Spoiler Firewall (`book_ordinal <= max_unlocked_book`), `0 ms` skip latency, and fail-closed Commercial voice gate |

### Launcher State Machine

```mermaid
stateDiagram-v2
    [*] --> Title
    Title --> ModeSelect : Confirm
    ModeSelect --> ModeSelect : Navigate (Up/Down/Left/Right)
    ModeSelect --> Title : Back
    ModeSelect --> ActiveMode : Confirm / LaunchMode(1..5)
    ModeSelect --> ArchiveReplay : LaunchMode(TheaterArchive)
    ActiveMode --> Paused : OpenPause
    Paused --> ActiveMode : OpenPause / Confirm
    Paused --> ModeSelect : Back
    ActiveMode --> ModeSelect : Back
    ArchiveReplay --> ModeSelect : Back
    ArchiveReplay --> ArchiveReplay : SkipInstant (0 ms)
```

### Per-Frame Streaming Upload Budget Gate

`PlayableShell::check_streaming_budget` drives `ef-asset-streaming` (`FrameUploadBudget`, `UploadPriorityQueue`, and conservation checks) against two strict platform caps:

- **`RenderBudgetTier::Desktop`**: `<= 4 MiB/frame` (`DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME`)
- **`RenderBudgetTier::MobileWebGpu`**: `<= 1.5 MiB/frame` (`MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME`)

Burst queues defer excess tiles deterministically to subsequent frames while preserving `uploaded_bytes + remaining_bytes == limit_bytes`.

## 3. `SaveProfileV1` and Atomic Backup Recovery

[`crates/ef-playable-shell/src/save_profile.rs`](../../crates/ef-playable-shell/src/save_profile.rs) defines the versioned, checksummed player save format shared across all six launcher modes:

- **Schema & Size Caps**: `SAVE_PROFILE_SCHEMA_V1 = 1` and `MAX_SAVE_PAYLOAD_BYTES = 64 KiB`.
- **Integrity Checksum**: Deterministic 64-bit FNV-1a digest (`checksum_fnv1a64`) computed over the canonical JSON encoding with `checksum_fnv1a64` normalized to `0`.
- **Persisted State**: Player ID, 23-volume `campaign_clear_bitset` (`CAMPAIGN_CLEAR_VALID_MASK`), unlocked decks and cosmetics, tutorial onboarding progress, preferred 5-profile WCAG `ColorVisionPreference`, audio/subtitle preferences (volume `0..=100`, subtitle scale `75..=200`), `AudioDistributionMode` (`Commercial` default / `NonCommercial`), monotonic `revision`, and optional embedded `ef-meta-progression` v2 `SaveEnvelope`.
- **Fail-Closed Validation**: Decoding rejects oversized payloads (`SavePayloadTooLarge`), malformed JSON (`SaveSerialization`), mismatched schema versions (`SaveSchemaMismatch`), corrupted checksums (`SaveChecksumMismatch`), out-of-range fields (`InvalidSaveField`), and tampered embedded meta-progression envelopes (`MetaProgression`).
- **Two-Slot Atomic Recovery (`SaveSlotStore`)**:
  1. `save_atomic` bumps `revision`, validates, reseals, encodes, and re-verifies the new bytes before touching either slot.
  2. Only a verified previous primary slot is promoted into `backup_bytes` so corrupt bytes never overwrite the last-good backup.
  3. `load_with_recovery` validates `primary_bytes` first; if validation fails, it validates `backup_bytes`, atomically repairs `primary_bytes`, and returns `SaveRecoveryStatus::RecoveredFromBackup` with `primary_repaired = true`.
  4. If both slots fail verification, the store fails closed with `ShellError::SaveUnrecoverable`.

## 4. Unified Cross-Platform Input and Accessibility Routing

[`crates/ef-playable-shell/src/input_routing.rs`](../../crates/ef-playable-shell/src/input_routing.rs) normalizes four device families into one canonical `ShellCommand` enum (`Confirm`, `Back`, `SkipInstant { latency_ms }`, `ToggleClarity`, `CycleColorVision`, `OpenPause`, `LaunchMode(LaunchModeId)`, and `Navigate(NavDirection)`):

| Input Device | Raw Event Variant | Examples |
| --- | --- | --- |
| Keyboard | `RawInputEvent::Keyboard(RawKey)` | `Enter`/`Space` confirm, `Escape` back, `S` instant skip (`0 ms`), `Tab`/`V` clarity toggle, `C` color-vision cycle, `P`/`F1` pause, arrows navigate, `1`–`6` direct mode launch |
| Gamepad | `RawInputEvent::Gamepad(RawGamepadButton)` | `South` confirm, `East` back, `West` instant skip (`0 ms`), `North` clarity toggle, `Select` color-vision cycle, `Start` pause, D-pad navigate |
| Touch | `RawInputEvent::Touch(TouchGesture)` | Tap confirm, edge swipe back, double tap instant skip (`0 ms`), two-finger tap clarity, pinch color-vision cycle, long press pause, swipe navigate |
| Assist / WCAG | `RawInputEvent::Assist(AssistAction)` | Single-switch confirm/back, dedicated instant skip (`0 ms`), high-contrast cycle, flat tactical toggle, pause menu, step focus, jump to mode |

Two built-in audits guard accessibility invariants:

- **Keyboard-Only Parity (`audit_keyboard_only_parity`)**: Verifies every canonical command family, all 4 navigation directions, and all 6 launcher modes are reachable exclusively via keyboard bindings.
- **Instant `0 ms` Skip Guarantee (`audit_instant_skip_guarantee`)**: Verifies all 4 device families can trigger `ShellCommand::SkipInstant { latency_ms: 0 }`. `RemapBindings` rejects any attempt to remap a skip binding with non-zero `latency_ms` (`ShellError::SkipLatencyViolation`).

## 5. Verification

Run offline verification for `ef-playable-shell`:

```sh
CARGO_NET_OFFLINE=true cargo fmt -p ef-playable-shell -- --check
CARGO_NET_OFFLINE=true cargo clippy -p ef-playable-shell --all-targets --offline -- -D warnings
CARGO_NET_OFFLINE=true cargo clippy -p ef-playable-shell --target wasm32-unknown-unknown --offline -- -D warnings
CARGO_NET_OFFLINE=true cargo test -p ef-playable-shell --offline
```
