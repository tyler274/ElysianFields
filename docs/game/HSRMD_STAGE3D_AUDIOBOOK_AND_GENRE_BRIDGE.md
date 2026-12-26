# HSR-MD Stage3D Compiler, Audiobook Cast Export & Inscryption Genre Bridge

This specification documents the G46 architecture uniting three pure-Rust, offline-verifiable, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean bridge crates:

1. **Dual-Format HSR-MD Stage3D Compiler** ([`ef-hsrmd-stage-compiler`](../../crates/ef-hsrmd-stage-compiler/src/lib.rs)) — Deterministic parser and compiler transforming dual-format `HSR-MD` manuscripts (`<!-- @dir ... -->` cues, OmniVoice non-verbal tags, boss phase markers, and frame-narrator attribution) into Stage3D timelines with a fail-closed Chapter-Indexed Spoiler Firewall and `0 ms` instant-skip safety.
2. **`calibre-studio` Audiobook Cast Exporter** ([`ef-audiobook-cast-export`](../../crates/ef-audiobook-cast-export/src/lib.rs)) — Exports `StudioSnapshotV1` JSON manifests with narrator UUID lock, HOYO-MiX boss-phase `StemTrackCue` sheets, FIPS 180-4 SHA-256 checksums, proper-noun pronunciation gap detection, and strict fail-closed `Commercial` / `NonCommercial` voice licensing gates.
3. **Inscryption-Style Genre Transition Bridge** ([`ef-inscryption-genre-bridge`](../../crates/ef-inscryption-genre-bridge/src/lib.rs)) — Seamless 6-node genre state machine uniting Tabletop MTG Duel, Stage3D Acted Play, Roguelike StS Map, PvPvE Betrayal Lobby, Tutorial Coach, and the isolated dormant `ClinicMinigame` entrypoint with preserved cross-genre `RunContext`, atomic state snapshots, transition legality matrix, `0 ms` skip-transition flag, and automatic rollback on interrupted transitions.

Related specifications:

- [INSCRYPTION_META_DESIGN.md](INSCRYPTION_META_DESIGN.md)
- [STAGE3D_VTUBER_BRIDGE.md](STAGE3D_VTUBER_BRIDGE.md)
- [ROGUELIKE_ENDGAME_AND_PVPVE.md](ROGUELIKE_ENDGAME_AND_PVPVE.md)
- [AUDIO_VFX_CHOREOGRAPHY.md](AUDIO_VFX_CHOREOGRAPHY.md)
- [CLAP_CLI_AND_PLAYABLE_SHELL.md](CLAP_CLI_AND_PLAYABLE_SHELL.md)
- [INTERACTIVE_PLAYABLE_BUILD.md](INTERACTIVE_PLAYABLE_BUILD.md)
- [RELEASE_PACKAGING_AND_28K_CATALOG.md](RELEASE_PACKAGING_AND_28K_CATALOG.md)

---

## 1. End-to-End Architecture

```mermaid
flowchart LR
    subgraph G46_1["G46.1: ef-hsrmd-stage-compiler"]
        HSRMD["Dual-Format HSR-MD\n@dir cues, OmniVoice tags,\nboss phase markers"]
        PARSE["Deterministic Parser\n& Frame Narrator Binding"]
        FIREWALL["Chapter-Indexed\nSpoiler Firewall\n(fail-closed Books 1-4B)"]
        COMPILE["Stage3D Timeline Compiler\nCameras, Lighting, VFX,\n0 ms Instant-Skip"]
    end

    subgraph G46_2["G46.2: ef-audiobook-cast-export"]
        SNAP["StudioSnapshotV1 Exporter\nNarrator UUID Lock\n& SHA-256 Digest"]
        LEX["ExportPronunciationLexicon\nProper-Noun Gap Checker"]
        LIC["DistributionProfile Gate\nCommercial Fail-Closed\nvs NonCommercial"]
        STEM["HOYO-MiX StemTrack\nBoss-Phase Cue Sheet"]
    end

    subgraph G46_3["G46.3: ef-inscryption-genre-bridge"]
        ROUTER["GenreRouter\n6x6 Legality Matrix\n& Atomic Snapshots"]
        CTX["Cross-Genre RunContext\n(FNV-1a Sealed Digest)"]
        DUEL["TabletopMtgDuel\n(ef-interactive-duel)"]
        STAGE["Stage3dActedPlay\n(ef-stage3d-theater-player)"]
        ROGUE["RoguelikeStsMap\n(ef-roguelike-run-engine)"]
        PVPVE["PvPvEBetrayalLobby\n(ef-pvpve-betrayal-engine)"]
        TUT["TutorialCoach\n(ef-playable-shell)"]
        CLINIC["ClinicMinigame\n(Dormant / Unmounted)"]
    end

    HSRMD --> PARSE --> FIREWALL --> COMPILE
    COMPILE --> STAGE
    COMPILE --> SNAP
    STEM --> SNAP
    LEX --> SNAP
    LIC --> SNAP
    SNAP --> STAGE

    ROUTER <--> CTX
    ROUTER --> DUEL
    ROUTER --> STAGE
    ROUTER --> ROGUE
    ROUTER --> PVPVE
    ROUTER --> TUT
    ROUTER -. "blocked (0 edges)" .- CLINIC
```

