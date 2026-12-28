# Multiplayer Pod Server, Spatial Audio Director, and Replay Theater Format

Architecture guide, module map, wire container layout, determinism guarantees, and offline verification contract uniting the G42 multiplayer pod, spatial audio, and replay theater stack:

- **Authoritative 4–6p Commander Pod Server** ([`ef-multiplayer-pod-server`](../../crates/ef-multiplayer-pod-server/src/lib.rs)) — seat join/ready lifecycle, Rule-0 bracket locking, chess-clock/priority timers, reconnect grace windows with token-verified catch-up, deterministic action sequencing, timeout auto-pass, multi-pod directory hosting with FNV-1a audit digests, and strict hidden-info redaction across seats and spectators.
- **3D Spatial Audio Director** ([`ef-spatial-audio-director`](../../crates/ef-spatial-audio-director/src/lib.rs)) — deterministic 3D VBAP/ITD-inspired stereo and surround panning, inverse-distance attenuation with safe clamping, Doppler-free Stage3D stability, multi-bus HOYO-MiX boss-phase stem mixing, voice ducking envelopes, peak limiting with zero clipping or NaN, and Commercial-profile fail-closed narrator fallback.
- **Versioned Replay Theater Format** ([`ef-replay-theater-format`](../../crates/ef-replay-theater-format/src/lib.rs)) — self-verifying `ReplayArchiveV1` binary/JSON container with periodic keyframes, FNV-1a integrity checks, forward/backward schema version validation, `O(log K)` deterministic keyframe seek/scrub parity, view-scoped hidden-info redaction (`BroadcastSpectator`, `Seat(u8)`, `PostGameJudge`), timestamped cast/director commentary markers, and highlight reel export.

Related specifications:

- [ARCHITECTURE.md](ARCHITECTURE.md)
- [STAGE3D_VTUBER_BRIDGE.md](STAGE3D_VTUBER_BRIDGE.md)
- [AUDIO_VFX_CHOREOGRAPHY.md](AUDIO_VFX_CHOREOGRAPHY.md)
- [ASSET_AND_AUDIO_PIPELINE.md](ASSET_AND_AUDIO_PIPELINE.md)
- [TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md](TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md)
- [ARENA_UX_AND_RULES_PARITY.md](ARENA_UX_AND_RULES_PARITY.md)

---

## 1. End-to-End G42 Architecture

All three G42 crates enforce `#![forbid(unsafe_code)]`, compile cleanly to `wasm32-unknown-unknown`, add zero new external dependencies, avoid wall-clock nondeterminism inside hashes/digests, and run 100% offline.

