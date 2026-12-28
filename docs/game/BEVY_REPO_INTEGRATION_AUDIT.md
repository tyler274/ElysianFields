# Elysian Fields — Full-Repo Bevy `0.20.1` Integration Audit

Machine-checked baseline audit of **every** workspace member declared in root [`Cargo.toml`](../../Cargo.toml) at commit `58d4d96`, produced by [`scripts/audit_bevy_integration.py`](../../scripts/audit_bevy_integration.py) and tested by [`scripts/test_audit_bevy_integration.py`](../../scripts/test_audit_bevy_integration.py).

Companion architecture docs: [`BEVY_LIVE_RENDERER_ARCHITECTURE.md`](./BEVY_LIVE_RENDERER_ARCHITECTURE.md) · [`BEVY_3D_TABLETOP_RUNTIME.md`](./BEVY_3D_TABLETOP_RUNTIME.md) · [`SOLARI_020_LIGHTING_AND_PSR.md`](./SOLARI_020_LIGHTING_AND_PSR.md) · [`VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md`](./VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md) · [`DESKTOP_AND_WEB_PLAYTEST_GUIDE.md`](./DESKTOP_AND_WEB_PLAYTEST_GUIDE.md).

---

## 1. Executive Summary (Exact Post-G85 Counts vs Post-G84, Post-G81 & Baseline `58d4d96`)

| Metric | Baseline (`58d4d96`) | Post-G81 (`feat/g81-live-convergence`) | Post-G84 (`feat/g84-wire-all-29`) | Post-G85 (`feat/g85-wire-final-27`) | Notes |
| --- | ---: | ---: | ---: | ---: | --- |
| **Total workspace members** (`Cargo.toml`) | 216 | 221 | 221 | **221** | `0` unlisted dirs under `crates/`, `0` missing member manifests |
| **Tier A — Pure Headless Core** | 126 | 126 | 126 | **126** | `68` `A_wired_core`, `41` `A_standalone_core`, `17` `A_dormant_non_game` |
| **Tier B — Live-Wired Bevy `0.20.1` Plugin** | 1 | 19 | 47 | **74** | **+27 newly live-wired plugin crates** inside `ArenaBevyGuiPlugin` / `build_replicon_authoritative_server_app_with_config` |
| **Tier C — Disconnected / Custom-Wrapper / Stub** | 89 | 76 | 48 | **21** | `10` game crates (`1` host binary shell, `1` unwired platform shell `ef-bevy-web-app`, `8` raw-wgpu/CLI/legacy-web `C_missing_upstream_bevy`) + `11` dormant non-game plugins |
| **Crates with `bevy` dependency (any section)** | 29 | 40 | 65 | **90** | +25 real Bevy `0.20.1` crates since G84 (+61 vs baseline) |
| **Crates with real `impl Plugin for ...`** | 22 | 34 | 59 | **86** | `74` live-wired, `1` web/Android shell (`ef-bevy-web-app`), `11` dormant non-game Curie Clinic / M1 plugins |
| **Strict coverage gate (`--strict`)** | FAIL | FAIL (exit `1`) | FAIL (exit `1`) | **FAIL** (exit `1`) | `21` Tier C crates remain (down from `89` baseline / `76` post-G81 / `48` post-G84) |

> **Post-G85 convergence summary:** Tier B jumped from **47 -> 74** live-wired Bevy `0.20.1` plugin crates (**out of `75` total game plugin crates**; only the browser/Android shell `ef-bevy-web-app` remains unwired on desktop). `C_plugin_unwired` dropped from **28 -> 1**. `C_missing_upstream_bevy` dropped from **35 -> 8** (solely raw `wgpu`/CLI/legacy-web crates: `ef-audiobook-cast-export`, `ef-commander-tcp-net`, `ef-gpu-arena-verifier`, `ef-gpu-cloth-hair-compute`, `ef-gpu-holo-summon-render`, `ef-gpu-offscreen`, `ef-gpu-pathtrace-tabletop`, `ef-wasm-web-client`). Default builds remain ALSA-free, `bevy_render`-free, `bevy_solari`-free, and `wasm32`-clean; audio/render/Solari plugins are gated cleanly behind `audio-live`, `native-window`, and `solari-live`.

### Remaining Root-Cause Findings (Post-G85)

1. **1 unwired game `impl Plugin` crate remains:** `ef-bevy-web-app` (`MobileShellBridgePlugin`, `WebTabletop3dPlugin` — browser `webgl2`/`webgpu` & `android-game-activity` platform shell rather than native desktop).
2. **`8` non-plugin `C_missing_upstream_bevy` crates remain:** CLI/test/raw-`wgpu` crates (`ef-audiobook-cast-export`, `ef-commander-tcp-net`, `ef-gpu-arena-verifier`, `ef-gpu-cloth-hair-compute`, `ef-gpu-holo-summon-render`, `ef-gpu-offscreen`, `ef-gpu-pathtrace-tabletop`, `ef-wasm-web-client`).
3. **Host binary shell `ef-game-app` (`C_host_missing_plugins`)**: Delegates live runtime plugin mounting to `ArenaBevyGuiPlugin` (all 74 Tier B plugins are live inside that graph).

---

## 2. Upstream Bevy `0.20.1` Feature & Crate Adoption Matrix

Scanned directly from `[dependencies]`, `[dev-dependencies]`, `[build-dependencies]`, and `[features]` (`bevy/<feature>` activations) across all **221** member manifests:

| Upstream Crate / Feature | Baseline | Post-G81 | Post-G84 | Post-G85 | Crates | Status |
| --- | ---: | ---: | ---: | ---: | --- | --- |
| `bevy_pbr` | 0 | 7 | 10 | **17** | `ef-arena-board-presets`, `ef-bevy-renderer`, `ef-bevy-table-3d`, `ef-card-summon-3d-fx`, `ef-cosmetics-playmats`, `ef-holo-summon-director`, `ef-neural-render-frontier`, `ef-render-pathtrace`, `ef-render-viewport-plan`, `ef-shader-lab`, `ef-solari-lighting`, `ef-upscaler-framegen-bridge`, `ef-vfx-summon`, `ef-vfx-timeline`, `ef-viewport-wgpu-bridge`, `ef-virtual-geometry`, `ef-vrm-stage` | **Live** |
| `bevy_solari` | 0 | 1 | 2 | **3** | `ef-neural-render-frontier`, `ef-render-pathtrace`, `ef-solari-lighting` | **Live** (`solari-live` / `native-window`) |
| `meshlet` | 0 | 1 | 1 | **1** | `ef-virtual-geometry` | **Live** (`meshlet-live` / `--meshlet`) |
| `bevy_replicon` | 3 | 7 | 11 | **13** | `ef-arena-bevy-gui`, `ef-bevy-rules-ecs`, `ef-commander-dedicated-server`, `ef-game-app`, `ef-multiplayer-pod-server`, `ef-net-commander`, `ef-net-session-sync`, `ef-net-transport`, `ef-replicon-commander-sync`, `ef-replicon-transport`, `ef-spectator-broadcast-ui`, `ef-table-chat-whispers`, `ef-ws-multiplayer-gateway` | **Live** |
| `avian3d` | 2 | 4 | 5 | **5** | `ef-arena-bevy-gui`, `ef-bevy-ecs-tabletop`, `ef-game-app`, `ef-tabletop-3d`, `ef-tabletop-hand-layout` | **Live** |
| `bevy_audio` | 0 | 2 | 6 | **8** | `ef-audio-director`, `ef-audio-playback-bridge`, `ef-card-art-audio-pipeline`, `ef-spatial-audio-director`, `ef-stem-mixer-hud`, `ef-tabletop-audio-haptics`, `ef-voice-cast-bridge`, `ef-voice-emote-director` | **Live** (`audio-live` / ALSA-free defaults) |
| `bevy_feathers` | 0 | 0 | 9 | **16** | `ef-arena-onboarding-quests`, `ef-arena-telemetry-hud`, `ef-arena-ux`, `ef-commander-politics-hud`, `ef-crossplatform-perf-hud`, `ef-draft-sealed-gui-ux`, `ef-library-scry-tutor-ux`, `ef-live-match-spectator-hud`, `ef-replay-match-theater`, `ef-roguelike-bevy-screens`, `ef-sideboard-bo3-ux`, `ef-spectator-broadcast-ui`, `ef-stack-trigger-ux`, `ef-story-campaign-ux`, `ef-table-chat-whispers`, `ef-tabletop-hud-ux` | **Live** |
| `bevy_picking` | 0 | 1 | 8 | **13** | `ef-arena-table-ux`, `ef-arena-telemetry-hud`, `ef-arena-ux`, `ef-bevy-ecs-tabletop`, `ef-commander-politics-hud`, `ef-crossplatform-perf-hud`, `ef-interactive-tutorial-flow`, `ef-library-scry-tutor-ux`, `ef-live-match-spectator-hud`, `ef-sideboard-bo3-ux`, `ef-stack-trigger-ux`, `ef-tabletop-hand-layout`, `ef-targeting-arrow-ux` | **Live** |
| `bevy_gizmos` | 0 | 4 | 6 | **9** | `ef-arena-table-ux`, `ef-card-summon-3d-fx`, `ef-cloth-hair-sim`, `ef-combat-choreography-ux`, `ef-holo-summon-director`, `ef-interactive-tutorial-flow`, `ef-targeting-arrow-ux`, `ef-vfx-summon`, `ef-vrm-stage` | **Live** |
| `bevy_gltf` | 0 | 3 | 3 | **6** | `ef-bevy-renderer`, `ef-bevy-table-3d`, `ef-rig-anim`, `ef-stage3d-theater-player`, `ef-vrm-stage`, `ef-vrm-summon-rig-bridge` | **Live** |
| `bevy_animation` | 0 | 1 | 3 | **8** | `ef-combat-choreography-ux`, `ef-replay-match-theater`, `ef-rig-anim`, `ef-stage3d-theater-player`, `ef-turn-phase-cinema-ux`, `ef-vfx-timeline`, `ef-vrm-stage`, `ef-vrm-summon-rig-bridge` | **Live** |
| `webgl2` | 0 | 1 | 1 | **1** | `ef-bevy-web-app` | **Live** (real WASM bundle built) |
| `webgpu` | 0 | 1 | 1 | **1** | `ef-bevy-web-app` | **Live** (`wasm32` verified) |
| `android-game-activity` | 0 | 1 | 1 | **1** | `ef-bevy-web-app` | Declared (`mobile` feature) |

---

## 3. Tier B — Live-Wired Bevy `0.20.1` Plugin Crates (`74`)

*(Includes the 47 Post-G84 crates plus all 27 newly wired G85 crates below.)*