---

## 2. G46.1 — Dual-Format HSR-MD Stage3D Compiler (`ef-hsrmd-stage-compiler`)

[`crates/ef-hsrmd-stage-compiler`](../../crates/ef-hsrmd-stage-compiler/src/lib.rs) bridges [`ef-hsr-story-campaign-complete`](../../crates/ef-hsr-story-campaign-complete/src/lib.rs), [`ef-stage3d-theater-player`](../../crates/ef-stage3d-theater-player/src/lib.rs), [`ef-vfx-timeline`](../../crates/ef-vfx-timeline/src/lib.rs), and [`ef-stage3d-core`](../../crates/ef-stage3d-core/src/lib.rs).

### 2.1 Parsing & Stage3D Compilation Contract

- **Speaker & Direction Extraction:** Deterministically parses speaker turns, inline `<!-- @dir ... -->` direction comments, registered OmniVoice non-verbal tokens (such as `[sigh]`, `[pause]`, `[whisper]`), boss phase transition markers, and overall frame-narrator attribution (`speaker: "narrator"`).
- **Chapter-Indexed Spoiler Firewall (Fail-Closed):** Validates prose, front-matter, and stage captions before compilation. Early volumes (Books `1`–`4B`) must never leak the v4.x late-arc frame-narrator identity; violations halt compilation with a typed `HsrmdCompilerError`. Only v4.x+ / book `>= 5` permits the identity reveal.
- **Timeline Parity & `0 ms` Instant-Skip:** Compiles validated scripts into deterministic Stage3D timeline cues, camera shots, lighting presets, and VFX choreography beats. Under instant-skip mode, blocking duration strictly equals `0 ms` so narrative presentation never stalls interactive play or automated regression suites.

---

## 3. G46.2 — `calibre-studio` Audiobook Cast Exporter (`ef-audiobook-cast-export`)

[`crates/ef-audiobook-cast-export`](../../crates/ef-audiobook-cast-export/src/lib.rs) bridges [`ef-audio-director`](../../crates/ef-audio-director/src/lib.rs), [`ef-audio-playback-bridge`](../../crates/ef-audio-playback-bridge/src/lib.rs), [`ef-voice-cast-bridge`](../../crates/ef-voice-cast-bridge/src/lib.rs), and [`ef-release-packager`](../../crates/ef-release-packager/src/lib.rs).

### 3.1 Core Modules

| Module | Key Public API | Responsibility |
| --- | --- | --- |
| [`error.rs`](../../crates/ef-audiobook-cast-export/src/error.rs) | `AudiobookExportError` | Typed error enum covering schema, narrator lock, licensing, lexicon, and digest failures. |
| [`snapshot.rs`](../../crates/ef-audiobook-cast-export/src/snapshot.rs) | `StudioSnapshotV1`, `SnapshotCastMember`, `SnapshotChapterCue`, `StemTrackCue`, `export_studio_snapshot` | Emits `calibre-studio`-compatible JSON snapshots combining cast manifests, chapter cues, HOYO-MiX boss-phase stem cue sheets, and FIPS 180-4 SHA-256 digests. |
| [`lexicon.rs`](../../crates/ef-audiobook-cast-export/src/lexicon.rs) | `ExportPronunciationLexicon`, `LexiconGap`, `PronunciationGapReport`, `DEFAULT_HSR_PROPER_NOUN_WATCHLIST` | Audits pronunciation entries and detects missing IPA or phonetic respelling tokens across HSR proper nouns. |
| [`licensing.rs`](../../crates/ef-audiobook-cast-export/src/licensing.rs) | `DistributionProfile`, `CANONICAL_NARRATOR_UUID`, `enforce_cast_licensing`, `validate_narrator_lock` | Locks narrator fallback to UUID `00613a3b-6460-4b4c-81df-13b06418310e` (`Aha · Calibre narrator`) and enforces fail-closed `Commercial` gating on `non_commercial_only` cloned voices unless backed by an OmniVoice `design_prompt` and narrator fallback. |
| [`report.rs`](../../crates/ef-audiobook-cast-export/src/report.rs) | `AudiobookCastExportReport`, `run_audiobook_cast_export_showcase`, `run_audiobook_cast_export_showcase_json` | Produces deterministic verification reports and pretty-printed JSON summaries. |