```mermaid
flowchart LR
    subgraph POD["ef-multiplayer-pod-server (G42.1)"]
        P_ERR["error.rs\n(PodServerError)"]
        P_CLK["clock.rs\n(Chess Clock &\nPriority Timers)"]
        P_POD["pod.rs\n(4-6p State Machine,\nReconnect & Redaction)"]
        P_HOST["host.rs\n(Multi-Pod Directory\n& FNV-1a Audit Digest)"]
        P_REP["report.rs\n(Showcase Runner\n& JSON Export)"]
    end

    subgraph AUDIO["ef-spatial-audio-director (G42.2)"]
        A_ERR["error.rs\n(SpatialAudioError)"]
        A_PAN["pan.rs\n(3D VBAP/ITD Pan,\nAttenuation & Clamps)"]
        A_MIX["mixer.rs\n(Multi-Bus Mixer,\nDucking & Peak Limiter)"]
        A_REP["report.rs\n(Showcase Runner\n& JSON Export)"]
    end

    subgraph REPLAY["ef-replay-theater-format (G42.3)"]
        R_ERR["error.rs\n(ReplayTheaterError)"]
        R_FMT["format.rs\n(ReplayArchiveV1,\nKeyframes & FNV-1a)"]
        R_SCR["scrub.rs\n(O(log K) Seek/Scrub\n& Parity Verifier)"]
        R_RED["redaction.rs\n(Spectator / Seat /\nPostGameJudge Scopes)"]
        R_COM["commentary.rs\n(Markers & Highlight\nReel Synthesis)"]
        R_REP["report.rs\n(Showcase Runner\n& JSON Export)"]
    end

    subgraph UP_POD["Networking & Rules Bridges"]
        NET["ef-net-transport"]
        SYNC["ef-net-session-sync"]
        LOBBY["ef-commander-lobby"]
        POL["ef-mtg-politics"]
        DUEL["ef-interactive-duel"]
    end

    subgraph UP_AUDIO["Audio & Stage3D Bridges"]
        ADIR["ef-audio-director"]
        APB["ef-audio-playback-bridge"]
        VCB["ef-voice-cast-bridge"]
        S3D["ef-stage3d-core"]
    end

    subgraph UP_REPLAY["Theater, Broadcast & Corpus Bridges"]
        TPL["ef-stage3d-theater-player"]
        BUI["ef-spectator-broadcast-ui"]
        CORP["ef-mtg-corpus"]
    end

    P_CLK --> P_POD
    P_POD --> P_HOST
    P_ERR --> P_POD
    P_HOST --> P_REP
    NET --> P_POD
    SYNC --> P_POD
    LOBBY --> P_POD
    POL --> P_POD
    DUEL --> P_POD

    A_PAN --> A_MIX
    A_ERR --> A_MIX
    A_MIX --> A_REP
    ADIR --> A_MIX
    APB --> A_MIX
    VCB --> A_MIX
    S3D --> A_PAN

    R_FMT --> R_SCR
    R_FMT --> R_RED
    R_COM --> R_FMT
    R_ERR --> R_FMT
    R_SCR --> R_REP
    R_RED --> R_REP
    R_COM --> R_REP
    TPL --> R_SCR
    TPL --> R_FMT
    BUI --> R_COM
    BUI --> R_RED
    BUI --> R_FMT
    NET --> R_FMT
    CORP --> R_FMT
```

---

## 2. Authoritative 4–6p Commander Pod Server (`ef-multiplayer-pod-server`)

Module layout:

- [`src/lib.rs`](../../crates/ef-multiplayer-pod-server/src/lib.rs) — crate entry point and re-exports.
- [`src/error.rs`](../../crates/ef-multiplayer-pod-server/src/error.rs) — typed `PodServerError` covering seat, token, Rule-0 bracket, clock timeout, and redaction failures.
- [`src/clock.rs`](../../crates/ef-multiplayer-pod-server/src/clock.rs) — deterministic chess-clock and priority/turn timer with pause, increment, and overtime elimination tracking.
- [`src/pod.rs`](../../crates/ef-multiplayer-pod-server/src/pod.rs) — authoritative 4–6 player Commander pod state machine supporting seat join/ready, Rule-0 bracket lock, reconnect grace windows with token-verified catch-up, deterministic action sequencing, timeout auto-pass, and strict hidden-info redaction for opponents and spectators.
- [`src/host.rs`](../../crates/ef-multiplayer-pod-server/src/host.rs) — multi-pod directory host computing deterministic FNV-1a audit digests across hosted pods.
- [`src/report.rs`](../../crates/ef-multiplayer-pod-server/src/report.rs) — offline showcase runner and JSON export.

Bridged workspace crates:

- [`ef-net-transport`](../../crates/ef-net-transport/src/lib.rs) — framed packet codec, seat validation (`0..4` or `SERVER_SEAT_ID`), and fault injection.
- [`ef-net-session-sync`](../../crates/ef-net-session-sync/src/lib.rs) — session synchronization envelopes and reconnect catch-up semantics.
- [`ef-commander-lobby`](../../crates/ef-commander-lobby/src/lib.rs) — lobby bracket policies and delayed spectator snapshot structures.
- [`ef-mtg-politics`](../../crates/ef-mtg-politics/src/lib.rs) — multiplayer political trackers (Monarch, Initiative, Goad).
- [`ef-interactive-duel`](../../crates/ef-interactive-duel/src/lib.rs) — interactive duel state transitions.

Core invariants:

1. **Zero hidden-info leakage** across seats and public spectators (hands, library orders, and face-down exiles remain redacted).
2. **Fail-closed reconnect tokens**: invalid or expired tokens are rejected rather than granting state catch-up.
3. **Deterministic timers**: integer millisecond/tick accounting avoids host clock drift and ensures reproducible timeout auto-pass and elimination behavior.

---

## 3. 3D Spatial Audio Director (`ef-spatial-audio-director`)

Module layout:

- [`src/lib.rs`](../../crates/ef-spatial-audio-director/src/lib.rs) — crate entry point and re-exports.
- [`src/error.rs`](../../crates/ef-spatial-audio-director/src/error.rs) — typed `SpatialAudioError` covering invalid coordinates, bus overflow, and license-gate failures.
- [`src/pan.rs`](../../crates/ef-spatial-audio-director/src/pan.rs) — deterministic 3D VBAP/ITD-inspired stereo and surround panning, listener orientation transform, safely clamped inverse-distance attenuation, Doppler-free Stage3D stability, and zero-NaN guarantees.
- [`src/mixer.rs`](../../crates/ef-spatial-audio-director/src/mixer.rs) — multi-bus spatial mixer uniting HOYO-MiX boss-phase stems, Stage3D actor coordinates, voice ducking envelopes, Commercial-profile fail-closed narrator fallback, and a peak limiter ensuring zero clipping.
- [`src/report.rs`](../../crates/ef-spatial-audio-director/src/report.rs) — offline showcase runner and JSON export.

Bridged workspace crates:

- [`ef-audio-director`](../../crates/ef-audio-director/src/lib.rs) — adaptive music state machine, boss-phase stem transitions, and ducking constants.
- [`ef-audio-playback-bridge`](../../crates/ef-audio-playback-bridge/src/lib.rs) — playback bridge bus contracts.
- [`ef-voice-cast-bridge`](../../crates/ef-voice-cast-bridge/src/lib.rs) — offline voice manifest, licensing profile gating, and canonical fallback resolution.
- [`ef-stage3d-core`](../../crates/ef-stage3d-core/src/lib.rs) — Stage3D zones, coordinates, and distribution profiles.

Core invariants:

1. **Symmetry & monotonicity**: left/right/center/surround gains preserve spatial symmetry and attenuate monotonically with distance without division-by-zero or NaN.
2. **Commercial fail-closed gate**: non-commercial cloned voices cannot leak into Commercial profile renders; they fail closed or fall back strictly to the canonical narrator ID.
3. **Peak safety**: output buses pass through a deterministic limiter guaranteeing no clipping across simultaneous boss-phase transitions and dialogue cues.

---

## 4. Versioned Replay Theater Format (`ef-replay-theater-format`)

Module layout:

- [`src/lib.rs`](../../crates/ef-replay-theater-format/src/lib.rs) — crate entry point and re-exports.
- [`src/error.rs`](../../crates/ef-replay-theater-format/src/error.rs) — typed `ReplayTheaterError` covering magic, schema version bounds, truncation, payload length, reserved bytes, FNV-1a digest mismatch, header/body mismatch, monotonicity, keyframe drift, seek bounds, commentary validation, and hidden-info leaks.
- [`src/format.rs`](../../crates/ef-replay-theater-format/src/format.rs) — `ReplayArchiveV1`, `ReplayHeader`, `ReplayState`, `ReplayDelta`, `ReplayKeyframe`, `ReplayArchiveBuilder`, binary/JSON encode & decode, and structural validator.
- [`src/scrub.rs`](../../crates/ef-replay-theater-format/src/scrub.rs) — `ReplayScrubber`, `SeekResult`, `SeekParitySummary`, `full_replay_to_tick`, and `verify_all_ticks_seek_parity`.
- [`src/redaction.rs`](../../crates/ef-replay-theater-format/src/redaction.rs) — `ReplayViewScope`, `RedactedSeatState`, `RedactedReplayFrame`, `redact_state`, `verify_no_hidden_leak`, and broadcast frame bridging.
- [`src/commentary.rs`](../../crates/ef-replay-theater-format/src/commentary.rs) — `CommentaryRole`, `CommentaryMarker`, `CommentaryTrack`, and highlight reel conversion to `BroadcastClipReel`.
- [`src/report.rs`](../../crates/ef-replay-theater-format/src/report.rs) — `ReplayTheaterReport`, `run_replay_theater_showcase`, and `run_replay_theater_showcase_json`.
- [`tests/replay_theater_tests.rs`](../../crates/ef-replay-theater-format/tests/replay_theater_tests.rs) — 20 integration tests verifying binary/JSON round-trip, corruption, schema versioning, keyframe parity, redaction, commentary, 6p Emperor support, playback speed scaling, and showcase determinism.