| Crate | Path | `impl Plugin` | Entrypoint Wiring |
| --- | --- | --- | --- |
| `ef-arena-bevy-gui` | `crates/ef-arena-bevy-gui` | `G77G78UxPlugin`, `ArenaBevyGuiPlugin`, `RepliconEcsBridgePlugin`, `ArenaTabletop3dBridgePlugin`, `DesktopVisualQaPlugin` | `ef-game-app/src/main.rs` -> `run_native_arena_gui_with_options` / `run_native_arena_gui_visual_qa_with_options` |
| `ef-arena-board-presets` | `crates/ef-arena-board-presets` | `BoardPresetsBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (guards duplicate `Camera3d` spawn) |
| `ef-arena-onboarding-quests` | `crates/ef-arena-onboarding-quests` | `OnboardingQuestsBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`OnboardingUiRoot` hidden in `PostStartup`) |
| `ef-arena-playable-slice` | `crates/ef-arena-playable-slice` | `ArenaPlayableSliceBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`PlayableSliceHudRoot` hidden in `PostStartup`) *(G85)* |
| `ef-arena-table-ux` | `crates/ef-arena-table-ux` | `ArenaTableUxBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`native-window`) *(G85)* |
| `ef-arena-telemetry-hud` | `crates/ef-arena-telemetry-hud` | `ArenaTelemetryHudBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`TelemetryHudRoot` hidden in `PostStartup`) *(G85)* |
| `ef-arena-ux` | `crates/ef-arena-ux` | `ArenaUxBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`ArenaUxHudRoot` / `ArenaUxTooltipNode` hidden in `PostStartup`) *(G85)* |
| `ef-asset-streaming` | `crates/ef-asset-streaming` | `AssetStreamingBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`StatesPlugin` guarded) |
| `ef-audio-director` | `crates/ef-audio-director` | `AudioDirectorBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`audio-live`) |
| `ef-audio-playback-bridge` | `crates/ef-audio-playback-bridge` | `EfAudioPlaybackPlugin`, `EfAudioPlaybackBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`bevy_audio` via `audio-live`) |
| `ef-bevy-ecs-tabletop` | `crates/ef-bevy-ecs-tabletop` | `TabletopEcsPlugin` | Wired via `RepliconEcsBridgePlugin` (`avian3d` + `bevy_picking`) |
| `ef-bevy-renderer` | `crates/ef-bevy-renderer` | `EfRenderer3dPbrPlugin`, `EfRendererPlugin` | Wired via `ArenaTabletop3dBridgePlugin` (`native-window`) |
| `ef-bevy-rules-ecs` | `crates/ef-bevy-rules-ecs` | `MtgRulesEcsPlugin`, `RulesReplicationProtocolPlugin` | Wired in `ArenaBevyGuiPlugin` |
| `ef-bevy-table-3d` | `crates/ef-bevy-table-3d` | `Tabletop3dRuntimePlugin`, `EfTabletop3dScenePlugin` | Wired via `EfRenderer3dPbrPlugin` |
| `ef-card-art-audio-pipeline` | `crates/ef-card-art-audio-pipeline` | `CardArtAudioPipelineBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`audio-live`) *(G85)* |
| `ef-card-summon-3d-fx` | `crates/ef-card-summon-3d-fx` | `CardSummon3dFxBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`native-window`) *(G85)* |
| `ef-cloth-hair-sim` | `crates/ef-cloth-hair-sim` | `ClothHairSimPlugin` | Wired in `ArenaBevyGuiPlugin` (`cloth-gizmos` on `native-window`) |
| `ef-combat-choreography-ux` | `crates/ef-combat-choreography-ux` | `CombatChoreographyBevyPlugin` | Wired in `ArenaBevyGuiPlugin` |
| `ef-commander-dedicated-server` | `crates/ef-commander-dedicated-server` | `DedicatedServerProtocolPlugin`, `DedicatedServerRepliconPlugin` | Wired in `build_replicon_authoritative_server_app_with_config` |
| `ef-commander-politics-hud` | `crates/ef-commander-politics-hud` | `CommanderPoliticsHudBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`PoliticsHudRoot` hidden in `PostStartup`) |
| `ef-cosmetics-playmats` | `crates/ef-cosmetics-playmats` | `CosmeticsPlaymatsBevyPlugin` | Wired in `ArenaBevyGuiPlugin` |
| `ef-crossplatform-perf-hud` | `crates/ef-crossplatform-perf-hud` | `CrossplatformPerfHudBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`PerfHudRoot` hidden in `PostStartup`) *(G85)* |
| `ef-desktop-wasm-runner` | `crates/ef-desktop-wasm-runner` | `DesktopWasmRunnerBevyPlugin` | Wired in `ArenaBevyGuiPlugin` *(G85)* |
| `ef-draft-sealed-gui-ux` | `crates/ef-draft-sealed-gui-ux` | `DraftSealedBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`LimitedUiRoot` hidden in `PostStartup`) |
| `ef-game-shell` | `crates/ef-game-shell` | `ElysianGameShellPlugin` | Wired in `ArenaBevyGuiPlugin` |
| `ef-gpu-ecs-swarms` | `crates/ef-gpu-ecs-swarms` | `EfGpuTokenSwarmPlugin` | Wired in `ArenaBevyGuiPlugin` (`bevy-plugin`) + `SwarmVisualBadge` token count UI |
| `ef-holo-summon-director` | `crates/ef-holo-summon-director` | `HoloSummonDirectorPlugin` | Wired in `ArenaBevyGuiPlugin` (`holo-gizmos` + `holo-pbr` on `native-window`) |
| `ef-interactive-tutorial-flow` | `crates/ef-interactive-tutorial-flow` | `InteractiveTutorialBevyPlugin` | Wired in `ArenaBevyGuiPlugin` *(G85)* |
| `ef-library-scry-tutor-ux` | `crates/ef-library-scry-tutor-ux` | `LibraryScryTutorBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`LibraryModalRoot` hidden in `PostStartup`) |
| `ef-live-match-spectator-hud` | `crates/ef-live-match-spectator-hud` | `SpectatorHudBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`SpectatorHudRoot` hidden in `PostStartup`) |
| `ef-live-window-bridge` | `crates/ef-live-window-bridge` | `LiveWindowBridgePlugin` | Wired in `ArenaBevyGuiPlugin` (`native-window`) |
| `ef-mobile-touch-shell` | `crates/ef-mobile-touch-shell` | `MobileTouchShellBevyPlugin` | Wired in `ArenaBevyGuiPlugin` *(G85)* |
| `ef-multiplayer-pod-server` | `crates/ef-multiplayer-pod-server` | `MultiplayerPodRepliconProtocolPlugin`, `MultiplayerPodRepliconPlugin` | Wired in `build_replicon_authoritative_server_app_with_config` |
| `ef-net-commander` | `crates/ef-net-commander` | `CommanderNetPlugin` | Wired in `build_replicon_authoritative_server_app_with_config` |
| `ef-net-session-sync` | `crates/ef-net-session-sync` | `SessionSyncRepliconProtocolPlugin`, `SessionSyncRepliconPlugin` | Wired in `build_replicon_authoritative_server_app_with_config` |
| `ef-net-transport` | `crates/ef-net-transport` | `NetTransportRepliconBevyPlugin` | Wired in `build_replicon_authoritative_server_app_with_config` *(G85)* |
| `ef-neural-render-frontier` | `crates/ef-neural-render-frontier` | `NeuralRenderFrontierBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`solari-live`) *(G85)* |
| `ef-procedural-card-art` | `crates/ef-procedural-card-art` | `ProceduralCardArtBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`native-window`) *(G85)* |
| `ef-render-pathtrace` | `crates/ef-render-pathtrace` | `RenderPathtraceBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`native-window`) |
| `ef-render-viewport-plan` | `crates/ef-render-viewport-plan` | `RenderViewportPlanBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`native-window`) *(G85)* |
| `ef-replay-match-theater` | `crates/ef-replay-match-theater` | `ReplayMatchTheaterBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`ReplayTheaterRoot` hidden in `PostStartup`) *(G85)* |
| `ef-replicon-commander-sync` | `crates/ef-replicon-commander-sync` | `CommanderRepliconProtocolPlugin`, `CommanderRepliconSyncPlugin` | Wired via `RepliconEcsBridgePlugin` |
| `ef-replicon-transport` | `crates/ef-replicon-transport` | `EfRepliconTcpClientPlugin`, `EfRepliconTcpServerPlugin` | Wired via `RepliconEcsBridgePlugin` |
| `ef-rig-anim` | `crates/ef-rig-anim` | `RigAnimBevyPlugin` | Wired in `ArenaBevyGuiPlugin` *(G85)* |
| `ef-roguelike-bevy-screens` | `crates/ef-roguelike-bevy-screens` | `RoguelikeScreensBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`RoguelikeUiRoot` hidden in `PostStartup`) |
| `ef-roguelike-ui` | `crates/ef-roguelike-ui` | `RoguelikeUiPlugin` | Wired in `ArenaBevyGuiPlugin` |
| `ef-scene-studio` | `crates/ef-scene-studio` | `SceneStudioPlugin` | Wired in `ArenaBevyGuiPlugin` |
| `ef-shader-lab` | `crates/ef-shader-lab` | `ShaderLabBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`native-window`) *(G85)* |
| `ef-sideboard-bo3-ux` | `crates/ef-sideboard-bo3-ux` | `SideboardBo3BevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`SideboardHudRoot` hidden in `PostStartup`) |
| `ef-solari-lighting` | `crates/ef-solari-lighting` | `EfSolariLivePlugin` | Wired in `ArenaBevyGuiPlugin` / `--solari` (`solari-live`) |
| `ef-spatial-audio-director` | `crates/ef-spatial-audio-director` | `SpatialAudioDirectorBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`audio-live`) |
| `ef-spectator-broadcast-ui` | `crates/ef-spectator-broadcast-ui` | `SpectatorBroadcastBevyPlugin` | Wired in `build_replicon_authoritative_server_app_with_config` *(G85)* |
| `ef-stack-trigger-ux` | `crates/ef-stack-trigger-ux` | `StackTriggerHudBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`StackTowerRoot` hidden in `PostStartup`) |
| `ef-stage3d-theater-player` | `crates/ef-stage3d-theater-player` | `Stage3dTheaterBevyPlugin` | Wired in `ArenaBevyGuiPlugin` *(G85)* |
| `ef-stem-mixer-hud` | `crates/ef-stem-mixer-hud` | `EfStemMixerBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`bevy_audio` via `audio-live`) |
| `ef-story-campaign-ux` | `crates/ef-story-campaign-ux` | `StoryCampaignBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`StoryCampaignUiRoot` hidden in `PostStartup`) |
| `ef-table-chat-whispers` | `crates/ef-table-chat-whispers` | `TableChatWhispersBevyPlugin` | Wired in `build_replicon_authoritative_server_app_with_config` *(G85)* |
| `ef-tabletop-3d` | `crates/ef-tabletop-3d` | `Tabletop3dPlugin` | Wired in `ArenaBevyGuiPlugin` (`avian3d`) |
| `ef-tabletop-audio-haptics` | `crates/ef-tabletop-audio-haptics` | `TabletopAudioHapticsBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`audio-live`) |
| `ef-tabletop-hand-layout` | `crates/ef-tabletop-hand-layout` | `TabletopHandLayoutBevyPlugin` | Wired in `ArenaBevyGuiPlugin` |
| `ef-tabletop-hud-ux` | `crates/ef-tabletop-hud-ux` | `TabletopHudUxBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`TabletopHudRoot` hidden in `PostStartup`) *(G85)* |
| `ef-tabletop-shortcuts-a11y` | `crates/ef-tabletop-shortcuts-a11y` | `TabletopShortcutsA11yBevyPlugin` | Wired in `ArenaBevyGuiPlugin` *(G85)* |
| `ef-targeting-arrow-ux` | `crates/ef-targeting-arrow-ux` | `TargetingArrowBevyPlugin` | Wired in `ArenaBevyGuiPlugin` |
| `ef-turn-phase-cinema-ux` | `crates/ef-turn-phase-cinema-ux` | `TurnPhaseCinemaBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`CinemaBannerUiNode` spawns `Display::None`) |
| `ef-upscaler-framegen-bridge` | `crates/ef-upscaler-framegen-bridge` | `UpscalerFramegenBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`native-window`) *(G85)* |
| `ef-vfx-summon` | `crates/ef-vfx-summon` | `SummonVfxPlugin` | Wired in `ArenaBevyGuiPlugin` (`vfx-gizmos` + `vfx-pbr` on `native-window`) |
| `ef-vfx-timeline` | `crates/ef-vfx-timeline` | `VfxTimelineBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`native-window`) *(G85)* |
| `ef-viewport-wgpu-bridge` | `crates/ef-viewport-wgpu-bridge` | `ViewportWgpuBridgeBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`native-window`) *(G85)* |
| `ef-virtual-geometry` | `crates/ef-virtual-geometry` | `EfVirtualGeometryMeshletPlugin` | Wired in `ArenaBevyGuiPlugin` / `--meshlet` (`meshlet-live`) |
| `ef-voice-cast-bridge` | `crates/ef-voice-cast-bridge` | `VoiceCastBridgeBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`audio-live`) *(G85)* |
| `ef-voice-emote-director` | `crates/ef-voice-emote-director` | `VoiceEmoteDirectorBevyPlugin` | Wired in `ArenaBevyGuiPlugin` (`audio-live`) |
| `ef-vrm-stage` | `crates/ef-vrm-stage` | `StageTheaterPlugin`, `StageAnimationPlugin` | Wired in `ArenaBevyGuiPlugin` (`vrm-animation` on `native-window`) |
| `ef-vrm-summon-rig-bridge` | `crates/ef-vrm-summon-rig-bridge` | `VrmSummonRigBevyPlugin` | Wired in `ArenaBevyGuiPlugin` *(G85)* |
| `ef-ws-multiplayer-gateway` | `crates/ef-ws-multiplayer-gateway` | `WsGatewayRepliconPlugin` | Wired in `build_replicon_authoritative_server_app_with_config` |

**Post-G85 check sum:** `126 (Tier A) + 74 (Tier B) + 10 (Tier C game) + 11 (Tier C dormant non-game) = 221`.

> *Sections 4–6 below retain the baseline `58d4d96` remediation roadmap for historical comparison while G82 continues converting the remaining Tier C crates.*

---

## 4. Prioritized Remediation Table — All `78` Tier C Game Crates

Every disconnected, unwired, or custom-wrapper game crate is listed below, ordered by architectural impact (`P0` → `P3`). Sub-status legend:

- `C_host_missing_plugins` (`1`): Host binary shell launching only `ArenaBevyGuiPlugin`.
- `C_plugin_unwired` (`10`): Real runtime `bevy` dep + real `impl Plugin`, **not** mounted inside the live `ef-game-app` / `ef-arena-bevy-gui` `App`.
- `C_missing_upstream_bevy` (`67`): Game subsystem crate missing its required upstream Bevy `0.20.1` feature/dependency and/or live `Plugin`.

### P0 — Live Host App, 3D PBR, Solari Lighting, Meshlet & GPU Render (`23` crates)

| Crate | Sub-Status | Domain | `impl Plugin` | Tracked Upstream Deps | Exact Bevy `0.20.1` Remediation Target |
| --- | --- | --- | --- | --- | --- |
| `ef-game-app` | `C_host_missing_plugins` | `bevy_live_app` | *(none)* | `accesskit`, `avian3d`, `bevy_core_pipeline`, `bevy_render`, `bevy_replicon`, `bevy_state`, `bevy_ui`, `bevy_ui_render`, `bevy_window`, `bevy_winit` | Mount 3D PBR, Solari, Meshlet, Avian3D, `bevy_replicon`, `bevy_audio`, and `bevy_feathers` plugins inside `main.rs` live `App` |
| `ef-solari-lighting` | `C_missing_upstream_bevy` | `rendering_3d` | *(none)* | `bevy_light` | `bevy/bevy_solari` + `bevy/bevy_pbr` (`SolariPlugins`, `SolariLighting`, `RaytracingMesh3d`) |
| `ef-virtual-geometry` | `C_missing_upstream_bevy` | `rendering_3d` | *(none)* | *(none)* | `bevy/meshlet` + `bevy/bevy_pbr` (`MeshletPlugin`, `MeshletMesh3d`) |
| `ef-bevy-renderer` | `C_plugin_unwired` | `rendering_3d` | `EfRendererPlugin` | `bevy_core_pipeline`, `bevy_light`, `bevy_render`, `bevy_state` | `bevy/bevy_pbr` + `bevy/bevy_gizmos` + `bevy/bevy_picking` + `bevy/bevy_gltf` |
| `ef-bevy-table-3d` | `C_plugin_unwired` | `rendering_3d` | `Tabletop3dRuntimePlugin` | `bevy_state` | `bevy/bevy_pbr` + `bevy/bevy_gizmos` + `bevy/bevy_picking` (`Camera3d`, `Mesh3d`, `StandardMaterial`) |
| `ef-tabletop-3d` | `C_plugin_unwired` | `rendering_3d` | `Tabletop3dPlugin` | `avian3d`, `bevy_state` | `avian3d 0.8.0` + `bevy/bevy_pbr` + `bevy/bevy_picking` (wire `Tabletop3dPlugin` into live `App`) |
| `ef-scene-studio` | `C_plugin_unwired` | `rendering_3d` | `SceneStudioPlugin` | `bevy_state` | `bevy/bevy_pbr` + `bevy/bevy_gizmos` + `bevy/bevy_picking` + `bevy/bevy_feathers` (wire `SceneStudioPlugin`) |
| `ef-arena-board-presets` | `C_missing_upstream_bevy` | `rendering_3d` | *(none)* | *(none)* | `bevy/bevy_pbr` + `Camera3d` presets (wire camera rigs to live 3D arena) |
| `ef-asset-streaming` | `C_missing_upstream_bevy` | `rendering_3d` | *(none)* | *(none)* | `bevy/bevy_asset` + `bevy/meshlet` streaming `AssetLoader` / `IoTaskPool` bridge |
| `ef-cosmetics-playmats` | `C_missing_upstream_bevy` | `rendering_3d` | *(none)* | *(none)* | `bevy/bevy_pbr` (3D `StandardMaterial` playmats, metallic sleeves & animated pet meshes) |
| `ef-neural-render-frontier` | `C_missing_upstream_bevy` | `rendering_3d` | *(none)* | *(none)* | `bevy/bevy_solari` + `bevy/bevy_pbr` custom `RenderApp` post-process node |
| `ef-procedural-card-art` | `C_missing_upstream_bevy` | `rendering_3d` | *(none)* | *(none)* | `bevy/bevy_render` / `bevy/bevy_asset` procedural `Image`/`Material` generator (currently SVG strings only) |
| `ef-render-pathtrace` | `C_missing_upstream_bevy` | `rendering_3d` | *(none)* | *(none)* | `bevy/bevy_solari` + `bevy/bevy_pbr` (replace text-only Solari tier enum with live Solari capability bridge) |
| `ef-render-viewport-plan` | `C_missing_upstream_bevy` | `rendering_3d` | *(none)* | *(none)* | `bevy/bevy_render` + `bevy/bevy_pbr` (drive `Camera3d`/`RenderTarget` budgets inside Bevy `RenderApp`) |
| `ef-upscaler-framegen-bridge` | `C_missing_upstream_bevy` | `rendering_3d` | *(none)* | *(none)* | `bevy/bevy_render` + `bevy/bevy_pbr` DLSS/FSR/XeSS temporal upscaling hook |
| `ef-gpu-arena-verifier` | `C_missing_upstream_bevy` | `shader_gpu` | *(none)* | *(none)* | `bevy/bevy_render` allocator/profiling diagnostics bridge |
| `ef-gpu-cloth-hair-compute` | `C_missing_upstream_bevy` | `shader_gpu` | *(none)* | `wgpu` | `bevy/bevy_render` compute node + `bevy/bevy_pbr` material hook (currently raw `wgpu 30.0.2`) |
| `ef-gpu-ecs-swarms` | `C_missing_upstream_bevy` | `shader_gpu` | *(none)* | *(none)* | `bevy/bevy_render` instanced `Extract`/`RenderPlugin` for 1,000+ tokens |
| `ef-gpu-holo-summon-render` | `C_missing_upstream_bevy` | `shader_gpu` | *(none)* | `wgpu` | `bevy/bevy_pbr` + `bevy/bevy_gizmos` volumetric/hologram material plugin (currently raw `wgpu 30.0.2`) |
| `ef-gpu-offscreen` | `C_missing_upstream_bevy` | `shader_gpu` | *(none)* | `wgpu` | `bevy/bevy_render` headless capture or keep isolated as CI GPU verifier (currently raw `wgpu 30.0.2`) |
| `ef-gpu-pathtrace-tabletop` | `C_missing_upstream_bevy` | `shader_gpu` | *(none)* | `wgpu` | `bevy/bevy_solari` + `bevy/bevy_pbr` (currently raw `wgpu 30.0.2` standalone compute) |
| `ef-shader-lab` | `C_missing_upstream_bevy` | `shader_gpu` | *(none)* | `naga` | `bevy/bevy_pbr` `Material` / `Shader` asset pipeline (keep `naga` offline validator, register live WGSL materials) |
| `ef-viewport-wgpu-bridge` | `C_missing_upstream_bevy` | `shader_gpu` | *(none)* | *(none)* | `bevy/bevy_render` + `bevy/bevy_pbr` (integrate custom pass descriptors as Bevy `RenderGraph` nodes) |

### P1 — Authoritative Networking & Multi-Platform Shipping (`10` crates)

| Crate | Sub-Status | Domain | `impl Plugin` | Tracked Upstream Deps | Exact Bevy `0.20.1` Remediation Target |
| --- | --- | --- | --- | --- | --- |
| `ef-net-commander` | `C_plugin_unwired` | `networking` | `CommanderNetPlugin` | `bevy_replicon`, `bevy_state` | `bevy_replicon 0.45.11` (`RepliconPlugins` + `VisibilityFilter`; wire `CommanderNetPlugin` into live `App`) |
| `ef-net-transport` | `C_missing_upstream_bevy` | `networking` | *(none)* | `bevy_replicon`, `bevy_state` | `bevy_replicon 0.45.11` (add `impl Plugin` EFNT transport bridge & wire into live `App`) |
| `ef-commander-tcp-net` | `C_missing_upstream_bevy` | `networking` | *(none)* | *(none)* | `bevy_replicon 0.45.11` custom transport plugin (currently raw `std::net` TCP bypassing ECS replication) |
| `ef-commander-dedicated-server` | `C_missing_upstream_bevy` | `networking` | *(none)* | *(none)* | `bevy_replicon 0.45.11` headless dedicated server plugin |
| `ef-multiplayer-pod-server` | `C_missing_upstream_bevy` | `networking` | *(none)* | *(none)* | `bevy_replicon 0.45.11` authoritative pod server plugin |
| `ef-net-session-sync` | `C_missing_upstream_bevy` | `networking` | *(none)* | *(none)* | `bevy_replicon 0.45.11` `Replicated` components & `VisibilityFilter` (replace custom delta sync) |
| `ef-ws-multiplayer-gateway` | `C_missing_upstream_bevy` | `networking` | *(none)* | *(none)* | `bevy_replicon 0.45.11` WebSocket transport adapter for browser cross-play |
| `ef-desktop-wasm-runner` | `C_missing_upstream_bevy` | `platform_shipping` | *(none)* | *(none)* | `bevy/webgl2` + `bevy/webgpu` + `bevy/bevy_winit` + `bevy/android-game-activity` |
| `ef-mobile-touch-shell` | `C_missing_upstream_bevy` | `platform_shipping` | *(none)* | *(none)* | `bevy/android-game-activity` + `TouchInput`/safe-area Bevy plugin (currently pure-integer state machine) |
| `ef-wasm-web-client` | `C_missing_upstream_bevy` | `platform_shipping` | *(none)* | *(none)* | `bevy/webgl2` + `bevy/webgpu` (ships custom HTML/JS/SVG instead of real Bevy `0.20.1` WASM canvas) |

### P2 — Audio, Voice, VFX, Animation & Media Loading (`18` crates)

| Crate | Sub-Status | Domain | `impl Plugin` | Tracked Upstream Deps | Exact Bevy `0.20.1` Remediation Target |
| --- | --- | --- | --- | --- | --- |
| `ef-audio-director` | `C_missing_upstream_bevy` | `audio_voice` | *(none)* | *(none)* | `bevy/bevy_audio` (`AudioPlayer`, `PlaybackSettings`, `SpatialAudioSink`, `Volume`) |
| `ef-audio-playback-bridge` | `C_missing_upstream_bevy` | `audio_voice` | *(none)* | *(none)* | `bevy/bevy_audio` live stem playback & `-6 dB` ducking mixer plugin |
| `ef-audiobook-cast-export` | `C_missing_upstream_bevy` | `audio_voice` | *(none)* | *(none)* | `bevy/bevy_audio` preview playback bridge (or keep export-only CLI helper) |
| `ef-spatial-audio-director` | `C_missing_upstream_bevy` | `audio_voice` | *(none)* | *(none)* | `bevy/bevy_audio` (`SpatialListener`, `SpatialAudioSink` / HRTF-VBAP bridge) |
| `ef-stem-mixer-hud` | `C_missing_upstream_bevy` | `audio_voice` | *(none)* | *(none)* | `bevy/bevy_audio` + `bevy/bevy_feathers` (real 7-stem gain/ducking mixer plugin & HUD) |
| `ef-tabletop-audio-haptics` | `C_missing_upstream_bevy` | `audio_voice` | *(none)* | *(none)* | `bevy/bevy_audio` (card foley & WUBRG mana chimes instead of cue-only state) |
| `ef-voice-cast-bridge` | `C_missing_upstream_bevy` | `audio_voice` | *(none)* | *(none)* | `bevy/bevy_audio` (Voicebox WAV playback + Commercial narrator fallback gate) |
| `ef-voice-emote-director` | `C_missing_upstream_bevy` | `audio_voice` | *(none)* | *(none)* | `bevy/bevy_audio` (voice-line playback + cooldown/ducking plugin) |
| `ef-card-art-audio-pipeline` | `C_missing_upstream_bevy` | `assets_media` | *(none)* | *(none)* | `bevy/bevy_asset` + `bevy/bevy_audio` `AssetLoader` pipeline for card textures and stems |
| `ef-vfx-summon` | `C_plugin_unwired` | `vfx_animation` | `SummonVfxPlugin` | `bevy_state` | `bevy/bevy_pbr` + `bevy/bevy_gizmos` + `bevy/bevy_animation` (wire `SummonVfxPlugin` into live `App`) |
| `ef-vrm-stage` | `C_plugin_unwired` | `vfx_animation` | `StageTheaterPlugin` | `bevy_state` | `bevy/bevy_gltf` + `bevy/bevy_animation` + `bevy/bevy_pbr` (wire `StageTheaterPlugin` into live `App`) |
| `ef-card-summon-3d-fx` | `C_missing_upstream_bevy` | `vfx_animation` | *(none)* | *(none)* | `bevy/bevy_pbr` + `bevy/bevy_gizmos` card-summon VFX plugin |
| `ef-cloth-hair-sim` | `C_missing_upstream_bevy` | `vfx_animation` | *(none)* | *(none)* | `avian3d 0.8.0` or Bevy `FixedUpdate` simulation `Plugin` + `bevy/bevy_pbr` mesh deformation |
| `ef-holo-summon-director` | `C_missing_upstream_bevy` | `vfx_animation` | *(none)* | *(none)* | `bevy/bevy_pbr` + `bevy/bevy_animation` + `bevy/bevy_gltf` holographic summon rig plugin |
| `ef-rig-anim` | `C_missing_upstream_bevy` | `vfx_animation` | *(none)* | *(none)* | `bevy/bevy_animation` + `bevy/bevy_gltf` (currently pure-Rust FK solver only) |
| `ef-stage3d-theater-player` | `C_missing_upstream_bevy` | `vfx_animation` | *(none)* | *(none)* | `bevy/bevy_gltf` + `bevy/bevy_animation` + `bevy/bevy_audio` live theater playback |
| `ef-vfx-timeline` | `C_missing_upstream_bevy` | `vfx_animation` | *(none)* | *(none)* | `bevy/bevy_animation` + `bevy/bevy_pbr` event-driven summon timeline |
| `ef-vrm-summon-rig-bridge` | `C_missing_upstream_bevy` | `vfx_animation` | *(none)* | *(none)* | `bevy/bevy_gltf` + `bevy/bevy_animation` skeleton/spring-bone bridge |

### P3 — UI Shell, Picking, Gizmos & Interactive HUD/UX Overlays (`27` crates)

| Crate | Sub-Status | Domain | `impl Plugin` | Tracked Upstream Deps | Exact Bevy `0.20.1` Remediation Target |
| --- | --- | --- | --- | --- | --- |
| `ef-arena-playable-slice` | `C_missing_upstream_bevy` | `ui_shell` | *(none)* | *(none)* | `impl Plugin` wrapping `EfRendererPlugin` + `Tabletop3dRuntimePlugin` + live `ArenaBevyGuiPlugin` |
| `ef-game-shell` | `C_plugin_unwired` | `ui_shell` | `ElysianGameShellPlugin` | `accesskit`, `bevy_state`, `bevy_ui`, `bevy_window` | `bevy/bevy_state` + `bevy/bevy_ui` + `bevy/bevy_feathers` (wire `ElysianGameShellPlugin` into live `App`) |
| `ef-live-window-bridge` | `C_plugin_unwired` | `ui_shell` | `LiveWindowBridgePlugin` | `accesskit`, `bevy_state`, `bevy_ui`, `bevy_window` | `bevy/bevy_winit` + `bevy/bevy_picking` + `bevy/bevy_gizmos` (wire `LiveWindowBridgePlugin` into live `App`) |
| `ef-roguelike-ui` | `C_plugin_unwired` | `ui_shell` | `RoguelikeUiPlugin` | `accesskit`, `bevy_state`, `bevy_ui`, `bevy_window` | `bevy/bevy_ui` + `bevy/bevy_feathers` (wire `RoguelikeUiPlugin` into `ef-game-app` / `ef-arena-bevy-gui`) |
| `ef-arena-onboarding-quests` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_ui` + `bevy/bevy_feathers` (Color Challenge onboarding screen plugin) |
| `ef-arena-table-ux` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_picking` + `bevy/bevy_gizmos` (wire hand fan & cast dock to live Bevy pointer events) |
| `ef-arena-telemetry-hud` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_feathers` + `bevy_diagnostic` (live frame/readability telemetry overlay) |
| `ef-arena-ux` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_feathers` + `bevy/bevy_picking` (wire priority stops & combat preview into live ECS) |
| `ef-combat-choreography-ux` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_gizmos` + `bevy/bevy_animation` (live combat arrows & lunge choreography) |
| `ef-commander-politics-hud` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_feathers` (real Bevy ECS HUD panel plugin) |
| `ef-crossplatform-perf-hud` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_diagnostic` + `bevy/bevy_feathers` (real `FrameTimeDiagnosticsPlugin` overlay) |
| `ef-draft-sealed-gui-ux` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_feathers` + `bevy/bevy_picking` (real Draft/Sealed pick screen plugin) |
| `ef-interactive-tutorial-flow` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_gizmos` + `bevy/bevy_picking` (highlight spotlights & guided pointer prompts) |
| `ef-library-scry-tutor-ux` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_picking` + `bevy/bevy_feathers` (drag-reorder Scry/Surveil modal plugin) |
| `ef-live-match-spectator-hud` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_feathers` + `bevy_replicon` (live delay-gated spectator HUD plugin) |
| `ef-replay-match-theater` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_feathers` + `bevy/bevy_animation` (live replay scrubber & camera theater plugin) |
| `ef-roguelike-bevy-screens` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_ui` + `bevy/bevy_feathers` + `bevy/bevy_state` (convert pure view-models into live Bevy `Plugin`) |
| `ef-sideboard-bo3-ux` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_feathers` (native Bo3 sideboard swap modal plugin) |
| `ef-spectator-broadcast-ui` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_feathers` + `bevy_replicon` (broadcast camera & win-prob overlay plugin) |
| `ef-stack-trigger-ux` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_feathers` + `bevy/bevy_picking` (interactive stack tower plugin) |
| `ef-story-campaign-ux` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_ui` + `bevy/bevy_feathers` + `bevy/bevy_audio` (live campaign screen plugin) |
| `ef-table-chat-whispers` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy_replicon 0.45.11` `VisibilityFilter` + `bevy/bevy_feathers` (live redacted chat overlay) |
| `ef-tabletop-hand-layout` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_picking` + `avian3d 0.8.0` (real pointer drag/hover observers & spring-lift) |
| `ef-tabletop-hud-ux` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_feathers` + `bevy/bevy_ui` (native HUD plugin) |
| `ef-tabletop-shortcuts-a11y` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_input_focus` + `bevy_a11y` / `accesskit` (native shortcut & radial-wheel plugin) |
| `ef-targeting-arrow-ux` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_gizmos` + `bevy/bevy_picking` (3D/2D Bezier targeting arrows via `Gizmos` instead of data-only model) |
| `ef-turn-phase-cinema-ux` | `C_missing_upstream_bevy` | `ui_hud_ux` | *(none)* | *(none)* | `bevy/bevy_animation` + `bevy/bevy_ui` (live phase banners & card flip easing) |

---

## 5. Remaining Crates Accounting (`126` Tier A + `11` Dormant Non-Game Tier C)

### Tier A — Pure Headless Cores (`126` crates, legitimately engine-agnostic)

| Domain | Total | Wired to Live GUI (`A_wired_core`) | Standalone (`A_standalone_core`) | Dormant Non-Game (`A_dormant_non_game`) |
| --- | ---: | ---: | ---: | ---: |
| `ai_sim_tournament` | 8 | 3 | 5 | 0 |
| `card_sets_content` | 9 | 8 | 1 | 0 |
| `data_ingest_corpus` | 14 | 5 | 9 | 0 |
| `game_modes_session` | 24 | 6 | 18 | 0 |
| `game_rules_core` | 18 | 12 | 6 | 0 |
| `headless_viewmodel_ux` | 15 | 9 | 6 | 0 |
| `non_game_legacy` | 17 | 0 | 0 | 17 |
| `testing_formal` | 12 | 0 | 12 | 0 |
| `tooling_cli_pipeline` | 9 | 0 | 9 | 0 |
| **Total** | **126** | **43** (`27` direct + `16` transitive) | **66** | **17** |

### Dormant Non-Game Tier C Plugins (`11` crates)

Monorepo legacy Curie Clinic / M1 feasibility prototype Bevy plugins (isolated outside the game runtime):

- `ef-clinic-client` (`CurieClinicClientPlugin`)
- `ef-clinic-desktop` (`ClinicDesktopUiPlugin`)
- `ef-mobile-client` (`CurieMobileClientPlugin`)
- `ef-mobile-desktop` (`MobileDesktopUiPlugin`)
- `ef-ui-catalog` (`EfUiCatalogPlugin`)
- `elysian-bevy-probe` (`ProbePlugin`)
- `m1-accessibility` (`AccessibilityPrototypePlugin`)
- `m1-mobile-lifecycle` (`MobileLifecyclePrototypePlugin`)
- `m1-streaming-perf` (`StreamingPerfPrototypePlugin`)
- `m1-text-i18n` (`TextI18nPrototypePlugin`)
- `m1-web-delivery` (`M1WebDeliveryPlugin`)

**Check sum:** `126 (Tier A) + 1 (Tier B) + 78 (Tier C game) + 11 (Tier C dormant non-game) = 216`.

---

## 6. Multi-Platform Shipping Readiness Matrix

| Platform | Bevy `0.20.1` Features Enabled Today | Actual Shipped Runtime Today | Key Blockers / Gaps |
| --- | --- | --- | --- |
| **Desktop — Linux (`x11` / `wayland`)** | `native-window`: `bevy_winit`, `bevy_render`, `bevy_core_pipeline`, `bevy_ui_render`, `default_font`, `png`, `x11`, `wayland`, `multi_threaded` | **Partial (2D UI only)** via `ef-game-app --features native-window -- --gui` | Missing `bevy_pbr`, `bevy_solari`, `meshlet`, `bevy_audio`, `bevy_feathers`, `bevy_picking`, `bevy_gizmos`, `avian3d` & `bevy_replicon` live wiring |
| **Desktop — Windows / macOS** | Same `native-window` feature set (note Linux-specific `x11`/`wayland` unconditional inside `native-window`) | **Unverified / Untested** on host CI | Gate `x11`/`wayland` behind target `cfg` or split platform features; wire 3D PBR + audio + replication |
| **Browser WASM (`webgl2` / `webgpu`)** | **None** (`0` crates enable `webgl2` or `webgpu`) | **Custom HTML/JS/SVG shell** (`ef-wasm-web-client`, built via [`scripts/build_wasm_web.sh`](../../scripts/build_wasm_web.sh)) | No Bevy `0.20.1` WASM canvas runner; `ef-arena-bevy-gui` depends on `std::net` (`ef-commander-tcp-net`) without `cfg(not(target_arch = "wasm32"))` gating |
| **Mobile — Android** | **None** (`0` crates enable `android-game-activity`) | **None** (`ef-mobile-touch-shell` is a pure-integer gesture state machine with no Bevy dep) | Missing `android-game-activity` runner crate, `TouchInput` routing, and safe-area resource integration with Bevy |
| **Mobile — iOS** | **None** | **None** | Missing iOS Metal/winit bundle runner, touch/safe-area bridge, and `bevy_audio` interruption handling |

---

## 7. Reproducing & Enforcing This Gate

Run the audit and its stdlib `unittest` suite inside the repository's Nix Python 3.12 environment:

```bash
# 1. Verify the audit tool itself
nix develop /home/luluco/code/hsr_by_brando -c python3 -m unittest scripts/test_audit_bevy_integration.py -v

# 2. Human-readable summary
nix develop /home/luluco/code/hsr_by_brando -c python3 scripts/audit_bevy_integration.py

# 3. Machine-readable JSON report (for CI / swarm tracking)
nix develop /home/luluco/code/hsr_by_brando -c python3 scripts/audit_bevy_integration.py --json

# 4. Markdown summary output
nix develop /home/luluco/code/hsr_by_brando -c python3 scripts/audit_bevy_integration.py --markdown

# 5. Strict CI gate (exits 1 while any Tier C crate or workspace mismatch remains)
nix develop /home/luluco/code/hsr_by_brando -c python3 scripts/audit_bevy_integration.py --strict
```