---

## 4. G46.3 — Inscryption-Style Genre Bridge (`ef-inscryption-genre-bridge`)

[`crates/ef-inscryption-genre-bridge`](../../crates/ef-inscryption-genre-bridge/src/lib.rs) bridges [`ef-playable-shell`](../../crates/ef-playable-shell/src/lib.rs), [`ef-roguelike-run-engine`](../../crates/ef-roguelike-run-engine/src/lib.rs), [`ef-pvpve-betrayal-engine`](../../crates/ef-pvpve-betrayal-engine/src/lib.rs), [`ef-stage3d-theater-player`](../../crates/ef-stage3d-theater-player/src/lib.rs), and [`ef-interactive-duel`](../../crates/ef-interactive-duel/src/lib.rs).

### 4.1 Module Layout

| Module | Key Public API | Responsibility |
| --- | --- | --- |
| [`error.rs`](../../crates/ef-inscryption-genre-bridge/src/error.rs) | `GenreBridgeError` | Typed error enum for illegal transitions, dormant entrypoint blocking, interrupted transition rollback, snapshot digest mismatches, context validation, skip-latency violations, and bridged subsystem errors. |
| [`router.rs`](../../crates/ef-inscryption-genre-bridge/src/router.rs) | `GenreNode`, `GenreRouter`, `RunContext`, `GenreSnapshot`, `GenreTransitionReceipt`, `TransitionRule`, `DormantCartridgeStatus`, `DormantIsolationAudit`, `is_transition_legal`, `legal_targets_from`, `transition_matrix` | Implements the 6-node state machine, 6×6 legality matrix, FNV-1a sealed snapshots, `0 ms` instant-skip flag, atomic rollback, and dormant `ClinicMinigame` isolation audit. |
| [`report.rs`](../../crates/ef-inscryption-genre-bridge/src/report.rs) | `InscryptionGenreBridgeReport`, `run_inscryption_genre_bridge_showcase`, `run_inscryption_genre_bridge_showcase_json` | Exercises all 6 genre nodes, transition legality, `0 ms` skip, cross-genre preservation, rollback, snapshot restore, dormant isolation, and all five bridged crate showcases. |
| [`inscryption_genre_bridge_tests.rs`](../../crates/ef-inscryption-genre-bridge/tests/inscryption_genre_bridge_tests.rs) | 18 integration tests | Covers every genre node, all 36 matrix edges, legal/illegal transitions, dormant isolation, context preservation, rollback, snapshot integrity, `0 ms` skip, determinism, and showcase JSON round-trip. |

### 4.2 Genre Nodes & 6×6 Transition Legality Matrix

Every directed edge `(from, to)` is checked by `is_transition_legal(from, to)` before any subsystem state changes:

- **Self-transitions** (`from == to`) are disallowed (`false`) across all 6 nodes.
- **`ClinicMinigame`** is permanently **dormant and unmounted** (`DormantCartridgeStatus::Unmounted`): `0` incoming edges, `0` outgoing edges, rejected as a starting node, rejected during `restore_snapshot` even if re-signed, and verified by `GenreRouter::audit_dormant_clinic_isolation`.
- **16 legal directed edges** connect the 5 live nodes; **20 directed edges** are blocked (`36` total entries in `transition_matrix()`).