Bridged workspace crates:

- [`ef-stage3d-theater-player`](../../crates/ef-stage3d-theater-player/src/lib.rs) — `CameraShotKind`, `PlaybackSpeedMode`, `FNV1A_OFFSET_BASIS`, and `FNV1A_PRIME`.
- [`ef-spectator-broadcast-ui`](../../crates/ef-spectator-broadcast-ui/src/lib.rs) — `MomentKind`, `ClipBookmark`, `BroadcastClipReel`, `BroadcastFrame`, `SpectatorOverlayMode`, `WinProbInput`, `compute_win_probability_bps`, and `TOTAL_WIN_PROB_BPS`.
- [`ef-net-transport`](../../crates/ef-net-transport/src/lib.rs) — `POD_SEAT_COUNT`, `SERVER_SEAT_ID`, and `validate_seat_id`.
- [`ef-mtg-corpus`](../../crates/ef-mtg-corpus/src/lib.rs) — `MultiplayerFormat`, `DEFAULT_CORPUS_SEED`, and `fnv1a_64`.

### 4.1 Binary Container Layout (`ReplayArchiveV1`)

Every binary archive starts with a fixed 40-byte little-endian `ReplayHeader` followed immediately by the UTF-8 JSON body (`<= 16 MiB`):

| Byte Offset | Size | Field | Validation Rule |
| --- | --- | --- | --- |
| `0..4` | 4 B | `magic` | Must equal `b"EFRP"` |
| `4..6` | 2 B | `schema_version` (`u16`) | Validated against `[MIN_SUPPORTED_SCHEMA_VERSION, MAX_SUPPORTED_SCHEMA_VERSION]` (`[1, 1]`) |
| `6..8` | 2 B | `flags` (`u16`) | Bit 0: `FLAG_HAS_COMMENTARY`; bit 1: `FLAG_REDACTED_EXPORT` |
| `8..16` | 8 B | `seed` (`u64`) | Must match decoded body `seed` |
| `16..20` | 4 B | `keyframe_interval` (`u32`) | Must be `> 0` and match body `keyframe_interval` |
| `20` | 1 B | `seat_count` (`u8`) | Must be in `1..=6` and match body `seats.len()` |
| `21` | 1 B | `format_tag` (`u8`) | Maps `MultiplayerFormat` variants (`1..=6`) |
| `22..24` | 2 B | `reserved` (`u16`) | Must equal `0` in v1 |
| `24..28` | 4 B | `payload_len` (`u32`) | Must equal trailing slice length and `<= 16 MiB` |
| `28..32` | 4 B | `frame_count` (`u32`) | Must match body `deltas.len()` |
| `32..40` | 8 B | `integrity_digest` (`u64`) | FNV-1a 64-bit over header bytes `[0..32]` concatenated with payload bytes |

Decoding fails closed at every stage: header bounds, magic, backward (`SchemaTooOld`) and forward (`SchemaTooNew`) schema version checks, reserved bytes, payload size, exact trailing byte count, FNV-1a integrity digest, header/body field agreement, seat uniqueness and bounds, commentary validity, keyframe ordering, and full deterministic replay digest verification against every embedded keyframe.

### 4.2 Deterministic `O(log K)` Keyframe Seek & Scrub

`ReplayArchiveBuilder` snapshots a `ReplayKeyframe` at frame `0`, every `keyframe_interval` frames, and at the final tail frame. Each keyframe carries its `frame_index`, `tick`, full `ReplayState`, and FNV-1a `state_digest`.

`ReplayScrubber` supports both forward and backward seeking via binary search over the sorted keyframe table:

1. `binary_search_keyframe_by_tick` (or `binary_search_keyframe_by_frame`) locates the greatest keyframe with `kf.tick <= target_tick` in at most `ceil(log2(K + 1))` probes.
2. The scrubber clones that keyframe snapshot (or `initial_state` if no keyframe precedes `target_tick`) and replays only the bounded tail of deltas through `target_tick` (at most `keyframe_interval - 1` deltas).
3. `verify_all_ticks_seek_parity` checks every unique tick in **forward**, **reverse**, and **alternating jump** orders against `full_replay_to_tick`, asserting exact structural equality and identical FNV-1a digests.
4. `scaled_scrub_duration_ms` bridges `PlaybackSpeedMode` (`Normal1x`, `Turbo2x`, `SkipInstant`) from `ef-stage3d-theater-player`.

### 4.3 View-Scoped Hidden-Information Redaction

`redact_state` projects an authoritative `ReplayState` down to one of three explicit scopes:

| View Scope | Public Zones & Counts | Own Hand / Face-Down Exile | Opponents' Hand / Face-Down Exile | Any Library Order |
| --- | --- | --- | --- | --- |
| `BroadcastSpectator` | Visible | Hidden (`None`) | Hidden (`None`) | Hidden (`None`) |
| `Seat(id)` | Visible | Visible (`Some(...)`) | Hidden (`None`) | Hidden (`None`) |
| `PostGameJudge` (`game_concluded == true`) | Visible | Visible | Visible | Visible |
| `PostGameJudge` (`game_concluded == false`) | Rejected (`ForbiddenRedactionLeak`) | Rejected | Rejected | Rejected |

`verify_no_hidden_leak` scans both zone presence and serialized JSON output to confirm zero library-only or opponent-only card names escape the requested scope. `RedactedReplayFrame::to_broadcast_frame` maps cleanly onto `ef-spectator-broadcast-ui`'s `BroadcastFrame` while never forwarding libraries or face-down exile zones into broadcast overlays.

### 4.4 Commentary Markers & Highlight Reels

`CommentaryTrack` maintains a deterministically sorted list of `CommentaryMarker` entries authored by `Caster`, `Director`, `Judge`, `PlayerNote`, or `AutoHighlight`. Each marker validates non-empty text/speaker/ID, `tick_start <= tick_end`, unique IDs, and valid seat indices.

`build_highlight_reel(reel_id, public_only)` converts markers carrying a `MomentKind` into a chronological, non-overlapping `ef-spectator-broadcast-ui::BroadcastClipReel`. When `public_only` is `true`, markers without `spoiler_safe` are excluded so public highlight reels never leak judge-only notes. Overlapping intervals resolve deterministically by retaining the earliest marker.

---

## 5. Offline Verification Contract

All three G42 crates verify 100% offline with `CARGO_NET_OFFLINE=true`:

```bash
export PATH="/home/luluco/.rustup/toolchains/1.99.1-x86_64-unknown-linux-gnu/bin:$PATH"
export CARGO_NET_OFFLINE=true
export CARGO_TARGET_DIR=/home/luluco/code/.ef-worktrees/target-g42

cargo fmt -p ef-multiplayer-pod-server -p ef-spatial-audio-director -p ef-replay-theater-format -- --check
cargo clippy -p ef-multiplayer-pod-server -p ef-spatial-audio-director -p ef-replay-theater-format --all-targets --offline -- -D warnings
cargo clippy -p ef-multiplayer-pod-server -p ef-spatial-audio-director -p ef-replay-theater-format --target wasm32-unknown-unknown --offline -- -D warnings
cargo test --offline -p ef-multiplayer-pod-server -p ef-spatial-audio-director -p ef-replay-theater-format
```

For `ef-replay-theater-format` specifically:

- `cargo fmt -p ef-replay-theater-format -- --check`
- `cargo clippy -p ef-replay-theater-format --all-targets --offline -- -D warnings`
- `cargo clippy -p ef-replay-theater-format --target wasm32-unknown-unknown --offline -- -D warnings`
- `cargo test --offline -p ef-replay-theater-format`