| From \ To | `TabletopMtgDuel` | `Stage3dActedPlay` | `RoguelikeStsMap` | `PvPvEBetrayalLobby` | `TutorialCoach` | `ClinicMinigame` |
| --- | :---: | :---: | :---: | :---: | :---: | :---: |
| **`TabletopMtgDuel`** | Blocked | Allowed (280 ms) | Allowed (340 ms) | Allowed (380 ms) | Allowed (250 ms) | **Dormant** |
| **`Stage3dActedPlay`** | Allowed (280 ms) | Blocked | Allowed (400 ms) | Allowed (400 ms) | Allowed (250 ms) | **Dormant** |
| **`RoguelikeStsMap`** | Allowed (340 ms) | Allowed (250 ms) | Blocked | Allowed (360 ms) | Blocked | **Dormant** |
| **`PvPvEBetrayalLobby`** | Allowed (380 ms) | Allowed (250 ms) | Allowed (360 ms) | Blocked | Blocked | **Dormant** |
| **`TutorialCoach`** | Allowed (250 ms) | Allowed (250 ms) | Blocked | Blocked | Blocked | **Dormant** |
| **`ClinicMinigame`** | **Dormant** | **Dormant** | **Dormant** | **Dormant** | **Dormant** | **Dormant** |

### 4.3 Cross-Genre `RunContext`, Instant Skip & Atomic Rollback

1. **Cross-Genre `RunContext`:** Carries `player_id`, `seed`, `max_unlocked_book`, `active_deck_id`, `audio_mode`, `skip_transitions_instant`, `total_transition_latency_ms`, `transition_count`, `cleared_volumes`, `completed_lessons`, `roguelike_ascension`, `roguelike_shards`, `roguelike_nodes_cleared`, `roguelike_boss_cleared`, `last_pvpve_phase`, `last_stage3d_act_id`, `curio_tags`, `save_checksum_fnv1a64`, and `dormant_clinic_status` (`Unmounted`). Sealed deterministically via 64-bit FNV-1a (`RunContext::digest`).
2. **`0 ms` Skip-Transition Flag:** Calling `router.set_skip_transitions(true)` enforces `latency_ms == 0` across every transition, routes `ShellCommand::skip_instant()` through `ef-playable-shell`, and emits `genre.transition.skip_0ms`. When disabled, transitions record the canonical choreography duration from `base_transition_latency_ms`.
3. **Atomic Snapshots & Rollback:** Before activating any destination subsystem, `GenreRouter` captures an FNV-1a sealed `GenreSnapshot` plus clones of the shell and active `InteractiveSession`. If any subsystem fails — or when exercising `GenreRouter::transition_with_fault` — the router atomically restores `active_node`, `context`, `history`, `shell`, and `active_session`, leaves zero partial entries in `history`/`snapshots`, increments `rollback_count`, and returns `GenreBridgeError::TransitionInterrupted { rolled_back: true, .. }`.
4. **Tamper-Evident Snapshot Restore:** `GenreRouter::restore_snapshot` recomputes the FNV-1a digest prior to mutating state (failing closed with `SnapshotDigestMismatch`), rejects any dormant `ClinicMinigame` target, and re-synchronizes `active_session` to the restored node's `PlayMode`.

---

## 5. Dormant `ClinicMinigame` Safety Boundary

Mirroring [INSCRYPTION_META_DESIGN.md](INSCRYPTION_META_DESIGN.md), the Sealed Archive Terminal slot (`GenreNode::ClinicMinigame`) preserves strict architectural separation:

- Zero runtime dependencies on `ef-clinic-*`, `ef-mobile-*`, or clinical persistence crates.
- Zero clinical accounts, tokens, credentials, or patient records enter `RunContext`, `GenreSnapshot`, or `SaveProfileV1`.
- Every graph query, transition call, starting-node check, and snapshot restore fails closed with `GenreBridgeError::DormantEntrypointBlocked`.

---

## 6. Offline Verification Commands

All G46 crates are verified 100% offline with `#![forbid(unsafe_code)]`, zero new external dependencies, and `wasm32-unknown-unknown` compatibility:

```bash
export CARGO_NET_OFFLINE=true

cargo fmt -p ef-hsrmd-stage-compiler -p ef-audiobook-cast-export -p ef-inscryption-genre-bridge -- --check
cargo clippy -p ef-inscryption-genre-bridge --all-targets --offline -- -D warnings
cargo clippy -p ef-inscryption-genre-bridge --target wasm32-unknown-unknown --offline -- -D warnings
cargo test --offline -p ef-inscryption-genre-bridge
```
