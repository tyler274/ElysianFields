# Elysian Fields Game Architecture

Authoritative architecture specification for the **Elysian Fields** clean-room collectible card game, 3D duel arena, animated stage-play theater, and meta-campaign hub inside the Elysian Realm Rust workspace.

---

## 1. Architectural Principles

1. **Core P0 product pillar.** Full MTG + Commander rules simulation, enjoyable single-player story encounters, multiplayer 4-player Commander pods, and gentle, live-switchable new-player tutorialization form one unified P0 pillar (see [`TUTORIAL_AND_ONBOARDING.md`](./TUTORIAL_AND_ONBOARDING.md)). Onboarding executes directly on the real rules engine rather than a simplified substitute.
2. **Single authoritative domain state.** Rules evaluation, adaptive tutorial guidance, multiplayer politics and hidden-information redaction, typed card blueprints, HSR planar mechanics (including the 356-card full-descriptor catalog: `PEN` 246 + `PE2` 30 + `XLU` 20 + `AMP` 20 + `HSS` 20 + `JVI` 20), story/pod orchestration, 5-world guided story campaigns (`ef-story-campaign-ux`), extended MTG CR mechanics (`ef-mtg-mechanics`), 2–6p Commander lobby rooms (`ef-commander-lobby`), adaptive HOYO-MiX combat audio & commercial licensing (`ef-audio-director`), offline 9-speaker voice cast bridge & subtitles (`ef-voice-cast-bridge`), synchronized VFX/camera/audio choreography (`ef-vfx-timeline`), endgame roguelike, economy & PvPvE betrayal progression (`ef-roguelike-run-engine`, `ef-pvpve-betrayal-engine`), ranked ladder / Ascension / cosmetic / save meta-progression (`ef-meta-progression`), universal 12-family card rules compilation & outlier prioritization (`ef-mtg-card-factory`), multi-platform viewport render-graph planning & anisotropic hosiery pass specs (`ef-render-viewport-plan`), 11-axis extended QA soak & fail-closed release readiness scorecard (`ef-qa-corpus-extended`), compiled cross-platform pass descriptors & 48 B 16-byte-aligned hosiery uniform blocks (`ef-viewport-wgpu-bridge`), resumable multi-set offline ingestion with coverage ratchets & LFS OID dedup (`ef-set-ingest-cli`), delay-gated tournament spectator & caster broadcast overlays with integer win-probability curves & clip bookmarks (`ef-spectator-broadcast-ui`), unified 10-screen live client session FSM & mode smoke driver (`ef-live-client-loop`), synchronized Stage3D act playback timeline with visemes, Spoiler Firewall & commercial audio gate (`ef-stage3d-theater-player`), seeded 24-pod 4-player Commander AI playtest fairness & replay harness (`ef-commander-ai-playtest`), extended HSR +60 planar card expansion & Spoiler Firewall (`ef-hsr-planar-expansion`), authoritative multiplayer Commander delta-snapshot sync, reconnect catch-up & desync recovery (`ef-net-session-sync`), accessible Beyond-Arena HUD narration, 5-profile WCAG mana tokens & 1,000-token LOD telemetry (`ef-arena-telemetry-hud`), fixed-budget GPU arena lifecycle verification & 300-frame zero-leak soak (`ef-gpu-arena-verifier`), cross-layer formal engine/net/UI invariant models & Kani proofs (`ef-formal-proofs`), lock-free & async Loom concurrency primitives (`ef-loom-concurrency`), `naga 30.0.2` WGSL shader validation & ABI reflection (`ef-shader-lab`), neural rendering frontier contracts (`ef-neural-render-frontier`), hierarchical virtual geometry & 64 KB demand-paged cluster residency (`ef-virtual-geometry`), GPU-driven virtual texturing, async I/O backend traits & fence-pinned LRU streaming (`ef-asset-streaming`), Solari 0.20 lighting policy, dual-TLAS ping-pong audit, extended PSR/hosiery routing, planetary 2D envmap CDF NEE & VRPT ray budgeting (`ef-solari-lighting`), static archetype ECS concurrent/residual conflict verification & wave partitioning (`ef-ecs-verifier`), GPU-resident fixed-archetype SoA sub-ECS swarms, ping-pong compaction & 48 B telemetry ring auditing (`ef-gpu-ecs-swarms`), full CR 613/614–616/727 rules parity & 112-fixture audit (`ef-mtg-full-rules-audit`), live headless Bevy `0.20.1` playable arena slice & 1,000-token GPU swarm clarity (`ef-arena-playable-slice`), complete Book 1–5B (`v1.0`–`v4.8`) 51-act / 416-card HSR story campaign with Spoiler Firewall & Commercial voice gate (`ef-hsr-story-campaign-complete`), cross-platform 6-mode interactive launcher shell, versioned checksummed `SaveProfileV1` with atomic backup recovery & unified keyboard/gamepad/touch/WCAG input routing (`ef-playable-shell`), unified 6-mode turn-by-turn interactive duel session & `--play-mode`/`--script` CLI (`ef-interactive-duel`), framed 4-client + authoritative-server Commander/PvPvE transport loop with `EFNT` codec, reconnect catch-up & SplitMix64 chaos soak (`ef-net-transport`), offline HOYO-MiX & Voicebox audio playback bridge with equal-power Phase 1→2 crossfade, `-6.0 dB` ducking, `24 kHz` stereo WAV export & fail-closed `Commercial` voice fallback (`ef-audio-playback-bridge`), 28,000-card 23-layout streaming MTGJSON catalog audit & monotonic coverage ratchet (`ef-mtg-catalog-scale`), deterministic 4-platform release packaging with FIPS 180-4 SHA-256 & CycloneDX 1.5 SPDX SBOM auditing (`ef-release-packager`), unified 5-profile desktop/Wasm (`/elysianfields`) launch validator & smoke runner (`ef-desktop-wasm-runner`), tactical live AI director with bounded MCTS/beam lookahead & explainable decision traces (`ef-live-ai-director`), deterministic 8-player Booster Draft / 6-pack Sealed Pool engine (`ef-draft-sealed-engine`), ranked season ladder / Glicko-2 / matchmaking / rewards / telemetry ops (`ef-ranked-season-ops`), declarative `clap 4.6` Asset Studio workflow bridge unifying 7 studio crates with signed manifests & reverse-order rollback (`ef-studio-cli-bridge`), offline Moxfield/Archidekt/EDHREC/Spellbook Commander deck harvesting (`ef-commander-deck-harvester`), XMage Java DSL transpilation & Card-Forge/MTGO/Cockatrice differential log oracles (`ef-xmage-log-oracle`), 28,000+ card greedy Commander set-cover & pairwise `t=2` covering arrays with monotonic coverage ratchet (`ef-commander-full-corpus`), authoritative 4–6p Commander pod server with chess clocks, reconnect grace & directory digests (`ef-multiplayer-pod-server`), 3D VBAP 5.1 / Woodworth ITD spatial audio director & commercial fallback (`ef-spatial-audio-director`), versioned `EFRP` replay theater format with `O(log K)` keyframe seek parity & redaction (`ef-replay-theater-format`), vendor-agnostic DLSS/XeSS/FSR/DLSS-RR/MetalFX/WebGPU upscaler & frame-generation planner (`ef-upscaler-framegen-bridge`), VRM summon rig, spring-bone & hosiery/foil material bridge (`ef-vrm-summon-rig-bridge`), deterministic Oracle text to typed IR rule compiler (`ef-oracle-rule-compiler`), 1,000-pod headless multiplayer Commander chaos simulator (`ef-commander-chaos-simulator`), dual-format HSR-MD Stage3D compiler (`ef-hsrmd-stage-compiler`), `calibre-studio` audiobook cast exporter (`ef-audiobook-cast-export`), Inscryption-style 6-node genre transition bridge (`ef-inscryption-genre-bridge`), headless UX planning, deterministic soak verification, 120 Hz hair/cloth/hosiery physics math, headless path-tracing & hosiery ray-bounce contracts, 19-bone humanoid rig FK/retargeting/blend-tree animation, recursive subgames/dependencies, universal Oracle IR compilation, extended multiplayer corpus verification, declarative tournament/judge scenario DSL & CR 104.4b loop guard, multiplayer threat-assessment bot AI & 10 archetypes, 14-format tournament corpus & Swiss OMW% pairing engine, offline MTG/HSR set importing & Git-LFS asset auditing, chunked bulk MTGJSON campaigns & coverage ratchets, Git-LFS staging promotion & argv-only upload planning, multi-backend GPU golden ratchets, asset validation/atlas/audio tooling, headless 2D/3D/audio card asset generation, production layered key-art/19-bone VRM/Voicebox baking, declarative Scene Studio authoring, three-domain differential testing (`ef-diff-render`, `ef-diff-gameplay`, `ef-diff-gui`), unified CLI/MCP tooling, cross-genre meta-campaign progression (`ef-campaign-meta`), and stage-play interchange schemas live in pure-Rust headless crates (`ef-mtg-cr`, `ef-mtg-rules`, `ef-mtg-tutorial`, `ef-story-duel`, `ef-stage3d-core`, `ef-roguelike-core`, `ef-currency-wars`, `ef-roguelike-pvpve`, `ef-roguelike-run-engine`, `ef-pvpve-betrayal-engine`, `ef-meta-progression`, `ef-mtg-card-factory`, `ef-mtg-catalog-scale`, `ef-release-packager`, `ef-desktop-wasm-runner`, `ef-live-ai-director`, `ef-draft-sealed-engine`, `ef-ranked-season-ops`, `ef-studio-cli-bridge`, `ef-commander-deck-harvester`, `ef-xmage-log-oracle`, `ef-commander-full-corpus`, `ef-multiplayer-pod-server`, `ef-spatial-audio-director`, `ef-replay-theater-format`, `ef-upscaler-framegen-bridge`, `ef-vrm-summon-rig-bridge`, `ef-oracle-rule-compiler`, `ef-commander-chaos-simulator`, `ef-tabletop-hud-ux`, `ef-tutorial-campaign-coach`, `ef-corpus-ingestor-bridge`, `ef-hsrmd-stage-compiler`, `ef-audiobook-cast-export`, `ef-inscryption-genre-bridge`, `ef-holo-summon-director`, `ef-gpu-holo-summon-render`, `ef-board-clarity-governor`, `ef-recursive-subgame-engine`, `ef-layer-dependency-solver`, `ef-commander-permutation-matrix`, `ef-divergent-universe-equations`, `ef-currency-wars-market`, `ef-raccoon-betrayal-director`, `ef-diff-triad-harness`, `ef-live-release-gate`, `ef-render-viewport-plan`, `ef-qa-corpus-extended`, `ef-viewport-wgpu-bridge`, `ef-set-ingest-cli`, `ef-spectator-broadcast-ui`, `ef-live-client-loop`, `ef-stage3d-theater-player`, `ef-commander-ai-playtest`, `ef-hsr-planar-expansion`, `ef-net-session-sync`, `ef-arena-telemetry-hud`, `ef-gpu-arena-verifier`, `ef-formal-proofs`, `ef-loom-concurrency`, `ef-shader-lab`, `ef-neural-render-frontier`, `ef-virtual-geometry`, `ef-asset-streaming`, `ef-solari-lighting`, `ef-ecs-verifier`, `ef-gpu-ecs-swarms`, `ef-mtg-full-rules-audit`, `ef-arena-playable-slice`, `ef-hsr-story-campaign-complete`, `ef-playable-shell`, `ef-mtg-politics`, `ef-mtg-cards`, `ef-hsr-sets`, `ef-arena-ux`, `ef-qa-soak`, `ef-cloth-hair-sim`, `ef-render-pathtrace`, `ef-rig-anim`, `ef-mtg-subgames`, `ef-mtg-oracle`, `ef-mtg-corpus`, `ef-mtg-scenario-dsl`, `ef-mtg-bot-ai`, `ef-mtg-tournament`, `ef-mtg-importer`, `ef-mtg-bulk`, `ef-lfs-publisher`, `ef-asset-pipeline`, `ef-card-assets`, `ef-asset-baker`, `ef-scene-studio`, `ef-diff-render`, `ef-diff-gameplay`, `ef-diff-gui`, `ef-gpu-golden`, `ef-campaign-meta`, `ef-mtg-deckbuilder`, `ef-arena-table-ux`, `ef-match-controller`, `ef-mtg-mechanics`, `ef-commander-lobby`, `ef-story-campaign-ux`, `ef-audio-director`, `ef-voice-cast-bridge`, `ef-vfx-timeline`, `ef-engine-mcp`). ECS presentation, renderer, GPU compute, and app crates (`ef-game-shell`, `ef-tabletop-3d`, `ef-bevy-table-3d`, `ef-net-commander`, `ef-vfx-summon`, `ef-vrm-stage`, `ef-roguelike-ui`, `ef-bevy-renderer`, `ef-gpu-offscreen`, `ef-gpu-cloth-hair-compute`, `ef-gpu-pathtrace-tabletop`, `ef-live-window-bridge`, `ef-game-app`) complete the **112-crate game subsystem** (**99 headless pure-Rust** + **13 ECS presentation/renderer/GPU/app**). Clients render projections and submit typed commands; clients never hold a second authoritative game store. See [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md), [`TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md`](./TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md), [`ASSET_TOOLING_AND_BEVY_STUDIO.md`](./ASSET_TOOLING_AND_BEVY_STUDIO.md), [`CARD_ASSET_PRODUCTION.md`](./CARD_ASSET_PRODUCTION.md), [`MTG_IMPORTER_AND_LFS_ASSETS.md`](./MTG_IMPORTER_AND_LFS_ASSETS.md), [`DIFFERENTIAL_TESTING_FRAMEWORK.md`](./DIFFERENTIAL_TESTING_FRAMEWORK.md), [`CAMPAIGN_AND_PRODUCTION_OPS.md`](./CAMPAIGN_AND_PRODUCTION_OPS.md), [`BEVY_3D_TABLETOP_RUNTIME.md`](./BEVY_3D_TABLETOP_RUNTIME.md), [`AUDIO_VFX_CHOREOGRAPHY.md`](./AUDIO_VFX_CHOREOGRAPHY.md), [`ROGUELIKE_ENDGAME_AND_PVPVE.md`](./ROGUELIKE_ENDGAME_AND_PVPVE.md), [`UNIVERSAL_CARDS_AND_RENDER_PIPELINE.md`](./UNIVERSAL_CARDS_AND_RENDER_PIPELINE.md), and [`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md) for the universal engine, tournament corpus & scenario DSL, developer CLI/MCP, asset pipeline, card asset production, Scene Studio, offline importer, Git-LFS, three-domain differential testing, meta-campaign hub, production operations, headless Bevy 3D tabletop runtime, synchronized audio/voice/VFX choreography, roguelike endgame / PvPvE betrayal / meta-progression, universal card factory / multi-platform viewport render pipeline / extended QA corpus, and formal verification standards specifications. See [`BEVY_LIVE_RENDERER_ARCHITECTURE.md`](./BEVY_LIVE_RENDERER_ARCHITECTURE.md) for the live Bevy `0.20.1` 6-node `EfRenderGraph`, RTXDI 3.0 / *ReSTIR PT Enhanced*, `naga 30.0.2` WGSL shader lab, and `ef-gpu-offscreen` capture harness. See [`NEURAL_RENDERING_FRONTIER_2026.md`](./NEURAL_RENDERING_FRONTIER_2026.md) for `TTB-DVSM` `O(1)` fast-weight novel-view synthesis, *DiffusionRenderer* offline relighting manifests, LSS hair/hosiery-cord primitives, `8DNA` cooperative-vector neural BRDF MLPs, and multi-layer reservoir splatting. See [`VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md`](./VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md) for hierarchical meshlet DAGs, `<= 1.0 px` screen-space error cuts, skinned meshlet assemblies, `64 KB` cluster residency pooling, GPU-driven virtual texturing, async I/O backend traits, per-frame upload caps, and fence-pinned LRU eviction. See [`SOLARI_020_LIGHTING_AND_PSR.md`](./SOLARI_020_LIGHTING_AND_PSR.md) for Solari `0.20` ReSTIR policy (`OffWithDlssRr45` default vs `UnifiedOptIn` / `DisabledMobileWebGpu`), dielectric specular boost, dual-TLAS zero-leak ping-pong audits, extended PSR/hosiery routing, hierarchical 2D envmap CDF NEE over upstream `bevy::light`, and exact-conserved VRPT ray budgeting. See [`FORMAL_ECS_AND_GPU_SWARMS.md`](./FORMAL_ECS_AND_GPU_SWARMS.md) for static archetype ECS concurrent/residual conflict verification (`ef-ecs-verifier`), wave-partitioned `SyncBarrier` insertion, and GPU-resident fixed-archetype SoA sub-ECS swarms with ping-pong compaction and 48 B `FrameStatGpu` arena conservation auditing (`ef-gpu-ecs-swarms`). See [`PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md`](./PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md) for full CR 613/614–616/727 rules parity across 112 deterministic fixtures (`ef-mtg-full-rules-audit`), the live headless Bevy `0.20.1` playable arena slice with 1,000-token swarm clarity and ECS schedule audit (`ef-arena-playable-slice`), and the complete Book 1–5B (`v1.0`–`v4.8`) 51-act / 416-card HSR story campaign (`ef-hsr-story-campaign-complete`). See [`CLAP_CLI_AND_PLAYABLE_SHELL.md`](./CLAP_CLI_AND_PLAYABLE_SHELL.md) for the declarative `clap 4.6` CLI architecture (`ef-cli` & `ef-game-app`), the 6-mode `ef-playable-shell` launcher, `SaveProfileV1` atomic backup recovery, and unified keyboard/gamepad/touch/WCAG input routing with `0 ms` instant skip. See [`INTERACTIVE_PLAYABLE_BUILD.md`](./INTERACTIVE_PLAYABLE_BUILD.md) for the 6-mode `ef-interactive-duel` session engine, `--play-mode`/`--script` CLI, Bevy `0.20.1` `ef-live-window-bridge` (with AccessKit `0.24.1` HUD and 5-device input routing), and 6-scene RTX 4090 `ef-gpu-offscreen` compute & hosiery PSR suite. See [`RELEASE_PACKAGING_AND_28K_CATALOG.md`](./RELEASE_PACKAGING_AND_28K_CATALOG.md) for the 28,000-card 23-layout streaming catalog audit & coverage ratchet (`ef-mtg-catalog-scale`), Nix `crane` packaging & 4-platform FIPS 180-4 SHA-256 / CycloneDX 1.5 SPDX SBOM verification (`ef-release-packager`), and unified 5-profile native-window (`x11`/`wayland`) & Wasm (`/elysianfields`) smoke runner (`ef-desktop-wasm-runner`). See [`DRAFT_LIVE_AI_AND_RANKED_OPS.md`](./DRAFT_LIVE_AI_AND_RANKED_OPS.md) for the 5-tier bounded tactical AI director & explainability traces (`ef-live-ai-director`), deterministic 8-player Booster Draft / 6-pack Sealed Pool & HSR Planar Expansion draft engine (`ef-draft-sealed-engine`), and Glicko-2 ranked ladder, 4p zero-sum conservation, matchmaking, rewards, soft reset & offline telemetry ops (`ef-ranked-season-ops`). See [`STUDIO_CLI_AND_RTX4090_CLOTH_HAIR.md`](./STUDIO_CLI_AND_RTX4090_CLOTH_HAIR.md) for the declarative `clap 4.6` Asset Studio workflow bridge (`ef-studio-cli-bridge`), RTX 4090 Scenes 7 & 8 XPBD cloth and LSS hair compute pipelines (`ef-gpu-cloth-hair-compute`), and Formal Proof Ratchet IV (`30 Kani / 54 Verus / 88 VCs / 84 Lean`). See [`FULL_CARD_COMMANDER_CORPUS_AND_LOG_ORACLES.md`](./FULL_CARD_COMMANDER_CORPUS_AND_LOG_ORACLES.md) for offline Moxfield/Archidekt/EDHREC/Spellbook deck harvesting (`ef-commander-deck-harvester`), XMage Java DSL transpilation & Card-Forge/MTGO/Cockatrice differential log oracles (`ef-xmage-log-oracle`), and the 28,000-card greedy Commander set-cover corpus (`57` legal 4p pods, `364/364` pairwise `t=2`, monotonic `formal/commander-corpus-ratchet.json`, `ef-commander-full-corpus`). See [`MULTIPLAYER_POD_AUDIO_AND_REPLAY.md`](./MULTIPLAYER_POD_AUDIO_AND_REPLAY.md) for the authoritative 4–6p Commander pod server (`ef-multiplayer-pod-server`), 3D VBAP 5.1 / Woodworth ITD spatial audio director (`ef-spatial-audio-director`), and versioned `EFRP` replay theater format with `O(log K)` keyframe seek parity (`ef-replay-theater-format`). See [`RTX4090_PATHTRACE_HOSIERY_AND_VRM_SUMMONS.md`](./RTX4090_PATHTRACE_HOSIERY_AND_VRM_SUMMONS.md) for RTX 4090 Scenes 9 & 10 path-traced tabletop and sheer/fishnet hosiery optics II (`ef-gpu-pathtrace-tabletop`), vendor-agnostic upscaler/frame-generation bridge (`ef-upscaler-framegen-bridge`), and VRM summon rig, spring-bone & hosiery/foil material bridge (`ef-vrm-summon-rig-bridge`). See [`ORACLE_COMPILER_CHAOS_SIM_AND_FV5.md`](./ORACLE_COMPILER_CHAOS_SIM_AND_FV5.md) for the deterministic Oracle rule compiler (`ef-oracle-rule-compiler`), 1,000-pod headless multiplayer Commander chaos simulator (`ef-commander-chaos-simulator`), and Formal Proof Ratchet V (`34 Kani / 66 Verus / 105 Lean`, 0 escapes). See [`TABLETOP_UX_TUTORIAL_AND_CORPUS_BRIDGE.md`](./TABLETOP_UX_TUTORIAL_AND_CORPUS_BRIDGE.md) for lossless 1,024-token tabletop grouping, auto-tapper preview/override, LIFO stack/priority hints (`ef-tabletop-hud-ux`), the 5-lesson / 20-step progressive tutorial campaign coach with 4-tier adaptive hints and unlimited undo (`ef-tutorial-campaign-coach`), and the 5-source offline SHA-256 corpus ingestor bridge with monotonic diff guard (`ef-corpus-ingestor-bridge`). See [`HSRMD_STAGE3D_AUDIOBOOK_AND_GENRE_BRIDGE.md`](./HSRMD_STAGE3D_AUDIOBOOK_AND_GENRE_BRIDGE.md) for the dual-format HSR-MD Stage3D compiler with hash-based Spoiler Firewall (`ef-hsrmd-stage-compiler`), `calibre-studio` `StudioSnapshotV1` audiobook cast exporter with narrator UUID lock and fail-closed licensing gate (`ef-audiobook-cast-export`), and Inscryption-style 6-node genre transition bridge with dormant `ClinicMinigame` isolation (`ef-inscryption-genre-bridge`), Yu-Gi-Oh-style 3D holographic summon director with safe-zone camera rails and `0 ms` instant tactical skip (`ef-holo-summon-director`), RTX 4090 Scene 11 volumetric holographic summon and dual-layer hosiery/foil compute renderer (`ef-gpu-holo-summon-render`), and dynamic board clarity governor (`ef-board-clarity-governor`), deep nested CR 727 recursive subgame stack with independent 4p Commander scopes and life-halving return hooks (`ef-recursive-subgame-engine`), full CR 613.1–613.11 / CR 613.8 continuous-effect dependency solver (`ef-layer-dependency-solver`), and cross-card wild-card Commander permutation matrix with XMage/Forge/MTGO parity and monotonic ratchet (`ef-commander-permutation-matrix`), plus G50 Formal Proof Ratchet VI (`FV6`: `38` Kani / `76` Verus / `123` Lean 4 / `15` Loom / `10` async), unified 3-domain differential triad regression harness (`ef-diff-triad-harness`), and end-to-end live release readiness gate (`ef-live-release-gate`).
3. **Headless core purity.** Domain and server crates never depend on `bevy_render`, `wgpu`, windowing, audio backends, or browser APIs. Workspace architecture tests in `ef-boundaries` enforce this boundary continuously.
4. **Compile-time invariants.** Card zones, phases, steps, colors, mana costs, loss conditions, guidance tiers, distribution profiles, and stage zones are modeled as exhaustive Rust enums and newtypes with `#[lints] workspace = true` (`edition = "2024"`, Rust toolchain pinned by `rust-toolchain.toml`). Boolean flag soup, raw stringly-typed IDs, and wildcard fallback arms are prohibited.
5. **Dual-target delivery.** The client targets native desktop (Linux, macOS, Windows) and WebAssembly (`wasm32-unknown-unknown`) mounted under the `/elysianfields` subpath. Release builds use symbol stripping and ThinLTO to stay within CI size and latency budgets.
6. **Clean-room rules authority.** Every Magic: The Gathering rules invariant derives exclusively from the checked-in official **Comprehensive Rules** (`assets/rules/MagicCompRules-20261106.txt`, effective November 6, 2026), parsed by `ef-mtg-cr`.

---

## 2. Layered Workspace & ECS Architecture

```mermaid
flowchart TB
    subgraph Headless["Headless Authoritative Domain Layer (zero bevy_render / wgpu)"]
        CR["ef-mtg-cr\nOfficial CR parser & query index\n(MagicCompRules-20261106.txt)"]
        RULES["ef-mtg-rules\nDeterministic MTG + Commander kernel\n& typed Effect AST"]
        TUTOR["ef-mtg-tutorial\n4-tier GuidanceLevel, 5-lesson\ncurriculum & hesitation director"]
        STORY["ef-story-duel\nStory encounters, 4-player Commander\npod orchestrator & deterministic bot AI"]
        STAGE["ef-stage3d-core\nStage3dAct v1.0 schema, validator,\nSpoiler Firewall & ARKit-to-VRM mapper"]
        ROGUELIKE["ef-roguelike-core\n3-plane Divergent & Simulated\nUniverse DAG, Equations & Co-Op"]
        CURRENCY["ef-currency-wars\nGold economy, shop, Star-Merge,\nBonds, synthesis & raid ledger"]
        PVPVE["ef-roguelike-pvpve\nCo-op defection, Trashy Raccoon,\nsuspicion redaction & heist wins"]
        POLITICS["ef-mtg-politics\nGoad, Monarch, Initiative, Voting,\nDeals & Fog-of-War redaction"]
        CARDS["ef-mtg-cards\nTyped CardBlueprint AST, offline\nMTGJSON importer & staples"]
        HSRSETS["ef-hsr-sets\nPaths, Weakness Break, Ultimates,\nBoss Sagas & planetary sets"]
        ARENAUX["ef-arena-ux\nAuto-tapper, priority stops,\ncombat/stack previews & tooltips"]
        QASOAK["ef-qa-soak\n1,000-game deterministic soak\n& hidden-info invariant harness"]
        CLOTHHAIR["ef-cloth-hair-sim\n120 Hz XPBD Cosserat hair,\npanel cloth & hosiery optics"]
        PATHTRACE["ef-render-pathtrace\nTier selection, BVH ray query,\nhosiery bounce, ReSTIR/NRC & budgets"]
        RIGANIM["ef-rig-anim\n19-bone VRM FK, retargeter,\nblend tree & 8 collider capsules"]
        SUBGAMES["ef-mtg-subgames\nCR 727 subgames, CR 613.8 deps,\nCR 614/616 DAG & CR 601.2f"]
        ORACLE["ef-mtg-oracle\n23 layouts, Oracle-to-IR\n& 26 wild showcase cards"]
        CORPUS["ef-mtg-corpus\n6 multiplayer formats, 20 Judge\nScenarios & 120-game corpus"]
        SCENDSL["ef-mtg-scenario-dsl\nScenarioBuilder, CR 104.4b loop\nguard & 40 scenarios (TS-01..40)"]
        BOTAI["ef-mtg-bot-ai\nThreat scorer, 10 archetypes\n& Goad-compliant policy"]
        TOURN["ef-mtg-tournament\n14 formats (2p-6p), Swiss\nOMW% & 280-game corpus"]
        IMPORTER["ef-mtg-importer\n4-format offline importer, 3-tier\nsynth, Swarm worklist & LFS audit"]
        ASSETS["ef-asset-pipeline\nMesh/rig, PoT atlas, PBR/hosiery\nsidecars, audio & Craft plans"]
        CARDASSETS["ef-card-assets\nHeadless 2D SVG/PNG, 3D GLB\n& PCM WAV card generator (PEN 246)"]
        STUDIO["ef-scene-studio\nEfSceneDoc, Undo/Redo, gizmos,\nhierarchy inspector & ScriptGraph"]
        DIFFRENDER["ef-diff-render\n4 optical diff scenes, PSNR/SSIM/\nOKLab+Sobel & heatmap PNGs"]
        DIFFGAME["ef-diff-gameplay\n5 rules/net oracles, RFC 6901\nJSON diff & SplitMix64 fuzzing"]
        DIFFGUI["ef-diff-gui\n4 headless Bevy+AccessKit\nscenarios & a11y/isolation audit"]
        CAMPMETA["ef-campaign-meta\n6-world/23-vol/51-act DAG,\nParlor Car & save checksum"]
        BAKER["ef-asset-baker\nLayered key-art, 19-bone VRM\n& Voicebox packs (356 cards)"]
        MTGBULK["ef-mtg-bulk\nChunked AtomicCards campaigns,\n100-card bench & ratchet"]
        LFSPUB["ef-lfs-publisher\nLFS promoter, pack_index,\ndelta diff & argv upload plan"]
        GPUGOLD["ef-gpu-golden\nMulti-backend golden PNGs,\nmonotonic ratchet & heatmaps"]
        DECKBUILD["ef-mtg-deckbuilder\nMTGA/Commander decklist, legality,\nwildcards, mulligan & sideboard"]
        ARENATABLE["ef-arena-table-ux\n3D card model budget, token/stack\nclustering & clarity overlay"]
        MATCHCTRL["ef-match-controller\nInteractive match FSM, replays\n& 6-axis Arena parity matrix"]
        MECH["ef-mtg-mechanics\nPlaneswalkers, Sagas, Battles,\nDFCs, Auras, Legend & Alt-Costs"]
        LOBBY["ef-commander-lobby\n2-6p Rule 0, ropes, redaction,\nspectator delay, reconnect & emotes"]
        STORYUX["ef-story-campaign-ux\n5-world guided story duels,\nGuidanceLevel & Boss Phase 2"]
        AUDIODIR["ef-audio-director\nHOYO-MiX states, -6 dB ducking\n& commercial licensing gate"]
        VOICEBR["ef-voice-cast-bridge\n9 offline speakers, NV tags,\nlexicon & monotonic subtitles"]
        VFXTIME["ef-vfx-timeline\n5 choreography kinds, turbo\n& 0 ms InstantTacticalSkip"]
        RUNENG["ef-roguelike-run-engine\nBranching run DAG, drafts,\nCurios/Equations & daily seeds"]
        BETRAYENG["ef-pvpve-betrayal-engine\nLive 2-4p raid, Trashy Raccoon\n1v3 betrayal & conserved payouts"]
        METAPROG["ef-meta-progression\nRanked ladder, Ascension A0-A20,\ncosmetics & tamper-evident v2 save"]
        CARDFACT["ef-mtg-card-factory\n12-family universal card compiler\n& prioritized outlier worklist"]
        VPLAN["ef-render-viewport-plan\nMulti-platform frame-graph DAG\n& anti-moire hosiery optical pass"]
        EXTQA["ef-qa-corpus-extended\n11-axis extended QA soak\n& fail-closed readiness scorecard"]
        GPUBRIDGE["ef-viewport-wgpu-bridge\nCompiled pass descriptors &\n48 B hosiery uniform blocks"]
        SETING["ef-set-ingest-cli\nResumable multi-set ingest,\nratchet & LFS OID dedup"]
        SPECBC["ef-spectator-broadcast-ui\nDelayed caster overlay, 10_000 bps\nwin-prob & clip bookmark reel"]
        CLIENTLOOP["ef-live-client-loop\n10-screen client FSM, pause/resume,\nreconnect & 8-mode smoke driver"]
        STAGEPLAY["ef-stage3d-theater-player\nSynchronized act playback, visemes,\nSpoiler Firewall & 0 ms skip"]
        CMDAIPLAY["ef-commander-ai-playtest\n24-pod seeded 4p Commander AI,\n10_000 bps fairness & replay parity"]
        HSREXP["ef-hsr-planar-expansion\n+60 HSR planar cards (BLB/XZA/AMC/AEC),\n416 unique IDs & Spoiler Firewall"]
        NETSYNC["ef-net-session-sync\nDelta-snapshot sync, per-seat redaction,\nreconnect catch-up & desync recovery"]
        TELEMHUD["ef-arena-telemetry-hud\n5 color-vision profiles, WCAG contrast,\nAccessKit narration & 1,000-token LOD"]
        GPUARENA["ef-gpu-arena-verifier\nGPU slab/ring allocator, VRAM caps,\n48 B hosiery align & 300-frame soak"]
        FORMAL["ef-formal-proofs\n10 engine/net/UI invariant models\n& 19 bounded Kani proofs (26 total)"]
        LOOM["ef-loom-concurrency\nLock-free & async Loom 0.7 primitives\n(12 models / 7 async, 0 unsafe)"]
        SHADERS["ef-shader-lab\n9 WGSL naga 30.0.2 validators,\n48 B hosiery & 64 B reservoir ABI"]
        FRONTIER["ef-neural-render-frontier\nTTB-DVSM O(1), DiffusionRenderer,\nLSS hair/hosiery & coop-vec BRDF"]
        VGEOM["ef-virtual-geometry\nMeshlet DAG, <=1 px SSE cut,\nskinned assemblies & 64 KB pool"]
        STREAM["ef-asset-streaming\nSparse VT, 5 async I/O backends,\nupload caps & fence-pinned LRU"]
        SOLARI["ef-solari-lighting\nSolari 0.20 policy, dual-TLAS audit,\nPSR/hosiery, 2D CDF & VRPT"]
        ECSVER["ef-ecs-verifier\nStatic archetype ECS conflict\n& wave-plan verifier"]
        GPUSWARM["ef-gpu-ecs-swarms\nGPU-resident SoA sub-ECS,\nping-pong & 48 B FrameStatGpu"]
        FULLRULES["ef-mtg-full-rules-audit\nCR 613/614-616/727 audit\n& 112 stress fixtures"]
        PLAYSLICE["ef-arena-playable-slice\nPlayable Bevy ECS slice,\n1,000-token swarm & WCAG"]
        CAMPCOMP["ef-hsr-story-campaign-complete\n7 Books + 16 Novellas (51 acts),\n416 cards & Spoiler Firewall"]
        PLAYSHELL["ef-playable-shell\n6-mode launcher, SaveProfileV1\n& unified WCAG input routing"]
        INTERDUEL["ef-interactive-duel\n6-mode interactive session,\nreplays & --play-mode CLI"]
        NETTRANS["ef-net-transport\nEFNT framed 4p Commander/PvPvE,\nreconnect catch-up & chaos soak"]
        AUDIOBR["ef-audio-playback-bridge\nHOYO-MiX crossfade, -6 dB duck,\n24 kHz WAV & Commercial fallback"]
        CATSCALE["ef-mtg-catalog-scale\n28k-card AtomicCards audit,\n23 layouts & coverage ratchet"]
        RELPACK["ef-release-packager\n4-platform bundle manifests,\nSHA-256 & CycloneDX 1.5 SBOM"]
        RUNNER["ef-desktop-wasm-runner\n5-profile desktop & Wasm\n(/elysianfields) smoke runner"]
        AIDIR["ef-live-ai-director\n5-tier bounded tactical AI\n& explainable decision traces"]
        DRAFTSEAL["ef-draft-sealed-engine\n8p Booster Draft, 6-pack Sealed\n& HSR Planar Expansion draft"]
        RANKEDOPS["ef-ranked-season-ops\nGlicko-2 ladder, 4p zero-sum,\nmatchmaking & telemetry ops"]
        STUDIOBRIDGE["ef-studio-cli-bridge\nclap 4.6 7-cmd workflow bridge\n& signed rollback manifests"]
        DECKHARV["ef-commander-deck-harvester\nMoxfield/Archidekt/EDHREC\n& Spellbook offline parser"]
        XMAGEOR["ef-xmage-log-oracle\nXMage Java DSL & Forge/MTGO\nCockatrice log diff oracle"]
        CMDCORPUS["ef-commander-full-corpus\n28k set-cover (57 4p pods)\n& 364/364 pairwise t=2"]
        PODSRV["ef-multiplayer-pod-server\n4-6p pod server, clocks,\nreconnect & redaction"]
        SPATAUD["ef-spatial-audio-director\n3D VBAP 5.1 / ITD mixer,\nducking & WAV export"]
        REPLAYFMT["ef-replay-theater-format\nEFRP archive, O(log K) seek,\nredaction & commentary"]
        UPSCALER["ef-upscaler-framegen-bridge\n7 backends, Halton (2,3) jitter,\nReSTIR-off & latency budgets"]
        VRMSUMMON["ef-vrm-summon-rig-bridge\nSpring-bones, 7 hosiery/4 foil,\nStage3D timeline & 0 ms skip"]
        ORACOMP["ef-oracle-rule-compiler\nTyped IR & CR citations,\n168 cards / 283 clauses"]
        CHAOSSIM["ef-commander-chaos-simulator\n1,000-pod SplitMix64 sim,\n0 violations & 5 bridges"]
        TABLEHUD["ef-tabletop-hud-ux\n1,024-token grouping, auto-tap,\nLIFO stack & priority hints"]
        TUTCOACH["ef-tutorial-campaign-coach\n5 lessons / 20 steps, 4-tier\nhints, undo & save sync"]
        CORPBR["ef-corpus-ingestor-bridge\n5-source SHA-256 bundle,\ntamper/network & diff guard"]
        HSRMD["ef-hsrmd-stage-compiler\nDual-format HSR-MD, 13 tags,\nSpoiler Firewall & 0 ms skip"]
        CASTEXP["ef-audiobook-cast-export\nStudioSnapshotV1, narrator lock,\nlicensing gate & SHA-256"]
        GENREBR["ef-inscryption-genre-bridge\n6-node matrix, rollback &\ndormant Clinic isolation"]
        HOLODIR["ef-holo-summon-director\n5 tiers x 3 pace modes, rails,\nsafe zones & 0 ms skip parity"]
        BOARDCLAR["ef-board-clarity-governor\n1,024+ hitboxes, WCAG halos,\n4p arrows & <= 600 ms storm"]
        SUBGAME["ef-recursive-subgame-engine\nCR 727 depth 0..=4, 4p scopes,\nwish boundary & life halving"]
        LAYERDEP["ef-layer-dependency-solver\nCR 613.1-613.11 & 613.8 cycles,\n15 judge stress fixtures"]
        PERMMAT["ef-commander-permutation-matrix\n12 axes (66/132 t=2, 24 t=3),\n3 oracles & monotonic ratchet"]
        DUEQ["ef-divergent-universe-equations\n12-Path equations, curios,\noccurrences & Ascension A0-A20"]
        CWMKT["ef-currency-wars-market\nConserved integer GoldLedger,\nStar-Merge, Bonds & 4p auction"]
        RACDIR["ef-raccoon-betrayal-director\n1v3 Heel-Turn director, redaction\n& 200-raid fairness soak"]
        TRIAD["ef-diff-triad-harness\n3-domain diff runner\n(render, gameplay, GUI/A11y)"]
        RELGATE["ef-live-release-gate\nFail-closed release scorecard\n(FV6, 28k corpus, SBOM, voice)"]
        MCP["ef-engine-mcp\nef-cli & stdio JSON-RPC 2.0\nMCP server (158 typed tools)"]
    end

    subgraph Presentation["Bevy 0.20.1 ECS Presentation, Physics, Replication, Renderer, GPU Compute & App Layer (14 Crates)"]
        SHELL["ef-game-shell\nMode FSM, AccessKit bridge,\nheadless ECS shell"]
        TABLETOP["ef-tabletop-3d\navian3d 0.8.0 card slabs,\nhand fan, arcs & pulses"]
        BEVY3D["ef-bevy-table-3d\nHeadless Bevy 0.20.1 3D runtime,\n150 ms clarity & 4p camera pan"]
        NETCMD["ef-net-commander\nbevy_replicon 0.45.11 server,\n4p hidden-info & PvPvE sync"]
        VFX["ef-vfx-summon\nWGSL summon shaders, palettes\n& boss-phase audio crossfade"]
        VRMSTAGE["ef-vrm-stage\nVRM expression rig driver\n& loopback Voicebox bridge"]
        ROGUEUI["ef-roguelike-ui\nDU, Currency Wars & PvPvE\nUI presenter + AccessKit"]
        BEVYREND["ef-bevy-renderer\n6-node Bevy 0.20.1 RenderGraph,\nRTXDI 3.0 & DLSS-RR decorrelation"]
        GPUOFF["ef-gpu-offscreen\nwgpu 30.0.2 offscreen capture\n(6 scenes: 4+swarm+PSR, 0 leaks)"]
        GPUCLOTH["ef-gpu-cloth-hair-compute\nwgpu 30.0.2 Scenes 7 & 8\n(XPBD cloth + LSS hair, 0 leaks)"]
        GPUPT["ef-gpu-pathtrace-tabletop\nwgpu 30.0.2 Scenes 9 & 10\n(Tabletop + Hosiery II, 0 leaks)"]
        GPUHOLO["ef-gpu-holo-summon-render\nwgpu 30.0.2 Scene 11\n(Holo Summon + Foil, 0 leaks)"]
        WINBRIDGE["ef-live-window-bridge\nBevy 0.20.1 window bridge,\nAccessKit HUD & 5-device input"]
        APP["ef-game-app\n39-pillar vertical-slice app\n(--play-mode, --render-offscreen)"]
    end

    subgraph Dormant["Dormant Cartridge Boundary (feature/route-gated)"]
        CLINIC["ef-clinic-* / ef-mobile-*\n(decoupled product crates,\nzero dependency from game crates)"]
    end

    CR --> FULLRULES
    RULES --> FULLRULES
    SUBGAMES --> FULLRULES
    MECH --> FULLRULES
    TOURN --> FULLRULES
    EXTQA --> FULLRULES
    CLIENTLOOP --> PLAYSLICE
    TUTOR --> PLAYSLICE
    ARENATABLE --> PLAYSLICE
    TELEMHUD --> PLAYSLICE
    BEVY3D --> PLAYSLICE
    BEVYREND --> PLAYSLICE
    GPUSWARM --> PLAYSLICE
    ECSVER --> PLAYSLICE
    HSRSETS --> CAMPCOMP
    HSREXP --> CAMPCOMP
    STORYUX --> CAMPCOMP
    STAGEPLAY --> CAMPCOMP
    AUDIODIR --> CAMPCOMP
    VOICEBR --> CAMPCOMP
    VFXTIME --> CAMPCOMP
    PLAYSLICE --> PLAYSHELL
    CAMPCOMP --> PLAYSHELL
    STREAM --> PLAYSHELL
    METAPROG --> PLAYSHELL
    RUNENG --> PLAYSHELL
    BETRAYENG --> PLAYSHELL
    PLAYSHELL --> INTERDUEL
    INTERDUEL --> WINBRIDGE
    WINBRIDGE --> MCP
    WINBRIDGE --> APP
    NETTRANS --> MCP
    NETTRANS --> APP
    AUDIOBR --> MCP
    AUDIOBR --> APP
    PLAYSHELL --> MCP
    PLAYSHELL --> APP
    CR --> RULES
    CR --> TUTOR
    CR --> CARDS
    RULES --> TUTOR
    RULES --> STORY
    RULES --> ROGUELIKE
    RULES --> CURRENCY
    RULES --> POLITICS
    RULES --> CARDS
    RULES --> HSRSETS
    RULES --> ARENAUX
    CARDS --> ARENAUX
    TUTOR --> ARENAUX
    ROGUELIKE --> PVPVE
    CURRENCY --> PVPVE
    POLITICS --> PVPVE
    RULES --> PVPVE
    STAGE --> STORY
    ROGUELIKE --> QASOAK
    CURRENCY --> QASOAK
    STORY --> QASOAK
    POLITICS --> QASOAK
    HSRSETS --> QASOAK
    CARDS --> QASOAK
    RULES --> SHELL
    TUTOR --> SHELL
    STORY --> SHELL
    STAGE --> SHELL
    ROGUELIKE --> SHELL
    CURRENCY --> SHELL
    HSRSETS --> SHELL
    ARENAUX --> TABLETOP
    RULES --> TABLETOP
    TUTOR --> TABLETOP
    POLITICS --> NETCMD
    RULES --> NETCMD
    PVPVE --> NETCMD
    HSRSETS --> VFX
    STAGE --> VFX
    STAGE --> VRMSTAGE
    ROGUELIKE --> ROGUEUI
    CURRENCY --> ROGUEUI
    PVPVE --> ROGUEUI
    TUTOR --> ROGUEUI
    VFX --> ROGUEUI
    SHELL --> APP
    TABLETOP --> APP
    NETCMD --> APP
    VFX --> APP
    VRMSTAGE --> APP
    ROGUEUI -. "UI module link" .- APP
    CLOTHHAIR -. "120 Hz buffers\n(Tier 1–4 render)" .-> APP
    RULES --> SUBGAMES
    RULES --> ORACLE
    CARDS --> ORACLE
    SUBGAMES --> CORPUS
    ORACLE --> CORPUS
    POLITICS --> CORPUS
    CR --> CORPUS
    RULES --> SCENDSL
    SUBGAMES --> SCENDSL
    POLITICS --> SCENDSL
    RULES --> BOTAI
    POLITICS --> BOTAI
    CARDS --> BOTAI
    HSRSETS --> BOTAI
    RULES --> TOURN
    CORPUS --> TOURN
    POLITICS --> TOURN
    SCENDSL --> MCP
    BOTAI --> MCP
    TOURN --> MCP
    CR --> IMPORTER
    ORACLE --> IMPORTER
    CARDS --> IMPORTER
    HSRSETS --> IMPORTER
    CLOTHHAIR --> ASSETS
    STAGE --> ASSETS
    HSRSETS --> CARDASSETS
    ASSETS --> CARDASSETS
    CLOTHHAIR --> CARDASSETS
    VFX --> CARDASSETS
    CLOTHHAIR --> PATHTRACE
    CLOTHHAIR --> RIGANIM
    ASSETS --> RIGANIM
    STAGE --> RIGANIM
    PATHTRACE --> APP
    RIGANIM --> APP
    PATHTRACE --> DIFFRENDER
    CLOTHHAIR --> DIFFRENDER
    CARDASSETS --> DIFFRENDER
    RULES --> DIFFGAME
    SUBGAMES --> DIFFGAME
    POLITICS --> DIFFGAME
    ARENAUX --> DIFFGAME
    ROGUELIKE --> DIFFGAME
    CURRENCY --> DIFFGAME
    PVPVE --> DIFFGAME
    HSRSETS --> DIFFGAME
    SHELL --> DIFFGUI
    ARENAUX --> DIFFGUI
    TUTOR --> DIFFGUI
    STUDIO --> DIFFGUI
    DIFFRENDER --> MCP
    DIFFGAME --> MCP
    DIFFGUI --> MCP
    PATHTRACE --> MCP
    RIGANIM --> MCP
    CR --> MCP
    RULES --> MCP
    SUBGAMES --> MCP
    ORACLE --> MCP
    CORPUS --> MCP
    IMPORTER --> MCP
    ASSETS --> MCP
    CARDASSETS --> MCP
    HSRSETS --> MCP
    STUDIO --> MCP
    HSRSETS --> CAMPMETA
    STORY --> CAMPMETA
    STAGE --> CAMPMETA
    ROGUELIKE --> CAMPMETA
    PVPVE --> CAMPMETA
    HSRSETS --> BAKER
    CARDASSETS --> BAKER
    RIGANIM --> BAKER
    ASSETS --> BAKER
    CLOTHHAIR --> BAKER
    IMPORTER --> MTGBULK
    ORACLE --> MTGBULK
    IMPORTER --> LFSPUB
    DIFFRENDER --> GPUGOLD
    PATHTRACE --> GPUGOLD
    IMPORTER --> GPUGOLD
    CAMPMETA --> MCP
    BAKER --> MCP
    MTGBULK --> MCP
    LFSPUB --> MCP
    GPUGOLD --> MCP
    CAMPMETA --> APP
    BAKER --> APP
    MTGBULK --> APP
    LFSPUB --> APP
    GPUGOLD --> APP
    DECKBUILD --> MATCHCTRL
    ARENATABLE --> MATCHCTRL
    RULES --> MATCHCTRL
    BOTAI --> MATCHCTRL
    DECKBUILD --> MCP
    ARENATABLE --> MCP
    MATCHCTRL --> MCP
    DECKBUILD --> APP
    ARENATABLE --> APP
    MATCHCTRL --> APP
    ROGUELIKE --> RUNENG
    HSRSETS --> RUNENG
    MATCHCTRL --> RUNENG
    PVPVE --> BETRAYENG
    CURRENCY --> BETRAYENG
    CAMPMETA --> METAPROG
    DECKBUILD --> METAPROG
    RUNENG --> MCP
    BETRAYENG --> MCP
    METAPROG --> MCP
    CARDFACT --> MCP
    VPLAN --> MCP
    EXTQA --> MCP
    GPUBRIDGE --> MCP
    SETING --> MCP
    SPECBC --> MCP
    CLIENTLOOP --> MCP
    STAGEPLAY --> MCP
    CMDAIPLAY --> MCP
    HSREXP --> MCP
    NETSYNC --> MCP
    TELEMHUD --> MCP
    GPUARENA --> MCP
    FORMAL --> MCP
    LOOM --> MCP
    SHADERS --> MCP
    FRONTIER --> MCP
    VGEOM --> MCP
    STREAM --> MCP
    SOLARI --> MCP
    ECSVER --> MCP
    GPUSWARM --> MCP
    FULLRULES --> MCP
    PLAYSLICE --> MCP
    CAMPCOMP --> MCP
    BEVYREND --> MCP
    GPUOFF --> MCP
    RUNENG --> APP
    BETRAYENG --> APP
    METAPROG --> APP
    CARDFACT --> APP
    VPLAN --> APP
    EXTQA --> APP
    GPUBRIDGE --> APP
    SETING --> APP
    SPECBC --> APP
    CLIENTLOOP --> APP
    STAGEPLAY --> APP
    CMDAIPLAY --> APP
    HSREXP --> APP
    NETSYNC --> APP
    TELEMHUD --> APP
    GPUARENA --> APP
    FORMAL --> APP
    LOOM --> APP
    SHADERS --> APP
    FRONTIER --> APP
    VGEOM --> APP
    STREAM --> APP
    SOLARI --> APP
    ECSVER --> APP
    GPUSWARM --> APP
    FULLRULES --> APP
    PLAYSLICE --> APP
    CAMPCOMP --> APP
    BEVYREND --> APP
    GPUOFF --> APP
    CLOTHHAIR --> SHADERS
    VFX --> SHADERS
    PATHTRACE --> SHADERS
    VPLAN --> SHADERS
    GPUBRIDGE --> SHADERS
    BAKER --> FRONTIER
    CLOTHHAIR --> FRONTIER
    PATHTRACE --> FRONTIER
    SHADERS --> FRONTIER
    GPUBRIDGE --> FRONTIER
    GPUARENA --> VGEOM
    FRONTIER --> VGEOM
    VPLAN --> STREAM
    CLOTHHAIR --> SOLARI
    GPUARENA --> SOLARI
    FRONTIER --> SOLARI
    VPLAN --> SOLARI
    SHADERS --> SOLARI
    VGEOM --> SOLARI
    BEVY3D --> BEVYREND
    BEVYREND --> ECSVER
    CLIENTLOOP --> ECSVER
    CLOTHHAIR --> GPUSWARM
    GPUARENA --> GPUSWARM
    SHADERS --> GPUSWARM
    GPUARENA --> BEVYREND
    PATHTRACE --> BEVYREND
    VPLAN --> BEVYREND
    GPUBRIDGE --> BEVYREND
    SHADERS --> GPUOFF
    DIFFRENDER --> GPUOFF
    GPUGOLD --> GPUOFF
    GPUARENA --> GPUOFF
    VPLAN --> GPUOFF
    GPUBRIDGE --> GPUOFF
    PATHTRACE --> GPUARENA
    VPLAN --> GPUARENA
    GPUBRIDGE --> GPUARENA
    RULES --> FORMAL
    MATCHCTRL --> FORMAL
    HSRSETS --> HSREXP
    CARDFACT --> HSREXP
    CARDS --> HSREXP
    LOBBY --> NETSYNC
    MATCHCTRL --> NETSYNC
    NETCMD --> NETSYNC
    SPECBC --> NETSYNC
    ARENATABLE --> TELEMHUD
    BEVY3D --> TELEMHUD
    CLIENTLOOP --> TELEMHUD
    TUTOR --> TELEMHUD
    LOBBY --> CLIENTLOOP
    MATCHCTRL --> CLIENTLOOP
    METAPROG --> CLIENTLOOP
    DECKBUILD --> CLIENTLOOP
    BETRAYENG --> CLIENTLOOP
    RUNENG --> CLIENTLOOP
    SPECBC --> CLIENTLOOP
    STORYUX --> CLIENTLOOP
    AUDIODIR --> STAGEPLAY
    STAGE --> STAGEPLAY
    VFXTIME --> STAGEPLAY
    VOICEBR --> STAGEPLAY
    LOBBY --> CMDAIPLAY
    MATCHCTRL --> CMDAIPLAY
    BOTAI --> CMDAIPLAY
    MECH --> CMDAIPLAY
    RULES --> CMDAIPLAY
    TOURN --> CMDAIPLAY
    Dormant -. "inactive feature gate only" .- Presentation
```

### 2.1 Technology Stack (Client Runtime)

| Layer | Crate / Technology | Role | Target Notes |
| --- | --- | --- | --- |
| Engine & ECS | `Bevy 0.20.1` (`default-features = false`, explicit feature sets) | Entity Component System, scheduling, PBR/path-traced rendering (`bevy_solari 0.20.1` Tier 1+), asset pipeline, scene graph | Native (`vulkan`/`metal`/`dx12`) + `wasm32` (`webgpu`/`webgl2`); see [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md) |
| Physics & Secondary Motion | `avian3d 0.8.0` + `ef-cloth-hair-sim` | Card deal/hover/slam springs, grave/exile stacks, tabletop dice/tokens, plus `120 Hz` XPBD Cosserat hair, garment cloth & hosiery simulation | Deterministic fixed timestep decoupled from render FPS; see [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md) |
| Multiplayer Replication | `bevy_replicon 0.45.11` | Server-authoritative entity/state replication, per-client visibility filtering, typed client commands | Native UDP/WebTransport + `wasm32` WebSocket/WebTransport transport |
| Accessibility | `AccessKit 0.24.1` | Semantic UI tree for hand, battlefield, stack rail, priority controls, roguelike/Currency Wars panels, card oracle text, and stage subtitles | Full keyboard & screen-reader parity alongside 3D mouse/touch gestures |
| Rules, Domain & Tooling (82 Pure-Rust Crates) | `ef-mtg-cr`, `ef-mtg-rules`, `ef-mtg-tutorial`, `ef-story-duel`, `ef-stage3d-core`, `ef-roguelike-core`, `ef-currency-wars`, `ef-roguelike-pvpve`, `ef-roguelike-run-engine`, `ef-pvpve-betrayal-engine`, `ef-meta-progression`, `ef-mtg-card-factory`, `ef-render-viewport-plan`, `ef-qa-corpus-extended`, `ef-viewport-wgpu-bridge`, `ef-set-ingest-cli`, `ef-spectator-broadcast-ui`, `ef-live-client-loop`, `ef-stage3d-theater-player`, `ef-commander-ai-playtest`, `ef-hsr-planar-expansion`, `ef-net-session-sync`, `ef-net-transport`, `ef-arena-telemetry-hud`, `ef-gpu-arena-verifier`, `ef-formal-proofs`, `ef-loom-concurrency`, `ef-shader-lab`, `ef-neural-render-frontier`, `ef-virtual-geometry`, `ef-asset-streaming`, `ef-solari-lighting`, `ef-ecs-verifier`, `ef-gpu-ecs-swarms`, `ef-mtg-full-rules-audit`, `ef-arena-playable-slice`, `ef-hsr-story-campaign-complete`, `ef-playable-shell`, `ef-interactive-duel`, `ef-audio-playback-bridge`, `ef-mtg-catalog-scale`, `ef-release-packager`, `ef-desktop-wasm-runner`, `ef-live-ai-director`, `ef-draft-sealed-engine`, `ef-ranked-season-ops`, `ef-mtg-politics`, `ef-mtg-cards`, `ef-hsr-sets`, `ef-arena-ux`, `ef-qa-soak`, `ef-cloth-hair-sim`, `ef-render-pathtrace`, `ef-rig-anim`, `ef-mtg-subgames`, `ef-mtg-oracle`, `ef-mtg-corpus`, `ef-mtg-scenario-dsl`, `ef-mtg-bot-ai`, `ef-mtg-tournament`, `ef-mtg-deckbuilder`, `ef-arena-table-ux`, `ef-match-controller`, `ef-mtg-mechanics`, `ef-commander-lobby`, `ef-story-campaign-ux`, `ef-audio-director`, `ef-voice-cast-bridge`, `ef-vfx-timeline`, `ef-mtg-importer`, `ef-mtg-bulk`, `ef-lfs-publisher`, `ef-asset-pipeline`, `ef-card-assets`, `ef-asset-baker`, `ef-scene-studio`, `ef-diff-render`, `ef-diff-gameplay`, `ef-diff-gui`, `ef-gpu-golden`, `ef-campaign-meta`, `ef-engine-mcp` | Pure-Rust, `serde` + `serde_json` + `thiserror`, zero GPU/OS dependencies (`ef-diff-gui` runs headless Bevy `0.20.1` + `AccessKit`; `ef-shader-lab` uses `naga 30.0.2` offline) | Compiles identically on host, server, and `wasm32` (CLI/MCP binaries target host) |
| ECS Presentation, Renderer & App (11 Crates) | `ef-game-shell`, `ef-tabletop-3d`, `ef-bevy-table-3d`, `ef-net-commander`, `ef-vfx-summon`, `ef-vrm-stage`, `ef-roguelike-ui`, `ef-bevy-renderer`, `ef-gpu-offscreen`, `ef-live-window-bridge`, `ef-game-app` | Bevy `0.20.1` shell, tabletop physics, Bevy 3D tabletop runtime, hidden-info multiplayer, WGSL summon VFX, VRM stage theater, roguelike UI presenter, live 6-node `EfRenderGraph`/RTXDI 3.0 renderer plugin, 6-scene offscreen compute & hosiery PSR capture harness, live Bevy `0.20.1` window bridge (`AccessKit 0.24.1` + 5-device input + `0 ms` skip), and **28-pillar** runnable vertical-slice binary (`--play-mode`, `--script`, `--render-offscreen`) | Default features remain headless (`ef-gpu-offscreen` gracefully falls back to CPU/WebGPU contract); `ef-game-app/native-window` gates native GPU/window backends |

### 2.2 Complete 95-Crate Game Inventory

| # | Crate | Layer | Key Dependencies / Scope |
| --- | --- | --- | --- |
| 1 | `ef-mtg-cr` | Headless Domain | Official `MagicCompRules-20261106.txt` parser & query index |
| 2 | `ef-mtg-rules` | Headless Domain | Deterministic MTG + Commander kernel, CR 500–514/603/613/704.5/903 |
| 3 | `ef-mtg-tutorial` | Headless Domain | 4-tier `GuidanceLevel`, 5-lesson curriculum, hesitation director |
| 4 | `ef-story-duel` | Headless Domain | Story encounters, 4-player Commander pod orchestrator, bot AI |
| 5 | `ef-stage3d-core` | Headless Domain | `Stage3dAct` v1.0 schema, Spoiler Firewall, ARKit-to-VRM mapper |
| 6 | `ef-roguelike-core` | Headless Domain | 3-plane Divergent & Simulated Universe DAG, Equations, Boons |
| 7 | `ef-currency-wars` | Headless Domain | Gold economy, lockable shop, `1★–3★` Star-Merge, Bonds, synthesis |
| 8 | `ef-roguelike-pvpve` | Headless Domain | Co-op defection, Trashy Raccoon rummaging, suspicion redaction, heist wins |
| 9 | `ef-mtg-politics` | Headless Domain | `Goad`, `Monarch`, `Initiative`, `Voting`, `Deals`, Fog-of-War redaction |
| 10 | `ef-mtg-cards` | Headless Domain | Typed `CardBlueprint` AST, offline MTGJSON importer, evergreen staples |
| 11 | `ef-hsr-sets` | Headless Domain | HSR Paths, Weakness Break, Ultimates, Boss Sagas, **356 full-descriptor cards** (`PEN` 246 + `PE2` 30 + `XLU` 20 + `AMP` 20 + `HSS` 20 + `JVI` 20) + 37 core catalog specs |
| 12 | `ef-arena-ux` | Headless UX | Auto-tapper preview, priority stops, stack/combat previews, tooltips |
| 13 | `ef-qa-soak` | Headless QA | 1,000-game deterministic soak harness (`< 2 s` Tier 0 CI gate) |
| 14 | `ef-cloth-hair-sim` | Headless Physics/Optics | `120 Hz` XPBD Cosserat hair, panel garment cloth, strain-coupled hosiery optics |
| 15 | `ef-game-shell` | ECS Presentation | Headless `Bevy 0.20.1` mode FSM, command/snapshot boundary, `AccessKit 0.24.1` |
| 16 | `ef-tabletop-3d` | ECS Presentation | `avian3d 0.8.0` card slabs, symmetric hand fan, Bezier arcs, highlight pulses |
| 17 | `ef-net-commander` | ECS Networking | `bevy_replicon 0.45.11` authoritative server, 4p hidden-info & PvPvE sync |
| 18 | `ef-vfx-summon` | ECS VFX / Audio | WGSL summon shaders, 10 Path/7 Element palettes, boss-phase crossfade director |
| 19 | `ef-vrm-stage` | ECS Stage / Audio | VRM expression rig driver, camera shots, loopback-guarded Voicebox bridge |
| 20 | `ef-roguelike-ui` | ECS UI Presenter | Divergent Universe, Currency Wars & PvPvE view-models + `AccessKit 0.24.1` |
| 21 | `ef-game-app` | Application Binary | **39-pillar** runnable vertical-slice app; declarative `clap 4.6` CLI (`--play-mode`, `--script`, `--render-offscreen`); `native-window` feature gates GPU/window backends |
| 22 | `ef-mtg-subgames` | Headless Domain | CR 727 recursive subgames, CR 613.8 dependency solver, CR 614/616 DAG, CR 601.2f/605 casting |
| 23 | `ef-mtg-oracle` | Headless Domain | 23 official card layouts, deterministic Oracle-to-IR compiler, 26 wild showcase cards |
| 24 | `ef-mtg-corpus` | Headless QA | 6 multiplayer format harnesses, 20 Judge Scenarios, deterministic 120-game corpus & FNV-1a hash |
| 25 | `ef-asset-pipeline` | Headless Tooling | glTF/VRM skinning validation, PoT atlas packing, PBR/hosiery sidecars, audio gate & Craft plans |
| 26 | `ef-scene-studio` | Headless Studio | `EfSceneDoc` validator/digest, bounded Undo/Redo stack, transform gizmos (`translate`/`rotate`/`scale` + grid snap), hierarchy inspector & `SceneScriptGraph` DAG |
| 27 | `ef-engine-mcp` | Headless CLI / MCP | Unified declarative `clap 4.6` `ef-cli` developer CLI and stdio JSON-RPC 2.0 `ef-engine-mcp` server (**158 typed tools**, **137/137 CI verify gates**) |
| 28 | `ef-card-assets` | Headless Tooling | Pure-Rust 2D (`SVG`/`PNG`/PoT atlas), 3D (glTF 2.0 `.glb` slabs & 5-bone summon rigs + hosiery sidecars), Audio (PCM `.wav`) & `PEN` 246-card bridge |
| 29 | `ef-mtg-importer` | Headless Tooling | 4-format offline MTG/HSR set importer, 3-tier rule synthesizer, sharded `SwarmWorklist` planner, Rust codegen & Git-LFS auditor |
| 30 | `ef-render-pathtrace` | Headless Rendering | Hardware tier selection (`Tier0`–`Tier4`), pluggable upscalers/SVGF, ReSTIR DI/GI/PT + NRC sim, BVH ray query, energy-conserving hosiery bounce & frame/VRAM budget audits |
| 31 | `ef-rig-anim` | Headless Animation | 19-bone humanoid VRM/glTF skeleton FK solver, proportion-scaled motion retargeter, root-motion extractor, quaternion blend tree, 8 cloth-collider capsules & Stage3D beat clip builder |
| 32 | `ef-diff-render` | Headless QA / Rendering | Cross-tier differential rendering suite (4 canonical optical scenes), sRGB/linear/OKLab color math, PSNR/SSIM/Sobel-OKLab metrics, HDR NaN/Inf check & diff-heatmap PNG emission |
| 33 | `ef-diff-gameplay` | Headless QA / Rules | 5 independent differential gameplay/rules/net oracles, RFC 6901 JSON-pointer divergence tracer & deterministic SplitMix64 differential fuzzer |
| 34 | `ef-diff-gui` | Headless QA / GUI | 4 canonical headless Bevy `0.20.1` + `AccessKit 0.24.1` interaction replay scenarios, guidance-tier matrix check, `a11y_audit` & clinic-isolation verification |
| 35 | `ef-campaign-meta` | Headless Campaign | Astral Express Parlor Car hub (6 stations, clinic `DormantDecoupled`), 6-world / 23-volume / 51-act progression DAG, 5 Trailblazer aspects, Spoiler Firewall & FNV-1a checksummed save persistence |
| 36 | `ef-asset-baker` | Headless Production Ops | Layered key-art PNGs + PBR foil maps, validated 19-bone VRM glTF 2.0 `.glb` rigs (8 collider capsules + hosiery sidecars), and offline 24 kHz Voicebox `.wav` line packs across all **356 expanded HSR cards** |
| 37 | `ef-mtg-bulk` | Headless Production Ops | Chunked bulk MTGJSON `AtomicCards` campaign runner, 100-card archetype benchmark corpus, synthetic scale generator, monotonic coverage ratchet & disjoint swarm lane sharding |
| 38 | `ef-lfs-publisher` | Headless Production Ops | Fail-closed Git-LFS staging promoter, content-addressed `CdnPackIndex`, zero-duplicate `LfsDeltaPlan` & injection-proof argv-only `git lfs` `LfsUploadPlan` (zero shell exec, zero auto-push) |
| 39 | `ef-gpu-golden` | Headless QA / Rendering | Multi-backend GPU golden capture specs (`VulkanRayQuery`, `Dx12Dxr12`, `Metal34Rt`, `WebGpuCompute`, `SoftwareReference`), monotonic PSNR/SSIM/OKLab-Edge ratchet, NaN/Inf guard, heatmap PNGs & LFS audit |
| 40 | `ef-mtg-scenario-dsl` | Headless QA / Rules | Declarative `ScenarioBuilder` DSL, CR 104.4b mandatory loop guard, single-zone `ObjectId` conservation verifier, CR 800.4a cleanup & **40 executable tournament/judge scenarios (`TS-01`–`TS-40`)** |
| 41 | `ef-mtg-bot-ai` | Headless AI | Deterministic multiplayer threat assessment, **10 Commander/cEDH/HSR `DeckArchetype` profiles & blueprints**, CR 701.15 Goad compliance & instant-speed combo `HoldInteraction` policy |
| 42 | `ef-mtg-tournament` | Headless QA / Tournament | **14 tournament & multiplayer formats (`2p`–`6p`)**, deterministic Bo3 & 4p-pod Swiss pairing with `OMW%` (`0.33` floor) tiebreakers & **280-game validation corpus** |
| 43 | `ef-mtg-deckbuilder` | Headless Domain | MTGA/Commander decklist parser & lossless exporter, legality validator, query filter/analytics, atomic wildcard ledger, CR `103.5` London Mulligan & CR `100.4a` Bo3 sideboard swapper |
| 44 | `ef-arena-table-ux` | Headless UX / 3D Clarity | Beyond-Arena animated 3D card model budget allocator (`12` hero / `32` total), 1,000+ token clustering & split-on-interact, LIFO stack trigger compression, `ComboLoopBanner`, `TacticalClarityMode` ghost overlay & auto-filtered arrows |
| 45 | `ef-match-controller` | Headless Match Runtime | End-to-end interactive 1v1 Bo3 & 4p Commander session FSM, bot AI stepping, CR `800.4a` concede cleanup, bit-for-bit FNV-1a replay verification & 6-axis `evaluate_arena_parity_matrix()` |
| 46 | `ef-bevy-table-3d` | ECS Presentation | Headless Bevy `0.20.1` 3D tabletop runtime driving animated rig bindings, Path aura VFX queues, `150 ms` `TacticalFlatOverlay` convergence, damped 1v1/4p camera framing & live density budget telemetry ([`BEVY_3D_TABLETOP_RUNTIME.md`](./BEVY_3D_TABLETOP_RUNTIME.md)) |
| 47 | `ef-mtg-mechanics` | Headless Domain | Extended MTG CR modules: Planeswalkers (`306.5`/`704.5i`), Sagas (`714`/`704.5s`), Battles (`310`/`704.5v`), MDFCs/TDFCs (`712`), Auras/Equipment/Fortifications (`704.5m/n/p`), Legend Rule (`704.5j`) & alternate casting costs (`Flashback`, `Escape`, `Foretell`, `Adventure`, `Kicker`) |
| 48 | `ef-commander-lobby` | Headless Multiplayer | 2–6 player Commander room lifecycle, Rule 0 consensus voting, hidden-zone & delayed spectator redaction, turn rope/extension timers, muted/rate-limited HSR emotes & token-verified reconnect catch-up |
| 49 | `ef-story-campaign-ux` | Headless Campaign | 5-world guided HSR story encounters (`HSS`, `Jarilo-VI`, `Xianzhou Luofu`, `Penacony`, `Amphoreus`) unifying `MatchController`, adaptive `GuidanceLevel` tips, safe undo offers & single-fire Boss Phase 2 triggers across all **356 cards** |
| 50 | `ef-audio-director` | Headless Audio | Adaptive HOYO-MiX combat music state machine (9 states, beat-synced crossfades, Boss Phase 2 stinger), `-6.0 dB` SFX priority ducking envelope mixer & fail-closed `Commercial` / `NonCommercial` licensing gate ([`AUDIO_VFX_CHOREOGRAPHY.md`](./AUDIO_VFX_CHOREOGRAPHY.md)) |
| 51 | `ef-voice-cast-bridge` | Headless Voice | Offline 9-speaker Voicebox cast manifest & fail-fast resolver, OmniVoice/Qwen non-verbal performance tags, pronunciation lexicon overrides & monotonic subtitle timeline ([`AUDIO_VFX_CHOREOGRAPHY.md`](./AUDIO_VFX_CHOREOGRAPHY.md)) |
| 52 | `ef-vfx-timeline` | Headless VFX / Timeline | Synchronized 5-track keyframe choreography engine (`MythicEtbCutIn`, `PlaneswalkerUltimate`, `CommanderSummon`, `BossPhaseTwoTransition`, `TokenSwarmSurge`) across `Cinematic`, `FastTurbo` (`0.35x`) & `InstantTacticalSkip` (`0 ms` blocking) ([`AUDIO_VFX_CHOREOGRAPHY.md`](./AUDIO_VFX_CHOREOGRAPHY.md)) |
| 53 | `ef-roguelike-run-engine` | Headless Roguelike | Branching Divergent Universe run DAG, 1-of-3 HSR catalog drafts, Curios/Equations modifier bundling & deterministic Daily/Weekly FNV-1a seed verifier ([`ROGUELIKE_ENDGAME_AND_PVPVE.md`](./ROGUELIKE_ENDGAME_AND_PVPVE.md)) |
| 54 | `ef-pvpve-betrayal-engine` | Headless PvPvE | Live 2–4p Co-Op raid coordinator, constant-time Trashy Raccoon 1v3 betrayal gambit, vault heist & bounty escrow conservation across all 3 outcomes ([`ROGUELIKE_ENDGAME_AND_PVPVE.md`](./ROGUELIKE_ENDGAME_AND_PVPVE.md)) |
| 55 | `ef-meta-progression` | Headless Progression | Ranked ladder (`Iron`–`Mythic` + demotion shields), Ascension `A0`–`A20` cumulative modifiers, cosmetic/wildcard ledger & tamper-evident `v1`→`v2` migrated save envelopes ([`ROGUELIKE_ENDGAME_AND_PVPVE.md`](./ROGUELIKE_ENDGAME_AND_PVPVE.md)) |
| 56 | `ef-mtg-card-factory` | Headless Domain / Compiler | Automated universal card rules compiler bridging Oracle IR, importer, mechanics & subgames across **12 `MechanicBindingKind` families**, CR citations, Rust test skeletons & prioritized outlier worklist ([`UNIVERSAL_CARDS_AND_RENDER_PIPELINE.md`](./UNIVERSAL_CARDS_AND_RENDER_PIPELINE.md)) |
| 57 | `ef-render-viewport-plan` | Headless Rendering | Multi-platform viewport frame-graph planner (Desktop RT 10-pass, Mobile hybrid RT 8-pass, Browser WebGPU PBR 7-pass), DAG validator, budget audits & anti-moiré anisotropic hosiery optical pass spec ([`UNIVERSAL_CARDS_AND_RENDER_PIPELINE.md`](./UNIVERSAL_CARDS_AND_RENDER_PIPELINE.md)) |
| 58 | `ef-qa-corpus-extended` | Headless QA | Deterministic **11-axis** cross-subsystem end-to-end QA soak harness and fail-closed `ReleaseReadinessScorecard` ([`UNIVERSAL_CARDS_AND_RENDER_PIPELINE.md`](./UNIVERSAL_CARDS_AND_RENDER_PIPELINE.md)) |
| 59 | `ef-viewport-wgpu-bridge` | Headless Rendering | Compiled Desktop/Mobile/Browser render-pass descriptors, bind-group layouts, WebGPU resource compatibility gates & 48 B 16-byte-aligned `HosieryUniformBlock` packing |
| 60 | `ef-set-ingest-cli` | Headless Production Ops | Resumable multi-set offline ingestion orchestrator with digest-verified checkpoints, monotonic coverage ratchet enforcement & zero-duplicate LFS OID deduplication |
| 61 | `ef-spectator-broadcast-ui` | Headless Broadcast UX | Live tournament spectator & caster overlay HUD with strict delay-gated hand reveals, pure-integer `10_000` bps win-probability trendlines & chronological clip bookmark reel JSON export |
| 62 | `ef-live-client-loop` | Headless Client Runtime | Unified 10-screen client FSM, pause/resume/disconnect/reconnect lifecycle guards & deterministic 8-mode live session smoke driver |
| 63 | `ef-stage3d-theater-player` | Headless Stage3D Player | Synchronized Stage3D act playback timeline uniting adaptive music, voice casting, visemes, VFX choreography, Spoiler Firewall, fail-closed commercial audio gate & `0 ms` `SkipInstant` |
| 64 | `ef-commander-ai-playtest` | Headless QA / Playtest | Automated 24-pod seeded 4-player Commander AI fairness harness enforcing exact `10_000` bps win-rate conservation, CR 104.4b loop-guard reporting, zero hidden-zone leaks & replay determinism |
| 65 | `ef-hsr-planar-expansion` | Headless Domain / Cards | Extended **+60-card** HSR planar expansion (`BLB` 15 + `XZA` 15 + `AMC` 15 + `AEC` 15; **416 combined unique IDs** with base 356), monotonic book gates, strict Spoiler Firewall & `ef-mtg-card-factory` batch audit |
| 66 | `ef-net-session-sync` | Headless Multiplayer | Authoritative 4–6p Commander delta-snapshot sync coordinator with strictly monotonic `seq`, per-seat hidden-zone redaction, checkpoint + delta reconnect catch-up, desync checksum auto-recovery & delayed drop-in spectator gating |
| 67 | `ef-arena-telemetry-hud` | Headless UX / Accessibility | Beyond-Arena accessible match HUD across 5 color-vision profiles (WCAG AA `>= 450` / HighContrast AAA `>= 700`), unique non-color shape glyphs, priority-ordered AccessKit narration, 1,000-token clarity LOD draw-call budget & hesitation hint prioritizer |
| 68 | `ef-gpu-arena-verifier` | Headless Formal / GPU | `#![forbid(unsafe_code)]` fixed-budget slab/ring GPU resource lifetime verifier, multi-platform VRAM tier caps, 48 B / 16 B-aligned hosiery uniform checks, 300-frame zero-leak soak & 7 bounded Kani harnesses ([`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md)) |
| 69 | `ef-formal-proofs` | Headless Formal / Proofs | `#![forbid(unsafe_code)]` cross-layer formal invariant models (zone conservation, checked mana, Commander damage, loop/subgame guards, bounded client queue, redaction non-interference, UI history FSM, Spoiler Firewall, WCAG contrast) & 15 bounded Kani harnesses (22 workspace total) ([`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md)) |
| 70 | `ef-loom-concurrency` | Headless Formal / Concurrency | `#![forbid(unsafe_code)]` lock-free and async concurrency primitives (`GpuFrameRing`, `SeatCommandQueue`, `AssetResidencySlot`, `UiModeArbiter`, `DualTlasSwap`, `FencePinnedLruCache`) verified with Loom 0.7 (12 models / 7 async) & Miri ([`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md)) |
| 71 | `ef-shader-lab` | Headless Shader / ABI | `#![forbid(unsafe_code)]` `naga 30.0.2` validation, binding reflection, WGSL/SPIR-V/MSL cross-compilation across all **9 WGSL shaders** (4 existing + 5 lab), plus exact **48 B** `HosieryUniformBlock` and **64 B** `UnifiedPathReservoir` ABI checks ([`BEVY_LIVE_RENDERER_ARCHITECTURE.md`](./BEVY_LIVE_RENDERER_ARCHITECTURE.md)) |
| 72 | `ef-bevy-renderer` | ECS Renderer Plugin | `#![forbid(unsafe_code)]` Bevy `0.20.1` 6-node schedule-based `EfRenderGraph`, double-buffered zero-growth extraction, 300-frame timestamp profiler, RTXDI 3.0 `ReconnectionMode::Footprint`, reciprocal pairing & DLSS-RR auto-decorrelation ([`BEVY_LIVE_RENDERER_ARCHITECTURE.md`](./BEVY_LIVE_RENDERER_ARCHITECTURE.md)) |
| 73 | `ef-gpu-offscreen` | GPU Capture Harness | `#![forbid(unsafe_code)]` live `wgpu 30.0.2` offscreen compute harness across **6 live RTX 4090 scenes** (4 canonical 512×512 optical scenes + Scene 5 `1,024`-entity GPU-ECS swarm compute & 48 B `FrameStatGpu` + Scene 6 512×512 hosiery/foil PSR) with zero-leak staging arena verification & clean CPU/WebGPU fallbacks ([`BEVY_LIVE_RENDERER_ARCHITECTURE.md`](./BEVY_LIVE_RENDERER_ARCHITECTURE.md), [`INTERACTIVE_PLAYABLE_BUILD.md`](./INTERACTIVE_PLAYABLE_BUILD.md)) |
| 74 | `ef-neural-render-frontier` | Headless Neural Frontier | `#![forbid(unsafe_code)]` pure-Rust contracts for `TTB-DVSM` `O(1)` fast-weight novel-view synthesis (`kv_cache_bytes == 0`), *DiffusionRenderer* 5-channel inverse G-buffer & 4-preset forward relighting manifests, LSS hair/hosiery-cord ray intersection primitives, `8DNA` cooperative-vector neural BRDF MLPs & multi-layer reservoir splatting ([`NEURAL_RENDERING_FRONTIER_2026.md`](./NEURAL_RENDERING_FRONTIER_2026.md)) |
| 75 | `ef-virtual-geometry` | Headless Virtual Geometry | `#![forbid(unsafe_code)]` hierarchical meshlet DAG (`64`–`128` tris/cluster, bounding spheres, normal cones, monotonic error), `<= 1.0 px` SSE gap-free cut selector, skinned meshlet assemblies (`<= 32` bones/cluster), distance voxel / zero-KV-cache `TTB-DVSM` far-field bridge & `64 KB` demand-paged cluster residency pool backed by `ef-gpu-arena-verifier` ([`VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md`](./VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md)) |
| 76 | `ef-asset-streaming` | Headless Asset Streaming | `#![forbid(unsafe_code)]` sparse virtual-texture page table, `16x` anisotropic border validation (`border_px >= 4`), 5 async I/O backend descriptors (`NvmeIoUring`, `DirectStorageGpuDecomp`, `MetalFastResourceLoad`, `WebFetchRangeOpfs`, `OfflinePackArchive`), strict per-frame upload caps (`<= 4 MiB` Desktop, `<= 1.5 MiB` Mobile/WebGPU), fence-pinned LRU eviction & lifecycle FV hooks ([`VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md`](./VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md)) |
| 77 | `ef-solari-lighting` | Headless Lighting Policy | `#![forbid(unsafe_code)]` Solari `0.20` ReSTIR policy (`OffWithDlssRr45` default vs `UnifiedOptIn` / `DisabledMobileWebGpu`), dielectric specular boost, banned spatial radius halving, dual-TLAS zero-leak ping-pong audit, extended metal/dielectric/foil/hosiery PSR routing, hierarchical 2D envmap CDF NEE over upstream `bevy::light`, and exact-conserved VRPT ray budgeting linked to skinned meshlet clusters ([`SOLARI_020_LIGHTING_AND_PSR.md`](./SOLARI_020_LIGHTING_AND_PSR.md)) |
| 78 | `ef-ecs-verifier` | Headless Formal / ECS | `#![forbid(unsafe_code)]` static archetype ECS concurrent and residual dirty-set (`R ∩ D != ∅`) conflict verifier, deterministic wave partitioner with `SyncBarrier` insertion, modeled audits for 6-stage `EfRenderGraph` and 10-screen `ef-live-client-loop`, and upstream `bevy::ecs` execution probe ([`FORMAL_ECS_AND_GPU_SWARMS.md`](./FORMAL_ECS_AND_GPU_SWARMS.md)) |
| 79 | `ef-gpu-ecs-swarms` | Headless GPU Swarms | `#![forbid(unsafe_code)]` fixed-capacity SoA sub-ECS for `TokenSwarm`, `VfxAuraParticle`, `FoilBurstShard`, and `StrandProxy` populations with ping-pong compaction, dense generational entity indirection, 7-stage indirect dispatch schedule with zero-work skip, 48 B 16-byte-aligned `FrameStatGpu` ring buffer, and `ef-gpu-arena-verifier` zero-leak byte conservation ([`FORMAL_ECS_AND_GPU_SWARMS.md`](./FORMAL_ECS_AND_GPU_SWARMS.md)) |
| 80 | `ef-mtg-full-rules-audit` | Headless Rules Audit | `#![forbid(unsafe_code)]` CR 613 layers 1–7d, CR 614–616 replacement/prevention ordering, CR 727 recursive subgame nesting, CR 104.4b loop-guard audit & **112 deterministic tournament/Commander stress fixtures** ([`PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md`](./PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md)) |
| 81 | `ef-arena-playable-slice` | Headless Playable Slice | `#![forbid(unsafe_code)]` live headless Bevy `0.20.1` playable session (onboarding → tutorial → match → victory/rematch), 1,000-token GPU swarm clarity bridge across 5 WCAG profiles & 3D summons, plus 15-system `ef-ecs-verifier` schedule audit ([`PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md`](./PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md)) |
| 82 | `ef-hsr-story-campaign-complete` | Headless Story Campaign | `#![forbid(unsafe_code)]` complete Book 1–5B (`v1.0`–`v4.8`) campaign uniting **7 Main Books (35 acts) + 16 Novellas (16 acts) = 51 stage-play acts**, **416 unique planar cards**, book-indexed Spoiler Firewall, replayability, `0 ms` theater skip & fail-closed Commercial voice gate ([`PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md`](./PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md)) |
| 83 | `ef-playable-shell` | Headless Playable Shell | `#![forbid(unsafe_code)]` `wasm32`-clean 6-mode interactive launcher shell, versioned checksummed `SaveProfileV1` with atomic backup recovery, Desktop (`<= 4 MiB/frame`) & Mobile/WebGPU (`<= 1.5 MiB/frame`) streaming budget gates, unified keyboard/gamepad/touch/WCAG input routing with `0 ms` skip & Theater Archive Spoiler Firewall ([`CLAP_CLI_AND_PLAYABLE_SHELL.md`](./CLAP_CLI_AND_PLAYABLE_SHELL.md)) |
| 84 | `ef-interactive-duel` | Headless Interactive Session | `#![forbid(unsafe_code)]` unified 6-mode turn-by-turn `InteractiveSession` (Tutorial, Story, 4p Commander, Roguelike, PvPvE, Stage3D), deterministic replay log, live guidance toggling, checksummed `SaveProfileV1` snapshots & `--play-mode` / `--script` CLI integration ([`INTERACTIVE_PLAYABLE_BUILD.md`](./INTERACTIVE_PLAYABLE_BUILD.md)) |
| 85 | `ef-live-window-bridge` | ECS Window Bridge | `#![forbid(unsafe_code)]` Bevy `0.20.1` plugin mounting `Tabletop3dRuntimePlugin` & `EfRendererPlugin`, `InteractiveSession -> WindowBridge` adapter, AccessKit `0.24.1` HUD tree snapshots, 5-device input routing (`0 ms` instant skip) & 4-platform deployment matrix ([`INTERACTIVE_PLAYABLE_BUILD.md`](./INTERACTIVE_PLAYABLE_BUILD.md)) |
| 86 | `ef-net-transport` | Headless Multiplayer | `#![forbid(unsafe_code)]` framed 4-client + authoritative-server Commander/PvPvE transport loop with `EFNT` codec, reconnect catch-up & SplitMix64 chaos soak |
| 87 | `ef-audio-playback-bridge` | Headless Audio | `#![forbid(unsafe_code)]` offline HOYO-MiX & Voicebox audio playback bridge with equal-power Phase 1→2 crossfade, `-6.0 dB` ducking, `24 kHz` stereo WAV export & fail-closed `Commercial` voice fallback |
| 88 | `ef-mtg-catalog-scale` | Headless Catalog Audit | `#![forbid(unsafe_code)]` 28,000-card 23-layout streaming MTGJSON catalog audit & monotonic coverage ratchet ([`RELEASE_PACKAGING_AND_28K_CATALOG.md`](./RELEASE_PACKAGING_AND_28K_CATALOG.md)) |
| 89 | `ef-release-packager` | Headless Release Ops | `#![forbid(unsafe_code)]` deterministic 4-platform release packaging with FIPS 180-4 SHA-256 checksums, path-traversal guards & CycloneDX 1.5 SPDX SBOM auditing ([`RELEASE_PACKAGING_AND_28K_CATALOG.md`](./RELEASE_PACKAGING_AND_28K_CATALOG.md)) |
| 90 | `ef-desktop-wasm-runner` | Headless Runner | `#![forbid(unsafe_code)]` unified 5-profile desktop & Wasm (`/elysianfields`) launch validator & smoke runner ([`RELEASE_PACKAGING_AND_28K_CATALOG.md`](./RELEASE_PACKAGING_AND_28K_CATALOG.md)) |
| 91 | `ef-live-ai-director` | Headless AI | `#![forbid(unsafe_code)]` `wasm32`-clean 5-tier tactical AI opponent director with bounded MCTS/beam lookahead, lethal detection, explainable decision traces, `InteractiveSession` Commander integration & 4-pod fairness check ([`DRAFT_LIVE_AI_AND_RANKED_OPS.md`](./DRAFT_LIVE_AI_AND_RANKED_OPS.md)) |
| 92 | `ef-draft-sealed-engine` | Headless Limited Engine | `#![forbid(unsafe_code)]` `wasm32`-clean deterministic 15-card booster collation, 8-player Booster Draft (L-R-L passing, wheeled cards, signal-reading & hate-drafting bots), 6-pack Sealed Pool & HSR Planar Expansion draft ([`DRAFT_LIVE_AI_AND_RANKED_OPS.md`](./DRAFT_LIVE_AI_AND_RANKED_OPS.md)) |
| 93 | `ef-ranked-season-ops` | Headless Ranked Ops | `#![forbid(unsafe_code)]` `wasm32`-clean deterministic Glicko-2 rating engine, 4p Commander zero-sum placements, promotion shields, soft season rollover, idempotent reward grants, checksummed save sync, widening matchmaking & offline telemetry rollups ([`DRAFT_LIVE_AI_AND_RANKED_OPS.md`](./DRAFT_LIVE_AI_AND_RANKED_OPS.md)) |
| 94 | `ef-gpu-cloth-hair-compute` | GPU Compute Harness | `#![forbid(unsafe_code)]` live `wgpu 30.0.2` / RTX 4090 Scenes 7 & 8 compute verification (`xpbd_cloth_solve.wgsl` 16×16 cloth patch & `lss_hair_strand_step.wgsl` 32×8 hair strands across 30 frames) with `naga 30.0.2` reflection, graceful `skipped_no_adapter` CPU fallback, zero NaN & zero leaked arena bytes ([`STUDIO_CLI_AND_RTX4090_CLOTH_HAIR.md`](./STUDIO_CLI_AND_RTX4090_CLOTH_HAIR.md)) |
| 95 | `ef-studio-cli-bridge` | Headless Studio CLI | `#![forbid(unsafe_code)]` declarative `clap 4.6` derive 7-subcommand workflow bridge unifying 7 studio crates (`ef-scene-studio`, `ef-asset-pipeline`, `ef-asset-baker`, `ef-rig-anim`, `ef-vfx-timeline`, `ef-audio-director`, `ef-card-assets`) with signed canonical manifests & reverse-order rollback ([`STUDIO_CLI_AND_RTX4090_CLOTH_HAIR.md`](./STUDIO_CLI_AND_RTX4090_CLOTH_HAIR.md)) |
| 96 | `ef-commander-deck-harvester` | Headless Deck Harvester | `#![forbid(unsafe_code)]` `wasm32`-clean offline parsers for Moxfield v2/v3, Archidekt, EDHREC average decks, and Commander Spellbook combo variants with SHA-256 provenance and `ef-mtg-deckbuilder` bridge ([`FULL_CARD_COMMANDER_CORPUS_AND_LOG_ORACLES.md`](./FULL_CARD_COMMANDER_CORPUS_AND_LOG_ORACLES.md)) |
| 97 | `ef-xmage-log-oracle` | Headless Differential Oracle | `#![forbid(unsafe_code)]` `wasm32`-clean XMage Java DSL transpiler (`ef-mtg-scenario-dsl`) and Card-Forge / MTGO / Cockatrice game log differential parity & first-divergence oracle ([`FULL_CARD_COMMANDER_CORPUS_AND_LOG_ORACLES.md`](./FULL_CARD_COMMANDER_CORPUS_AND_LOG_ORACLES.md)) |
| 98 | `ef-commander-full-corpus` | Headless Full-Card Corpus | `#![forbid(unsafe_code)]` `wasm32`-clean greedy set-cover generator (`28,000/28,000` unique cards in `57` legal 4-player Commander pods), `364/364` pairwise `t=2` interaction covering array, and monotonic `formal/commander-corpus-ratchet.json` enforcement ([`FULL_CARD_COMMANDER_CORPUS_AND_LOG_ORACLES.md`](./FULL_CARD_COMMANDER_CORPUS_AND_LOG_ORACLES.md)) |
| 99 | `ef-multiplayer-pod-server` | Headless Pod Server | `#![forbid(unsafe_code)]` `wasm32`-clean authoritative 4–6p Commander pod server with Rule-0 bracket locking, Fischer chess clocks & timeout strikes, constant-time resume tokens, reconnect catch-up/grace expiry, politics/duel bridging, FNV-1a directory audit digests & zero hidden-info leaks ([`MULTIPLAYER_POD_AUDIO_AND_REPLAY.md`](./MULTIPLAYER_POD_AUDIO_AND_REPLAY.md)) |
| 100 | `ef-spatial-audio-director` | Headless Spatial Audio | `#![forbid(unsafe_code)]` `wasm32`-clean 3D VBAP 5.1 surround + Woodworth ITD panning, Doppler-free Stage3D stability, equal-power boss-phase crossfades, `-6.0 dB` voice ducking, `24 kHz` stereo WAV export (`0` clipped/NaN) & fail-closed `Commercial` fallback to `Aha · Calibre narrator` ([`MULTIPLAYER_POD_AUDIO_AND_REPLAY.md`](./MULTIPLAYER_POD_AUDIO_AND_REPLAY.md)) |
| 101 | `ef-replay-theater-format` | Headless Replay Format | `#![forbid(unsafe_code)]` `wasm32`-clean self-verifying `EFRP` `ReplayArchiveV1` container with periodic keyframes, corruption & schema-version rejection, `O(log K)` keyframe seek parity across all ticks, view-scoped redaction, commentary markers & highlight reel export ([`MULTIPLAYER_POD_AUDIO_AND_REPLAY.md`](./MULTIPLAYER_POD_AUDIO_AND_REPLAY.md)) |
| 102 | `ef-oracle-rule-compiler` | Headless Rule Compiler | `#![forbid(unsafe_code)]` `wasm32`-clean deterministic Oracle text to typed IR compiler covering triggered, activated, CR 613 static layer, CR 614–616 replacement/prevention, modal, and X-cost templates anchored to CR citations with batch catalog-scale coverage auditing ([`ORACLE_COMPILER_CHAOS_SIM_AND_FV5.md`](./ORACLE_COMPILER_CHAOS_SIM_AND_FV5.md)) |
| 103 | `ef-commander-chaos-simulator` | Headless Chaos Simulator | `#![forbid(unsafe_code)]` `wasm32`-clean 1,000-pod SplitMix64 multiplayer Commander chaos simulator (`4p`/`5p Star`/`6p Grand Melee`, 7 stress scenarios, 8 strict runtime invariants, and live 5-crate bridge verification) ([`ORACLE_COMPILER_CHAOS_SIM_AND_FV5.md`](./ORACLE_COMPILER_CHAOS_SIM_AND_FV5.md)) |
| 104 | `ef-tabletop-hud-ux` | Headless Tabletop HUD UX | `#![forbid(unsafe_code)]` `wasm32`-clean 1,024-token lossless grouping (4 sub-buckets), zero-life-cost auto-tapper preview/override/undo, LIFO stack/priority hints, `ef-arena-telemetry-hud` WCAG contrast & `ef-interactive-duel` bridge ([`TABLETOP_UX_TUTORIAL_AND_CORPUS_BRIDGE.md`](./TABLETOP_UX_TUTORIAL_AND_CORPUS_BRIDGE.md)) |
| 105 | `ef-tutorial-campaign-coach` | Headless Tutorial Coach | `#![forbid(unsafe_code)]` `wasm32`-clean 5-lesson / 20-step progressive tutorial campaign coach with 4-tier adaptive hint escalation, unlimited zero-punishment undo digest parity, `97%` mastery tracking & checksummed `SaveProfileV1` sync ([`TABLETOP_UX_TUTORIAL_AND_CORPUS_BRIDGE.md`](./TABLETOP_UX_TUTORIAL_AND_CORPUS_BRIDGE.md)) |
| 106 | `ef-corpus-ingestor-bridge` | Headless Corpus Bridge | `#![forbid(unsafe_code)]` `wasm32`-clean 5-source offline SHA-256 bundle (`MTGJSON`, `Moxfield`, `Archidekt`, `EDHREC`, `XMage`), fail-closed tamper/network rejection, monotonic snapshot diff guard & bulk/scale/corpus metrics bridge ([`TABLETOP_UX_TUTORIAL_AND_CORPUS_BRIDGE.md`](./TABLETOP_UX_TUTORIAL_AND_CORPUS_BRIDGE.md)) |
| 107 | `ef-hsrmd-stage-compiler` | Headless Stage Compiler | `#![forbid(unsafe_code)]` `wasm32`-clean dual-format `HSR-MD` parser & Stage3D timeline compiler (`@dir` cues, 13 OmniVoice tags, boss phase markers, hash-based Spoiler Firewall, Commercial fallback & `0 ms` instant skip) ([`HSRMD_STAGE3D_AUDIOBOOK_AND_GENRE_BRIDGE.md`](./HSRMD_STAGE3D_AUDIOBOOK_AND_GENRE_BRIDGE.md)) |
| 108 | `ef-audiobook-cast-export` | Headless Audio Export | `#![forbid(unsafe_code)]` `wasm32`-clean `calibre-studio` `StudioSnapshotV1` exporter with locked `Aha · Calibre narrator` UUID, proper-noun pronunciation gap detection, HOYO-MiX boss-phase `StemTrack` cue sheets, FIPS 180-4 SHA-256 integrity & fail-closed Commercial/NonCommercial licensing gates ([`HSRMD_STAGE3D_AUDIOBOOK_AND_GENRE_BRIDGE.md`](./HSRMD_STAGE3D_AUDIOBOOK_AND_GENRE_BRIDGE.md)) |
| 109 | `ef-inscryption-genre-bridge` | Headless Genre Bridge | `#![forbid(unsafe_code)]` `wasm32`-clean Inscryption-style 6-node genre transition router (`16` legal / `20` blocked edges), FNV-1a sealed `RunContext`, `0 ms` skip transitions, atomic rollback, snapshot restore & dormant `ClinicMinigame` isolation across 5 bridged crate showcases ([`HSRMD_STAGE3D_AUDIOBOOK_AND_GENRE_BRIDGE.md`](./HSRMD_STAGE3D_AUDIOBOOK_AND_GENRE_BRIDGE.md)) |
| 110 | `ef-holo-summon-director` | Headless Summon Director | `#![forbid(unsafe_code)]` `wasm32`-clean Yu-Gi-Oh-style 3D holographic summon choreography (`5` tiers × `3` pace modes = `15` entries), Catmull-Rom camera rail splines with 65-sample safe-zone clearance audits, Boss Phase 2 transformations, hitstop/particle budgets & `0 ms` instant tactical skip bit-exact board parity ([`HOLO_SUMMON_AND_BOARD_CLARITY.md`](./HOLO_SUMMON_AND_BOARD_CLARITY.md)) |
| 111 | `ef-gpu-holo-summon-render` | GPU Compute / Render | `#![forbid(unsafe_code)]` live `wgpu 30.0.2` RTX 4090 **Scene 11** volumetric holographic summon silhouette, dual-layer sheer silk/fishnet hosiery anisotropy & iridescent foil pedestal compute pipeline validated via `ef-shader-lab` with CPU reference parity (`>= 40 dB` PSNR), zero NaN/leaks & graceful `skipped_no_adapter` CI fallback ([`HOLO_SUMMON_AND_BOARD_CLARITY.md`](./HOLO_SUMMON_AND_BOARD_CLARITY.md)) |
| 112 | `ef-board-clarity-governor` | Headless Clarity Governor | `#![forbid(unsafe_code)]` `wasm32`-clean dynamic board readability governor guaranteeing minimum hitboxes under `1,024+` token swarms, WCAG AA/AAA contrast halos across 5 color-vision profiles, 4-player stack/target arrow decluttering (`<= 6` visible), summon-silhouette occlusion clamping & `<= 600 ms` combo-storm compression with `0 ms` instant-skip parity ([`HOLO_SUMMON_AND_BOARD_CLARITY.md`](./HOLO_SUMMON_AND_BOARD_CLARITY.md)) |
| 113 | `ef-recursive-subgame-engine` | Headless Rules / Subgames | `#![forbid(unsafe_code)]` `wasm32`-clean deep nested **CR 727** recursive subgame stack (`depth 0..=4`, fail-closed depth-5 rejection), independent 4-player Commander tax/damage/zone/stack scopes, sideboard wish boundaries, exact parent-state digest restoration & rounded-up CR 727.4 life-halving return hooks ([`RECURSIVE_SUBGAMES_AND_PERMUTATION_CORPUS.md`](./RECURSIVE_SUBGAMES_AND_PERMUTATION_CORPUS.md)) |
| 114 | `ef-layer-dependency-solver` | Headless Rules / Layers | `#![forbid(unsafe_code)]` `wasm32`-clean full **CR 613.1–613.11** continuous-effect pipeline (Layers `1a`–`7e`, CDAs first, CR 613.10/613.11) with **CR 613.8** dynamic dependency evaluation, Tarjan sink-SCC cycle breaking via deterministic timestamp tiebreaks & `15` canonical judge stress fixture variants ([`RECURSIVE_SUBGAMES_AND_PERMUTATION_CORPUS.md`](./RECURSIVE_SUBGAMES_AND_PERMUTATION_CORPUS.md)) |
| 115 | `ef-commander-permutation-matrix` | Headless QA / Matrix | `#![forbid(unsafe_code)]` `wasm32`-clean cross-card wild-card interaction matrix spanning `12` rules axes (`66` unordered / `132` ordered `t=2` pairs + `24` targeted `t=3` triples across `4` politics submodes), XMage/Card-Forge/MTGO differential oracle parity, live `ef-commander-full-corpus` & `ef-xmage-log-oracle` bridges & monotonic `formal/permutation-corpus-ratchet.json` enforcement ([`RECURSIVE_SUBGAMES_AND_PERMUTATION_CORPUS.md`](./RECURSIVE_SUBGAMES_AND_PERMUTATION_CORPUS.md)) |
| 116 | `ef-divergent-universe-equations` | Headless Roguelike / Equations | `#![forbid(unsafe_code)]` `wasm32`-clean Slay-the-Spire × HSR Divergent Universe run-deck engine featuring 12-Path Equation synergies (`Tier1`–`Tier3`), Curios with break penalties, weighted branching Occurrences, SplitMix64 replay digest parity & Ascension `A0`–`A20` scaling ([`DIVERGENT_UNIVERSE_AND_RACCOON_PVPVE.md`](./DIVERGENT_UNIVERSE_AND_RACCOON_PVPVE.md)) |
| 117 | `ef-currency-wars-market` | Headless Economy / Auction | `#![forbid(unsafe_code)]` `wasm32`-clean zero-float shop, component synthesis, `1★ -> 2★ -> 3★` Star-Merge cascade, Bronze/Silver/Gold faction Bonds, interest/streak income & 4-player blind auction market backed by a strictly conserved integer `GoldLedger` ([`DIVERGENT_UNIVERSE_AND_RACCOON_PVPVE.md`](./DIVERGENT_UNIVERSE_AND_RACCOON_PVPVE.md)) |
| 118 | `ef-raccoon-betrayal-director` | Headless PvPvE / Director | `#![forbid(unsafe_code)]` `wasm32`-clean real-time Co-Op vs Trashy Raccoon 1v3 betrayal director with hidden defection contracts, fog-of-war suspicion redaction, mid-boss Heel-Turn audio shift cues (`CoOpRaid -> HeelTurnBetrayal -> FinalHeist`), emergency votes, conserved payouts & deterministic 200-raid fairness soak ([`DIVERGENT_UNIVERSE_AND_RACCOON_PVPVE.md`](./DIVERGENT_UNIVERSE_AND_RACCOON_PVPVE.md)) |
| 119 | `ef-diff-triad-harness` | Headless QA / Differential | `#![forbid(unsafe_code)]` `wasm32`-clean unified 3-domain differential regression runner composing `ef-diff-render`, `ef-diff-gameplay`, and `ef-diff-gui` into a single fail-closed JSON report with per-domain regression delta counts and FNV-1a digest ([`FORMAL_RATCHET_VI_AND_RELEASE_GATE.md`](./FORMAL_RATCHET_VI_AND_RELEASE_GATE.md)) |
| 120 | `ef-live-release-gate` | Headless QA / Release | `#![forbid(unsafe_code)]` `wasm32`-clean end-to-end release readiness orchestrator aggregating monotonic surface floors (`>=39` pillars / `>=158` tools / `>=137` gates), Formal Proof Ratchet VI (`FV6`), 28,000-card corpus & pairwise `t=2` floors, 4-platform packaging SHA-256 & CycloneDX 1.5 SPDX SBOM verification, and fail-closed Commercial voice licensing into a signed `sha256+fnv1a64` scorecard ([`FORMAL_RATCHET_VI_AND_RELEASE_GATE.md`](./FORMAL_RATCHET_VI_AND_RELEASE_GATE.md)) |

---

## 3. Strict Headless vs. Client Separation

### 3.1 Headless Crates

- **`ef-mtg-cr`**: Parses `assets/rules/MagicCompRules-20261106.txt` (BOM- and CRLF-tolerant) into strongly typed `RuleNumber`, `RuleSection` (`100`–`900`), `RuleEntry` (with attached `Example:` blocks), glossary entries, and keyword ability/action indexes (`701`/`702`).
- **`ef-mtg-rules`**: Implements the deterministic state machine backed by CR citations:
  - Typed identifiers (`PlayerId`, `ObjectId`, `CardDefId`, `ZoneId`, `AbilityId`).
  - Bitmask `ColorIdentity`, exact `ManaSymbol` / `ManaCost` / `ManaPool` spending, and typed `ManaError`.
  - Ordered `ZoneKind` containers (`Library`, `Hand`, `Battlefield`, `Graveyard`, `Stack`, `Exile`, `Command`; ante intentionally omitted).
  - Exact CR 500–514 turn structure (`Phase` and `Step` enums across 12 distinct segments), `TurnOrder`, and APNAP `PriorityState`.
  - LIFO `Stack` for spells, activated abilities, and triggered abilities.
  - CR 903 Commander support: deck validation (1–2 eligible commanders, 100 cards, singleton with basic-land exception, color identity subset), escalating commander tax (`2 * casts`), and per-commander combat damage tracking (`>= 21` lethal threshold).
  - `GameState` with deterministic JSON snapshot/restore (`to_snapshot_json` / `from_snapshot_json`), pure `check_state_based_actions()` evaluation (CR 704.5), and `apply_sba()` execution.
- **`ef-mtg-tutorial`**: Headless progressive onboarding and adaptive coaching director (zero `bevy_render`/`wgpu` dependencies). Owns the live-switchable 4-tier `GuidanceLevel` policy, 5-lesson Herta Space Station curriculum, explainable CR-cited rejection cards, hesitation detection with typed `voice_cue_id` nudges, and `CheckpointStack` safe-rewind policy (detailed in [`TUTORIAL_AND_ONBOARDING.md`](./TUTORIAL_AND_ONBOARDING.md)).
- **`ef-story-duel`**: Headless single-player story encounter catalog, 4-player Commander pod orchestrator, and deterministic bot AI (zero `bevy_render`/`wgpu` dependencies). Bridges authoritative `ef-mtg-rules` encounters with `ef-stage3d-core` narrative cues.
- **`ef-stage3d-core`**: Consumes `Stage3dAct` v1.0 manifests (`*.stage3d.json`), enforces foreign-key/range/path-traversal/licensing/spoiler-firewall invariants, and deterministically maps beat moods, intensities, non-verbal tags, and ARKit blendshape hints to `VrmExpressionPose`.
- **`ef-roguelike-core`**: Headless 3-plane Divergent & Simulated Universe roguelike engine (zero `bevy_render`/`wgpu` dependencies). Owns deterministic `RunRng`, the branching `DomainKind` DAG, 10 HSR Paths, Blessings, Dual-Path Equations (`Dormant` → `Active` → `Expanded`), Weighted/Negative Curios, `Day`/`Night` Golden Blood's Boons, `ThresholdProtocol` (`0..=8`), co-op map voting with pooled Equation counting, and `RunSaveFile` extraction (detailed in [`ENDGAME_ROGUELIKE.md`](./ENDGAME_ROGUELIKE.md)).
- **`ef-currency-wars`**: Headless Currency Wars economy and co-op raid ledger engine (zero `bevy_render`/`wgpu` dependencies). Owns base/interest/streak income, `ShopLockState`, XP leveling (`3..=10`), `1★ → 2★ → 3★` Star-Merge preserving gear, `2 / 4 / 6` Bonds (unique deployed units across `OnField` + `OffField`), symmetric 2-component equipment synthesis, `InvestmentStrategy` perks, bounded cross-seat transfers/gifting, and Archenemy boss scaling (detailed in [`ENDGAME_ROGUELIKE.md`](./ENDGAME_ROGUELIKE.md)).
- **`ef-mtg-politics`**: Headless multiplayer Commander politics and visibility projection engine (zero `bevy_render`/`wgpu` dependencies). Owns `Goad`, `Monarch`, `Initiative`, `Voting`, `Deals`, and Fog-of-War redaction across player and spectator views.
- **`ef-mtg-cards`**: Headless typed `CardBlueprint` / Effect AST, offline MTGJSON v5 subset importer, and evergreen Commander staple registry (zero `bevy_render`/`wgpu` dependencies).
- **`ef-hsr-sets`**: Headless HSR extended MTG mechanics (Paths, Weakness Break, Ultimate Energy, Boss Phase Sagas) and playable planetary card pools covering **356 full-descriptor cards (`PEN` 246 + `PE2` 30 + `XLU` 20 + `AMP` 20 + `HSS` 20 + `JVI` 20; 357 printed faces)** alongside the 37-card core catalog (zero GPU/window dependencies; detailed in [`HSR_PLANAR_SETS.md`](./HSR_PLANAR_SETS.md)).
- **`ef-roguelike-pvpve`**: Headless experimental PvPvE roguelike betrayal layer enabling dynamic co-op defection, Trashy Raccoon rummaging, suspicion redaction, and heist win conditions (zero `bevy_render`/`wgpu` dependencies).
- **`ef-roguelike-run-engine`**, **`ef-pvpve-betrayal-engine`**, **`ef-meta-progression`**: Pure-Rust branching Divergent Universe run execution & Daily/Weekly seed replay verification, live 2–4p Co-Op raid & 1v3 Trashy Raccoon betrayal coordinator with strict economy conservation, and ranked ladder / Ascension `A0`–`A20` / cosmetic & wildcard unlocks / tamper-evident `v1`→`v2` save persistence (detailed in [`ROGUELIKE_ENDGAME_AND_PVPVE.md`](./ROGUELIKE_ENDGAME_AND_PVPVE.md)).
- **`ef-mtg-card-factory`**, **`ef-render-viewport-plan`**, **`ef-qa-corpus-extended`**: Pure-Rust universal 12-family card rules compiler and prioritized outlier worklist, multi-platform headless viewport frame-graph planner with anti-moiré anisotropic hosiery optical pass validation, and 11-axis cross-subsystem QA soak harness with fail-closed release readiness scorecard (detailed in [`UNIVERSAL_CARDS_AND_RENDER_PIPELINE.md`](./UNIVERSAL_CARDS_AND_RENDER_PIPELINE.md)).
- **`ef-viewport-wgpu-bridge`**, **`ef-set-ingest-cli`**, **`ef-spectator-broadcast-ui`**: Pure-Rust headless render-pass descriptor compiler with WebGPU bind-group validation and 48 B 16-byte-aligned `HosieryUniformBlock` packing, resumable multi-set offline ingestion orchestrator with tamper-evident checkpoints / coverage ratchet / LFS OID dedup, and delay-gated spectator & caster broadcast overlay with `10_000` bps integer win-probability trendlines and non-overlapping clip bookmark reel export.
- **`ef-live-client-loop`**, **`ef-stage3d-theater-player`**, **`ef-commander-ai-playtest`**: Pure-Rust unified 10-screen live client FSM with pause/resume/disconnect/reconnect lifecycle guards and 8-mode smoke driver; synchronized Stage3D act playback timeline uniting adaptive music, visemes, VFX choreography, Spoiler Firewall, commercial voice gate, and `0 ms` `SkipInstant`; and automated 24-pod seeded 4-player Commander AI fairness harness enforcing exact `10_000` bps conservation, CR 104.4b loop-guard reporting, zero hidden-zone leaks, and bit-for-bit replay determinism.
- **`ef-hsr-planar-expansion`**, **`ef-net-session-sync`**, **`ef-arena-telemetry-hud`**: Pure-Rust +60-card HSR planar expansion (`BLB`, `XZA`, `AMC`, `AEC`; 416 combined unique IDs with zero collisions, monotonic book gating, Spoiler Firewall, and factory compilation audit); authoritative 4–6p Commander delta-snapshot sync coordinator enforcing monotonic `seq`, per-seat hidden-zone redaction, checkpoint + delta reconnect catch-up, desync auto-recovery, and delay-gated spectators; and accessible Beyond-Arena HUD narration & telemetry across 5 color-vision profiles with WCAG AA/AAA contrast floors, unique shape glyphs, 1,000-token LOD draw-call budgets, and hesitation hint prioritization.
- **`ef-gpu-arena-verifier`**, **`ef-formal-proofs`**, **`ef-loom-concurrency`**: `#![forbid(unsafe_code)]` formal verification crates covering GPU slab/ring arena lifetime conservation, VRAM tier caps, 48 B / 16 B-aligned hosiery uniforms, and 300-frame zero-leak soak; 10 deterministic engine, network redaction, and UI state invariant models with bounded Kani harnesses; and lock-free/async Loom 0.7 concurrency primitives (12 models / 7 async) backed under Formal Proof Ratchet III by **26 workspace Kani harnesses** (**19** in `ef-formal-proofs` + **7** in `ef-gpu-arena-verifier`), **Verus (44 `proof fn`s / 72 VCs across 6 modules)**, **Lean 4.35.0 (67 theorems across 3 modules)**, Miri (Tree Borrows + Strict Provenance), and monotonic proof/TCB ratchets with 0 escapes (detailed in [`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md)).
- **`ef-net-transport`**, **`ef-audio-playback-bridge`**: `#![forbid(unsafe_code)]` G37 live multiplayer and offline audio integration crates. `ef-net-transport` implements the `EFNT` framed wire codec over `bevy_replicon` and `ef-net-session-sync`, running 4-player Commander and PvPvE Trashy Raccoon zero-leak loops, token-verified reconnect delta catch-up, and deterministic SplitMix64 chaos soak with NACK recovery. `ef-audio-playback-bridge` mixes HOYO-MiX stems with equal-power Phase 1→2 crossfades, `-6.0 dB` dialogue ducking, `288,044 B` valid `24 kHz` stereo RIFF/WAV export, and fail-closed `Commercial` voice fallback to `Aha · Calibre narrator`.
- **`ef-studio-cli-bridge`**: `#![forbid(unsafe_code)]` declarative `clap 4.6` derive 7-subcommand workflow bridge unifying 7 studio crates (`ef-scene-studio`, `ef-asset-pipeline`, `ef-asset-baker`, `ef-rig-anim`, `ef-vfx-timeline`, `ef-audio-director`, `ef-card-assets`) with canonical FNV-1a signed workflow manifests, reverse-order rollback safety, `0 ms` VFX skip verification, and fail-closed `Commercial` audio licensing gate ([`STUDIO_CLI_AND_RTX4090_CLOTH_HAIR.md`](./STUDIO_CLI_AND_RTX4090_CLOTH_HAIR.md)).
- **`ef-commander-deck-harvester`**, **`ef-xmage-log-oracle`**, **`ef-commander-full-corpus`**: `#![forbid(unsafe_code)]` `wasm32`-clean G41 full-card Commander corpus and differential oracle crates. `ef-commander-deck-harvester` parses Moxfield v2/v3, Archidekt, EDHREC average decks, and Commander Spellbook combo variants completely offline with SHA-256 provenance. `ef-xmage-log-oracle` transpiles XMage Java DSL tests through `ef-mtg-scenario-dsl` and diffs Card-Forge / MTGO / Cockatrice game logs with first-divergence diagnostics. `ef-commander-full-corpus` covers `28,000/28,000` (`100%`) unique catalog cards in `57` legal 4-player Commander pods with `364/364` pairwise `t=2` interaction coverage and monotonic `formal/commander-corpus-ratchet.json` enforcement ([`FULL_CARD_COMMANDER_CORPUS_AND_LOG_ORACLES.md`](./FULL_CARD_COMMANDER_CORPUS_AND_LOG_ORACLES.md)).
- **`ef-multiplayer-pod-server`**, **`ef-spatial-audio-director`**, **`ef-replay-theater-format`**: `#![forbid(unsafe_code)]` `wasm32`-clean G42 multiplayer pod, spatial audio, and replay theater crates. `ef-multiplayer-pod-server` hosts concurrent 4–6p Commander pods with Rule-0 bracket locking, Fischer chess clocks & timeout strikes, constant-time resume tokens with reconnect catch-up/grace expiry, politics/duel bridging, FNV-1a directory audit digests, and zero hidden-info leaks. `ef-spatial-audio-director` implements 3D VBAP 5.1 surround + Woodworth ITD panning, Doppler-free Stage3D stability, equal-power boss-phase crossfades, `-6.0 dB` voice ducking, `24 kHz` stereo WAV export (`0` clipped/NaN), and fail-closed `Commercial` fallback to `Aha · Calibre narrator`. `ef-replay-theater-format` defines the self-verifying `EFRP` `ReplayArchiveV1` container with periodic keyframes, corruption and schema-version rejection, `O(log K)` keyframe seek parity across all ticks, view-scoped redaction (`BroadcastSpectator`, `Seat(u8)`, `PostGameJudge`), commentary markers, and highlight reel export ([`MULTIPLAYER_POD_AUDIO_AND_REPLAY.md`](./MULTIPLAYER_POD_AUDIO_AND_REPLAY.md)).
- **`ef-upscaler-framegen-bridge`**, **`ef-vrm-summon-rig-bridge`**: `#![forbid(unsafe_code)]` `wasm32`-clean G43 rendering-policy and character-summon crates. `ef-upscaler-framegen-bridge` negotiates capabilities across 7 upscaler backends (`Native`, `Dlss`, `DlssRayReconstruction`, `Xess`, `Fsr`, `MetalFx`, `WasmTemporal`), generates deterministic Halton `(2, 3)` jitter sequences, emits hosiery reactive masks, enforces G32 Solari ReSTIR-off-by-default under DLSS-RR, bridges zero KV-cache DVSM and virtual-geometry LOD cuts, and gates frame-generation latency/VRAM budgets with strict UI bypass. `ef-vrm-summon-rig-bridge` validates humanoid VRM summon bindings, spring-bone chains, and collider capsules exported to `ef-cloth-hair-sim`, defines 7 sheer/fishnet hosiery presets and 4 card-foil ray-rule finishes, and orchestrates `entry -> idle -> attack -> dismiss` choreography with `0 ms` `InstantTacticalSkip` enforcement ([`RTX4090_PATHTRACE_HOSIERY_AND_VRM_SUMMONS.md`](./RTX4090_PATHTRACE_HOSIERY_AND_VRM_SUMMONS.md)).
- **`ef-oracle-rule-compiler`**, **`ef-commander-chaos-simulator`**: `#![forbid(unsafe_code)]` `wasm32`-clean G44 rule-compilation and multiplayer stress-verification crates backed by Formal Proof Ratchet V (**34 workspace Kani harnesses** / **27** in `ef-formal-proofs` + **7** in `ef-gpu-arena-verifier`, **66 Verus `proof fn`s** across 8 modules, **105 Lean 4.35.0 theorems** across 5 modules, 0 escapes). `ef-oracle-rule-compiler` compiles raw card Oracle text into typed CR-cited IR over the combined card-factory/Oracle/catalog-scale corpus (`168` cards / `283` clauses / `9,081` bps clause-level). `ef-commander-chaos-simulator` runs 1,000 deterministic SplitMix64-seeded multiplayer Commander pods (`4p` 60% / `5p Star` 25% / `6p Grand Melee` 15%) across 7 stress scenarios with 8 strict runtime invariants and live 5-crate bridge verification ([`ORACLE_COMPILER_CHAOS_SIM_AND_FV5.md`](./ORACLE_COMPILER_CHAOS_SIM_AND_FV5.md)).
- **`ef-tabletop-hud-ux`**, **`ef-tutorial-campaign-coach`**, **`ef-corpus-ingestor-bridge`**: `#![forbid(unsafe_code)]` `wasm32`-clean G45 tabletop UX, progressive onboarding, and offline corpus-bridge crates. `ef-tabletop-hud-ux` performs lossless 1,024-token grouping across 4 distinguishable sub-buckets, zero-life-cost auto-tapping with manual override and undo, LIFO stack/priority hints, and `ef-arena-telemetry-hud` WCAG contrast checks. `ef-tutorial-campaign-coach` delivers a 5-lesson / 20-step curriculum with 4-tier adaptive hint escalation, unlimited zero-punishment undo digest parity, `97%` mastery tracking, and checksummed `SaveProfileV1` sync. `ef-corpus-ingestor-bridge` seals 5-source offline SHA-256 bundles (`MTGJSON`, `Moxfield`, `Archidekt`, `EDHREC`, `XMage`) with fail-closed tamper/network rejection and monotonic snapshot diff guarding ([`TABLETOP_UX_TUTORIAL_AND_CORPUS_BRIDGE.md`](./TABLETOP_UX_TUTORIAL_AND_CORPUS_BRIDGE.md)).
- **`ef-hsrmd-stage-compiler`**, **`ef-audiobook-cast-export`**, **`ef-inscryption-genre-bridge`**: `#![forbid(unsafe_code)]` `wasm32`-clean G46 dual-format manuscript compilation, audiobook export, and cross-genre routing crates. `ef-hsrmd-stage-compiler` compiles `HSR-MD` `@dir` cues, 13 OmniVoice tags, and boss phase markers into deterministic Stage3D timelines guarded by a hash-based Chapter-Indexed Spoiler Firewall, Commercial narrator fallback, and `0 ms` instant skip. `ef-audiobook-cast-export` exports `StudioSnapshotV1` manifests locking `Aha · Calibre narrator` (`00613a3b-6460-4b4c-81df-13b06418310e`), auditing proper-noun pronunciation gaps, emitting HOYO-MiX boss-phase `StemTrack` cue sheets, and enforcing fail-closed `Commercial`/`NonCommercial` voice licensing gates with FIPS 180-4 SHA-256 verification. `ef-inscryption-genre-bridge` orchestrates the 6-node genre transition matrix (`16` legal / `20` blocked edges) with FNV-1a sealed `RunContext`, `0 ms` skip transitions, atomic rollback, snapshot restore, and strict dormant `ClinicMinigame` isolation across 5 bridged crate showcases ([`HSRMD_STAGE3D_AUDIOBOOK_AND_GENRE_BRIDGE.md`](./HSRMD_STAGE3D_AUDIOBOOK_AND_GENRE_BRIDGE.md)).
- **`ef-holo-summon-director`**, **`ef-board-clarity-governor`**: `#![forbid(unsafe_code)]` `wasm32`-clean G47 holographic summon choreography and dynamic board readability crates. `ef-holo-summon-director` drives 5 summon tiers × 3 pace modes (`15` entries), Catmull-Rom camera rails with 65-sample safe-zone clearance audits, Boss Phase 2 transformations, hitstop/particle budgets, and `0 ms` instant tactical skip bit-exact board parity. `ef-board-clarity-governor` guarantees minimum interactive hitboxes under `1,024+` token swarms, WCAG AA/AAA contrast halos across 5 color-vision profiles, 4-player stack/target arrow decluttering (`<= 6` visible), summon-silhouette occlusion clamping, and `<= 600 ms` combo-storm compression with `0 ms` instant-skip parity while bridging `ef-tabletop-hud-ux`, `ef-arena-telemetry-hud`, `ef-arena-table-ux`, and `ef-gpu-ecs-swarms` ([`HOLO_SUMMON_AND_BOARD_CLARITY.md`](./HOLO_SUMMON_AND_BOARD_CLARITY.md)).
- **`ef-recursive-subgame-engine`**, **`ef-layer-dependency-solver`**, **`ef-commander-permutation-matrix`**: `#![forbid(unsafe_code)]` `wasm32`-clean G48 deep nested CR 727 recursive subgames, full CR 613.1–613.11 / CR 613.8 layer dependency solving, and cross-card wild-card interaction permutation matrix crates. `ef-recursive-subgame-engine` enforces strict nesting depths `0..=4` (fail-closed depth-5 rejection), independent 4-player Commander tax/damage/zone/stack scopes, sideboard wish boundaries, exact parent-state digest restoration, and rounded-up CR 727.4 life-halving return hooks. `ef-layer-dependency-solver` runs Layers `1a`–`7e` (CDAs first, CR 613.10 player / CR 613.11 game-rule effects) with dynamic CR 613.8 dependency evaluation and deterministic Tarjan sink-SCC timestamp cycle breaks across `15` canonical judge stress fixtures. `ef-commander-permutation-matrix` covers `12` rules axes (`66` unordered / `132` ordered `t=2` pairs + `24` targeted `t=3` triples across `4` politics submodes) with XMage/Forge/MTGO differential parity, live `ef-commander-full-corpus` and `ef-xmage-log-oracle` bridges, and monotonic `formal/permutation-corpus-ratchet.json` enforcement ([`RECURSIVE_SUBGAMES_AND_PERMUTATION_CORPUS.md`](./RECURSIVE_SUBGAMES_AND_PERMUTATION_CORPUS.md)).
- **`ef-divergent-universe-equations`**, **`ef-currency-wars-market`**, **`ef-raccoon-betrayal-director`**: `#![forbid(unsafe_code)]` `wasm32`-clean G49 Divergent Universe equations, Currency Wars conserved market, and Trashy Raccoon 1v3 betrayal director crates. `ef-divergent-universe-equations` evaluates 12-Path resonances, `Tier1`–`Tier3` Equations, Curios with break penalties, weighted branching Occurrences, Ascension `A0`–`A20` scaling, and SplitMix64 replay digest parity. `ef-currency-wars-market` runs zero-float economy/interest tiers, level `3..=10` shop odds, `9×1★ -> 3×2★ -> 1×3★` Star-Merge cascades, Bronze/Silver/Gold faction Bonds, and 4-player blind auctions backed by a strictly conserved integer `GoldLedger`. `ef-raccoon-betrayal-director` orchestrates 1v3 Co-Op vs Trashy Raccoon betrayal with hidden contracts, zero-leak suspicion redaction, `CoOpRaid -> HeelTurnBetrayal -> FinalHeist` audio cues, emergency votes, conserved integer settlement, and a deterministic 200-raid fairness soak ([`DIVERGENT_UNIVERSE_AND_RACCOON_PVPVE.md`](./DIVERGENT_UNIVERSE_AND_RACCOON_PVPVE.md)).
- **`ef-diff-triad-harness`**, **`ef-live-release-gate`**: `#![forbid(unsafe_code)]` `wasm32`-clean G50 verification and release-readiness crates backed by Formal Proof Ratchet VI (**`FV6`**: **38 workspace Kani harnesses** / **31** in `ef-formal-proofs` + **7** in `ef-gpu-arena-verifier`, **76 Verus `proof fn`s** across 9 modules, **123 Lean 4 theorems** across 6 modules, **15 Loom 0.7 models / 10 async futures**, `0` escapes). `ef-diff-triad-harness` runs render, gameplay, and GUI/AccessKit differential checks in one fail-closed JSON report. `ef-live-release-gate` evaluates monotonic surface counts, `FV6` floors, 28k Commander corpus coverage, 4-platform packaging SHA-256 & CycloneDX 1.5 SPDX SBOMs, and fail-closed Commercial voice licensing into a signed `sha256+fnv1a64` scorecard ([`FORMAL_RATCHET_VI_AND_RELEASE_GATE.md`](./FORMAL_RATCHET_VI_AND_RELEASE_GATE.md)).
- **`ef-arena-ux`**: Headless Arena-grade UX planner computing auto-tapper previews, CR 500–514 priority stops, stack/combat preview projections, Bezier targeting arc descriptors, and adaptive onboarding tooltips (zero `bevy_render`/`wgpu` dependencies).
- **`ef-qa-soak`**: Deterministic multi-game Commander, tutorial, constructed, and roguelike soak harness verifying invariants across 1,000+ offline simulations in `< 2 s` (zero `bevy_render`/`wgpu` dependencies).
- **`ef-cloth-hair-sim`**: Pure-Rust deterministic `120 Hz` XPBD Cosserat hair guide-strand solver, panel garment cloth solver, and strain-coupled stockings/fishnets Beer–Lambert optical model (zero Bevy/`bevy_render`/`wgpu` dependencies; detailed in [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md)).
- **`ef-card-assets`**: Pure-Rust headless 2D (`SVG`/`PNG`/PoT atlas), 3D (glTF 2.0 `.glb` slabs & 5-bone skinned humanoid summon rigs + hosiery sidecars), and Audio (16-bit PCM `.wav` cues) card asset generator bridging the 246-card (247-face) Penacony set (`ef-hsr-sets::penacony_full`) through `ef-asset-pipeline` validators (zero GPU/window dependencies; detailed in [`CARD_ASSET_PRODUCTION.md`](./CARD_ASSET_PRODUCTION.md)).
- **`ef-mtg-importer`**: Pure-Rust offline 4-format set importer (`MTGJSON` set, `MTGJSON AtomicCards`, `Scryfall` list, custom HSR sets), 3-tier rule synthesizer (`AutoComplete` / `PartialAssist` / `ManualSwarmRequired`), deterministic sharded `SwarmWorklist` planner, Rust module/test codegen, and FIPS 180-4 SHA-256 Git-LFS directory auditor with a fail-closed `100 KiB` binary guard (zero network, GPU, or window dependencies; detailed in [`MTG_IMPORTER_AND_LFS_ASSETS.md`](./MTG_IMPORTER_AND_LFS_ASSETS.md)).
- **`ef-render-pathtrace`**: Pure-Rust headless path-tracing contracts, deterministic hardware tier selection (`Tier0Headless` through `Tier4MobileWebGpu`), pluggable upscaler/SVGF backend descriptors, ReSTIR DI/GI/PT + NRC simulation, binary BVH ray query, energy-conserving hosiery ray bounce (`energy_sum <= 1.0 + 1e-5`), and frame-time/VRAM arena budget audits (zero GPU/window dependencies; detailed in [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md)).
- **`ef-rig-anim`**: Pure-Rust 19-bone humanoid VRM/glTF skeleton hierarchy and FK solver, proportion-scaled motion retargeter with root-motion extraction, quaternion blend trees, 8 bone-bound cloth-collider capsules exported for `ef-cloth-hair-sim`, and Stage3D beat gesture clip builder (zero GPU/window dependencies; detailed in [`STAGE3D_VTUBER_BRIDGE.md`](./STAGE3D_VTUBER_BRIDGE.md)).
- **`ef-diff-render`**, **`ef-diff-gameplay`**, **`ef-diff-gui`**: Headless three-domain differential testing crates covering cross-tier rendering parity & diff-heatmap PNG emission, 5 independent rules/network/preview/replay oracles + SplitMix64 differential fuzzing, and 4 Bevy `0.20.1` + `AccessKit 0.24.1` GUI interaction replay & isolation scenarios (detailed in [`DIFFERENTIAL_TESTING_FRAMEWORK.md`](./DIFFERENTIAL_TESTING_FRAMEWORK.md)).
- **`ef-campaign-meta`**, **`ef-asset-baker`**, **`ef-mtg-bulk`**, **`ef-lfs-publisher`**, **`ef-gpu-golden`**: Pure-Rust cross-genre meta-campaign hub (6 worlds / 23 volumes / 51 Stage3D act slots, Parlor Car stations with permanent `DormantDecoupled` clinic isolation, Spoiler Firewall delegation, FNV-1a checksummed saves) and four Production-Ops crates covering 356-card layered key-art/19-bone VRM/Voicebox baking, chunked bulk MTGJSON `AtomicCards` campaigns with coverage ratchets, fail-closed Git-LFS staging promotion & argv-only upload planning, and multi-backend GPU golden regression ratchets (detailed in [`CAMPAIGN_AND_PRODUCTION_OPS.md`](./CAMPAIGN_AND_PRODUCTION_OPS.md)).
- **`ef-mtg-scenario-dsl`**, **`ef-mtg-bot-ai`**, **`ef-mtg-tournament`**: Pure-Rust declarative scenario DSL with CR 104.4b loop guard and **40 executable scenarios (`TS-01`–`TS-40`)**, multiplayer threat-assessment bot AI with **10 archetypes** and Goad/combo-hold policies, and **14-format multiplayer tournament corpus (`280` games) + deterministic Swiss `OMW%` engine** (detailed in [`TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md`](./TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md)).
- **`ef-mtg-deckbuilder`**, **`ef-arena-table-ux`**, **`ef-match-controller`**, **`ef-mtg-mechanics`**, **`ef-commander-lobby`**, **`ef-story-campaign-ux`**: Pure-Rust MTGA/Commander decklist import/export, legality validation, wildcards, deterministic CR `103.5` London Mulligan & CR `100.4a` Bo3 sideboarding; Beyond-Arena animated 3D card model budget allocator (`12` hero / `32` total), 1,000+ token clustering, LIFO combo trigger compression, `TacticalClarityMode` (`Tab`/`V`) flat overlay & hover-filtered arrows; interactive match controller with bit-for-bit FNV-1a replay verification and 6-axis Arena parity matrix (detailed in [`ARENA_UX_AND_RULES_PARITY.md`](./ARENA_UX_AND_RULES_PARITY.md)); 7 extended MTG CR mechanics modules; 2–6p Commander rooms with Rule 0 consensus, hidden-zone/spectator redaction, rope timers, muted emotes & reconnect catch-up; and 5-world guided HSR story encounters across all 356 cards.

### 3.2 ECS Presentation, Renderer, GPU Compute, Networking & Client UX Crates

Fourteen Bevy `0.20.1` / `wgpu 30.0.2` crates translate player intent into typed `GameCommand` messages validated by the authoritative server and render or compute scenes across headless CI and hardware-accelerated tiers:

- **`ef-game-shell`**: Headless Bevy `0.20.1` ECS shell hosting the `ShellMode` state machine (`ParlorCarHub`, `DuelArena`, `StageTheater`, `RoguelikeMap`, `CurrencyWarsShop`), command/snapshot boundary, and `AccessKit 0.24.1` semantic tree adapter.
- **`ef-tabletop-3d`**: Bevy `0.20.1` + `avian3d 0.8.0` 3D tabletop physics plugin owning kinematic card slabs (`0.63 × 0.01 × 0.88`), symmetric non-overlapping hand-fan layout, `0°`/`-90°` tap rotation, quadratic Bezier targeting arcs, and bounded tutorial highlight pulses.
- **`ef-bevy-table-3d`**: Headless Bevy `0.20.1` 3D tabletop runtime consuming `ArenaTableLayoutFrame` snapshots, binding humanoid rig poses & Path aura VFX queues, converging `TacticalFlatOverlay` transitions within `150 ms`, damping 1v1 and 4-player Commander camera framing, and enforcing live density budgets (detailed in [`BEVY_3D_TABLETOP_RUNTIME.md`](./BEVY_3D_TABLETOP_RUNTIME.md)).
- **`ef-net-commander`**: Authoritative hidden-information multiplayer Commander and PvPvE raid server built on Bevy `0.20.1` + `bevy_replicon 0.45.11`, enforcing transport-to-seat authentication and per-seat redaction through `ef-mtg-politics` and `ef-roguelike-pvpve`.
- **`ef-vfx-summon`**: Holographic 3D summon sequence controller embedding validated WGSL shaders (`summon_circle`, `hologram_avatar`, `weakness_break_flash`), HDR-safe 10 Path / 7 Element palettes, monotonic camera rails, and boss-phase audio crossfade commands.
- **`ef-vrm-stage`**: Headless Bevy `0.20.1` 3D stage-play theater driving VRM expression pose rigs, camera shots, commercial fail-closed voice checks, early-volume Spoiler Firewall gates, and strict loopback-guarded Voicebox cue integration.
- **`ef-roguelike-ui`**: Headless Bevy `0.20.1` UI view-model presenter and `AccessKit 0.24.1` bridge for Divergent Universe maps, Currency Wars shop/Star-Merge/Bond controls, and PvPvE Trashy Raccoon raid status.
- **`ef-bevy-renderer`**: `#![forbid(unsafe_code)]` Bevy `0.20.1` 6-node schedule-based `EfRenderGraph` plugin with zero-allocation double-buffered extraction, 300-frame hardware-labeled timestamp profiling, RTXDI 3.0 / *ReSTIR PT Enhanced* `ReconnectionMode::Footprint` & reciprocal pairing, and DLSS-RR auto-decorrelation / open SVGF fallback ([`BEVY_LIVE_RENDERER_ARCHITECTURE.md`](./BEVY_LIVE_RENDERER_ARCHITECTURE.md)).
- **`ef-gpu-offscreen`**: `#![forbid(unsafe_code)]` live `wgpu 30.0.2` offscreen compute harness running all **6 live RTX 4090 scenes** (4 canonical 512×512 optical scenes + Scene 5 `1,024`-entity GPU-ECS swarm compute & 48 B `FrameStatGpu` + Scene 6 512×512 hosiery/foil PSR) with zero-leak staging readback verification and clean headless CPU / `wasm32` WebGPU contracts ([`BEVY_LIVE_RENDERER_ARCHITECTURE.md`](./BEVY_LIVE_RENDERER_ARCHITECTURE.md), [`INTERACTIVE_PLAYABLE_BUILD.md`](./INTERACTIVE_PLAYABLE_BUILD.md)).
- **`ef-gpu-cloth-hair-compute`**: `#![forbid(unsafe_code)]` live `wgpu 30.0.2` compute harness running RTX 4090 **Scenes 7 & 8** (`xpbd_cloth_solve.wgsl` 16×16 cloth patch and `lss_hair_strand_step.wgsl` 32×8 LSS hair strands across 30 frames) with strict `naga 30.0.2` ABI verification, graceful `skipped_no_adapter` CPU fallback on GPU-less CI runners, zero NaN, and zero leaked arena bytes ([`STUDIO_CLI_AND_RTX4090_CLOTH_HAIR.md`](./STUDIO_CLI_AND_RTX4090_CLOTH_HAIR.md)).
- **`ef-gpu-pathtrace-tabletop`**: `#![forbid(unsafe_code)]` live `wgpu 30.0.2` compute path-tracing harness running RTX 4090 **Scenes 9 & 10** (`tabletop_card_pathtrace.wgsl` beveled foil collectible cards and `hosiery_fishnet_optics_ii.wgsl` sheer/fishnet hosiery optics II over denier sweeps) with Solari PSR routing, strict `naga 30.0.2` validation, graceful `skipped_no_adapter` CPU fallback on GPU-less CI runners, zero NaN, and zero leaked arena bytes ([`RTX4090_PATHTRACE_HOSIERY_AND_VRM_SUMMONS.md`](./RTX4090_PATHTRACE_HOSIERY_AND_VRM_SUMMONS.md)).
- **`ef-gpu-holo-summon-render`**: `#![forbid(unsafe_code)]` live `wgpu 30.0.2` compute renderer executing RTX 4090 **Scene 11** (`scene11_holo_summon.wgsl` volumetric Fresnel/scanline holographic summon silhouette, dual-layer sheer silk/fishnet hosiery anisotropy, and iridescent foil card pedestal) validated via `ef-shader-lab` with CPU reference parity (`>= 40 dB` PSNR), zero NaN/leaks, and graceful `skipped_no_adapter` CI fallback ([`HOLO_SUMMON_AND_BOARD_CLARITY.md`](./HOLO_SUMMON_AND_BOARD_CLARITY.md)).
- **`ef-live-window-bridge`**: `#![forbid(unsafe_code)]` Bevy `0.20.1` window bridge mounting `Tabletop3dRuntimePlugin` and `EfRendererPlugin`, adapting `ef-interactive-duel::InteractiveSession` into `BridgeFrameState` / AccessKit `0.24.1` HUD tree snapshots, and routing keyboard/gamepad/pointer/touch/assistive WCAG inputs with `0 ms` instant skip ([`INTERACTIVE_PLAYABLE_BUILD.md`](./INTERACTIVE_PLAYABLE_BUILD.md)).
- **`ef-game-app`**: Runnable **39-pillar** Elysian Fields vertical-slice application uniting Story/Tutorial, 4-player Commander, Roguelike/Currency Wars/PvPvE, Stage3D VTuber Theater, Dormant Cartridge Isolation, Path-Tracing/Hosiery/Rig-Anim headless contracts, Planar Expansion/Scene Gizmo/Universal Engine verification, Meta-Campaign Hub & Production Ops (`campaign_meta_and_production_ops`), Beyond-Arena 3D Card Models / Swarm Clarity / Deckbuilder / Interactive Match Replay (`beyond_arena_and_interactive_match`), Bevy 3D Tabletop Runtime / Extended Mechanics / Commander Lobby / 5-World Story Campaign (`bevy_3d_mechanics_lobby_story`), Adaptive Audio / Voice Cast Bridge / VFX Choreography (`audio_voice_vfx_choreography`), Roguelike Run Engine / PvPvE Betrayal / Meta-Progression (`roguelike_pvpve_and_meta_progression`), Universal Card Factory / Multi-Platform Render Viewport Plan / 11-Axis Extended QA Soak & Readiness Scorecard (`card_factory_render_and_extended_qa`), Pass-Descriptor Bridge / Resumable Multi-Set Ingest / Delayed Spectator Broadcast (`wgpu_bridge_ingest_and_broadcast`), Live 10-Screen Client Loop / Stage3D Theater Player / 24-Pod Commander AI Playtest (`playable_client_theater_and_playtest`), HSR +60 Planar Expansion / Net Session Sync / Arena Telemetry HUD (`hsr_expansion_sync_and_hud`), GPU Arena Lifecycle / Formal Proofs / Loom Async Concurrency Audit (`gpu_arena_formal_and_loom`), Shader Lab / Bevy 0.20.1 RenderGraph & RTXDI 3.0 / Offscreen GPU Capture (`live_renderer_shader_lab_and_offscreen`), Neural Rendering Frontier (`neural_rendering_frontier`), Virtual Geometry & Asset Streaming (`virtual_geometry_and_streaming`), Solari 0.20 Lighting & PSR (`solari_020_lighting`), Formal ECS Verification & GPU-Resident Sub-ECS Swarms (`formal_ecs_and_gpu_swarms`), Full Rules Parity, Playable Arena Slice & Complete HSR Story Campaign (`full_rules_playable_and_campaign`), Playable Shell, Exact CR 616 Replacement DAG & G35 Formal Expansion (`playable_shell_and_exact_dag`), Interactive Playable Build, Live Window Bridge & 6-Scene GPU Compute (`interactive_playable_and_gpu_compute`), and Live Multiplayer Transport, Offline Audio Playback Bridge & Formal Proof Ratchet III (`live_multiplayer_audio_and_fv_r3`), 28k Catalog Scale, Release Packager & Desktop/Wasm Runner (`catalog_28k_packaging_and_runner`), Live AI Director, 8-Player Draft/Sealed & Ranked Season Ops (`live_ai_draft_and_ranked_ops`), RTX 4090 Cloth/Hair Compute, Asset Studio CLI Bridge & Formal Proof Ratchet IV (`gpu_cloth_hair_studio_and_fv4`), and Full-Card Commander Corpus & Differential Log Oracles (`full_card_commander_corpus_and_oracles`), Multiplayer Pod Server, 3D Spatial Audio Director & Replay Theater Format (`multiplayer_pod_spatial_audio_and_replay`), and Path-Traced Tabletop/Hosiery Optics II, Upscaler/Frame-Gen Bridge & VRM Summon Rig Bridge (`pathtrace_tabletop_upscaler_and_vrm_summons`), Oracle Rule Compiler, 1,000-Pod Commander Chaos Simulator & Formal Proof Ratchet V (`oracle_compiler_chaos_sim_and_fv5`), Tabletop HUD UX, Tutorial Campaign Coach & Offline Corpus Ingestor Bridge (`tabletop_hud_coach_and_corpus_bridge`), and Dual-Format HSR-MD Stage3D Compiler, Audiobook Cast Export & Inscryption Genre Bridge (`hsrmd_stage3d_audiobook_and_genre_bridge`), and Holographic Summon Director, Scene 11 GPU Render & Dynamic Board Clarity Governor (`holo_summon_scene11_and_board_clarity`), and Recursive Subgame Engine, Layer Dependency Solver & Commander Permutation Matrix (`recursive_subgames_layers_and_permutations`), and Divergent Universe Equations, Currency Wars Market & Trashy Raccoon 1v3 Betrayal Director (`divergent_currency_and_raccoon_betrayal`), and Formal Proof Ratchet VI, Differential Triad Harness & Live Release Gate (`formal_ratchet_vi_triad_and_release_gate`). Default features stay headless; `--play-mode` / `--script` execute deterministic interactive duel sessions; `--render-offscreen` executes live 6-scene GPU capture; enabling `native-window` gates native GPU/window backends for Tier 1–4 rendering (see [`INTERACTIVE_PLAYABLE_BUILD.md`](./INTERACTIVE_PLAYABLE_BUILD.md), [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md), [`BEVY_LIVE_RENDERER_ARCHITECTURE.md`](./BEVY_LIVE_RENDERER_ARCHITECTURE.md), [`NEURAL_RENDERING_FRONTIER_2026.md`](./NEURAL_RENDERING_FRONTIER_2026.md), [`VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md`](./VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md), [`SOLARI_020_LIGHTING_AND_PSR.md`](./SOLARI_020_LIGHTING_AND_PSR.md), [`FORMAL_ECS_AND_GPU_SWARMS.md`](./FORMAL_ECS_AND_GPU_SWARMS.md), [`PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md`](./PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md), [`CAMPAIGN_AND_PRODUCTION_OPS.md`](./CAMPAIGN_AND_PRODUCTION_OPS.md), [`ARENA_UX_AND_RULES_PARITY.md`](./ARENA_UX_AND_RULES_PARITY.md), [`BEVY_3D_TABLETOP_RUNTIME.md`](./BEVY_3D_TABLETOP_RUNTIME.md), [`AUDIO_VFX_CHOREOGRAPHY.md`](./AUDIO_VFX_CHOREOGRAPHY.md), [`ROGUELIKE_ENDGAME_AND_PVPVE.md`](./ROGUELIKE_ENDGAME_AND_PVPVE.md), [`UNIVERSAL_CARDS_AND_RENDER_PIPELINE.md`](./UNIVERSAL_CARDS_AND_RENDER_PIPELINE.md), and [`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md)).

### 3.3 MTG Arena-Grade 3D Client Ergonomics

All presentation ergonomics live solely in the client crate and translate player intent into typed `GameCommand` messages validated by the authoritative server:

- **Auto-Tapper Solver (Preview + Override)**: Computes a candidate land/mana-source tap plan for a hovered spell or ability using a pure read-only copy of the player's visible `ManaPool` and untapped mana sources. Highlights the proposed lands in amber-gold on hover; players can always manually tap individual sources before committing.
- **Configurable Priority Stops**: Visual phase/step rail mirroring CR 500–514 (`Untap` through `Cleanup`). Players pin per-step stops (e.g., opponent's `Upkeep`, `End of Combat`, own `End`) and toggle **Full Control** to hold priority across every APNAP window.
- **Animated Stack Rail**: Right-hand LIFO vertical stack column anchored to the 3D arena camera. Each pushed spell or ability expands with a glowing target tether to its chosen target(s), controller portrait, and live response timer.
- **Bezier Targeting Arcs**: Declaring attackers, blockers, or spell targets projects volumetric Bezier arcs anchored from the source permanent's 3D transform to the target's bounding anchor (or player avatar). Multi-block assignments render numbered damage-order ribbons.
- **Physics-Driven Card Gestures**: `avian3d 0.8` drives kinematic/spring targets for fanning cards in hand, peeking zoomed inspect cards, smooth Bezier draw flights, slight board tilt/recoil on heavy combat slams, and haptic-style camera micro-shake on Weakness Break or lethal hits.
- **Accessible Dual Control**: Every drag, arc, and hover action has an equivalent keyboard focus path and `AccessKit 0.24.1` node action so players using keyboards or screen readers have identical competitive speed and clarity.

---

## 4. Authoritative Rules Server & Hidden-Information Multiplayer

### 4.1 Deterministic State & Command Pipeline

```mermaid
sequenceDiagram
    participant C as Client (Bevy + bevy_replicon)
    participant S as Authoritative Server (ef-mtg-rules)
    participant P as Visibility Projector

    C->>S: GameCommand { seq, player_id, action, targets }
    S->>S: Validate priority holder, legality, mana payment (CR 601/602/605)
    S->>S: Mutate authoritative GameState & record deterministic event log
    S->>S: Loop CR 704.5 SBA checks + CR 603 trigger queue until quiescent
    S->>P: Project per-viewer RedactedGameView (per PlayerId + Spectator)
    P-->>C: Replicated delta + opaque CardBack slots for hidden zones
    Note over C: Reconciles local visual state;\nnever mutates rules truth locally
```

### 4.2 Hidden-Information Commander Replication Model

Traditional desktop card-engine clients often leak full board internals or block UI responsiveness behind synchronous modal dialogs. Elysian Fields enforces strict server-side information hiding and non-blocking event-driven UX:

| Zone / Fact | Owner | Opponents | Spectators (Default) |
| --- | --- | --- | --- |
| `Library` order & contents | Hidden (count + known scry/top-reveal subset) | Hidden (count only) | Hidden (count only) |
| `Hand` | Full card defs + playability hints | Opaque `CardBack(ObjectId)` count/order slots | Hidden unless broadcast delay/reveal mode |
| `Battlefield` (face-up) | Full permanent state, counters, damage | Full permanent state, counters, damage | Full permanent state |
| `Battlefield` (face-down) | True card def + face-down characteristics | Face-down proxy metadata only | Face-down proxy metadata only |
| `Graveyard` / `Exile` (public) | Full card defs | Full card defs | Full card defs |
| `Exile` (face-down) | Revealed only if viewer has permission | Opaque slot | Opaque slot |
| `Command` | Full commander def + tax + combat damage | Full commander def + tax + combat damage | Full commander def + tax + combat damage |
| `Stack` | Full item, chosen modes, targets | Full item, chosen modes, targets | Full item, chosen modes, targets |

- **Rollback-safe replays & reconnects**: Because `GameState` snapshots serialize deterministically via `serde` and every command is appended to a monotonic sequence log, disconnecting players can rejoin a 4-player Commander pod cleanly by restoring the latest redacted snapshot plus event tail.
- **Anti-cheat by construction**: Hidden card definitions never leave the server process unless the receiving `PlayerId` has an explicit CR reveal permission.

---

## 5. Dormant Healthcare / Clinic Crate Boundary

Elysian Fields shares a repository with the dormant clinical product suite (`ef-clinic-*`, `ef-mobile-*`, `ef-connected-care`, `ef-clinical-lib`, `ef-patient-bank`, `ef-extension`, `ef-public-site`). Strict product isolation rules keep these boundaries permanent:

1. **Zero game-to-clinic imports.** No crate under the 121-crate game subsystem (`ef-mtg-*`, `ef-story-duel`, `ef-story-campaign-ux`, `ef-stage3d-*`, `ef-roguelike-*`, `ef-pvpve-betrayal-engine`, `ef-raccoon-betrayal-director`, `ef-divergent-universe-equations`, `ef-currency-wars-market`, `ef-meta-progression`, `ef-render-viewport-plan`, `ef-qa-corpus-extended`, `ef-viewport-wgpu-bridge`, `ef-set-ingest-cli`, `ef-spectator-broadcast-ui`, `ef-live-client-loop`, `ef-live-window-bridge`, `ef-live-ai-director`, `ef-draft-sealed-engine`, `ef-ranked-season-ops`, `ef-studio-cli-bridge`, `ef-commander-deck-harvester`, `ef-xmage-log-oracle`, `ef-commander-full-corpus`, `ef-commander-chaos-simulator`, `ef-commander-permutation-matrix`, `ef-oracle-rule-compiler`, `ef-tabletop-hud-ux`, `ef-tutorial-campaign-coach`, `ef-corpus-ingestor-bridge`, `ef-hsrmd-stage-compiler`, `ef-audiobook-cast-export`, `ef-inscryption-genre-bridge`, `ef-holo-summon-director`, `ef-gpu-holo-summon-render`, `ef-board-clarity-governor`, `ef-recursive-subgame-engine`, `ef-layer-dependency-solver`, `ef-multiplayer-pod-server`, `ef-spatial-audio-director`, `ef-replay-theater-format`, `ef-upscaler-framegen-bridge`, `ef-vrm-summon-rig-bridge`, `ef-interactive-duel`, `ef-commander-ai-playtest`, `ef-hsr-planar-expansion`, `ef-hsr-story-campaign-complete`, `ef-playable-shell`, `ef-net-session-sync`, `ef-net-transport`, `ef-arena-telemetry-hud`, `ef-arena-playable-slice`, `ef-gpu-arena-verifier`, `ef-gpu-cloth-hair-compute`, `ef-gpu-pathtrace-tabletop`, `ef-formal-proofs`, `ef-loom-concurrency`, `ef-shader-lab`, `ef-neural-render-frontier`, `ef-virtual-geometry`, `ef-asset-streaming`, `ef-solari-lighting`, `ef-ecs-verifier`, `ef-gpu-ecs-swarms`, `ef-bevy-renderer`, `ef-gpu-offscreen`, `ef-currency-wars`, `ef-hsr-sets`, `ef-arena-ux`, `ef-arena-table-ux`, `ef-bevy-table-3d`, `ef-commander-lobby`, `ef-match-controller`, `ef-audio-director`, `ef-audio-playback-bridge`, `ef-voice-cast-bridge`, `ef-vfx-timeline`, `ef-qa-soak`, `ef-cloth-hair-sim`, `ef-render-pathtrace`, `ef-rig-anim`, `ef-diff-render`, `ef-diff-gameplay`, `ef-diff-gui`, `ef-gpu-golden`, `ef-campaign-meta`, `ef-asset-pipeline`, `ef-card-assets`, `ef-asset-baker`, `ef-lfs-publisher`, `ef-scene-studio`, `ef-release-packager`, `ef-desktop-wasm-runner`, `ef-engine-mcp`, `ef-tabletop-3d`, `ef-net-commander`, `ef-vfx-summon`, `ef-vrm-stage`, `ef-game-*`) may depend on any `ef-clinic-*`, `ef-mobile-*`, or clinical domain crate.
2. **Zero clinic-to-game imports.** Clinical crates never import Bevy game assets, card engines, or stage-play manifests.
3. **Feature & route gate only.** The game launcher exposes the clinic suite conceptually as an inactive, unmounted cartridge slot (see `INSCRYPTION_META_DESIGN.md`). Enabling any bridge requires an explicit workspace feature flag and separate authenticated process boundary so zero protected health data, clinical accounts, or clinical persistence ever enter a game bundle.
4. **Automated enforcement.** `ef-boundaries` validates dependency graphs and forbids cross-product leakage during workspace checks.

---

## 6. Workspace Crate Roadmap (`G0`–`G11`)

For the Wave `P1`–`P3` pre-production execution plan and vertical-slice exit criteria, see [`PREPRODUCTION_ROADMAP.md`](./PREPRODUCTION_ROADMAP.md). For 3D card/rig/shader/audio contracts and `/elysianfields` `wasm32` streaming budgets, see [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md). For headless 2D/3D/audio card asset production across the 246-card `PEN` set, see [`CARD_ASSET_PRODUCTION.md`](./CARD_ASSET_PRODUCTION.md). For offline 4-format MTG/HSR set importing, 3-tier synthesis, swarm worklists, and Git-LFS asset auditing, see [`MTG_IMPORTER_AND_LFS_ASSETS.md`](./MTG_IMPORTER_AND_LFS_ASSETS.md). For `120 Hz` hair, garment cloth, and physically-accurate stockings/fishnets simulation and shading, see [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md). For tiered hardware path tracing (`bevy_solari 0.20.1`), pluggable upscalers, neural rendering, demodulation guide buffers, and VRAM/frame-time budgets, see [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md). For three-domain differential testing (`ef-diff-render`, `ef-diff-gameplay`, `ef-diff-gui`), see [`DIFFERENTIAL_TESTING_FRAMEWORK.md`](./DIFFERENTIAL_TESTING_FRAMEWORK.md). For the cross-genre meta-campaign hub, production baking, bulk MTGJSON campaigns, Git-LFS staging promotion, multi-backend GPU golden ratchets, and **8-pillar `ef-game-app`**, see [`CAMPAIGN_AND_PRODUCTION_OPS.md`](./CAMPAIGN_AND_PRODUCTION_OPS.md). For the declarative scenario DSL (**40 scenarios**), multiplayer threat-assessment bot AI (**10 archetypes**), **14-format tournament corpus (`280` games)**, Swiss `OMW%` pairing, **37-tool CLI/MCP contract**, and **23/23 CI verify gate matrix**, see [`TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md`](./TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md) and [`ARENA_UX_AND_RULES_PARITY.md`](./ARENA_UX_AND_RULES_PARITY.md).

| Phase | Scope | Primary Crates / Artifacts | Exit Gate |
| --- | --- | --- | --- |
| **G0** | Foundation, clean-room specs, CR parser, headless MTG + Commander kernel, Stage3D v1.0 schema | `docs/game/*`, `ef-mtg-cr`, `ef-mtg-rules`, `ef-stage3d-core` | Offline `fmt`, `clippy -D warnings`, unit & CR integration tests green |
| **G1** | P0 core rules simulation, continuous effects / stack / trigger pipeline, single-player story encounters, 4-player Commander pod orchestrator, deterministic bot AI, and guided new-player tutorialization | `ef-mtg-rules` (expanded), `ef-mtg-tutorial`, `ef-story-duel`, `docs/game/TUTORIAL_AND_ONBOARDING.md` | Deterministic scenario suite covering layers 1–7, Weakness Break, Ultimate Energy, 5-lesson curriculum, story duels, and 4-seat Commander bot pods |
| **G2** | Headless game client harness & minimal playable 3D Duel Arena (`Bevy 0.20.1` + `avian3d 0.8` + `AccessKit 0.24.1`) | `ef-game-client` | Playable local duel (goldfish + AI sparring), auto-tapper preview, stack rail, targeting arcs |
| **G3** | Authoritative multiplayer server & 4-player Commander pod replication (`bevy_replicon 0.45`) with hidden-information projector | `ef-game-server`, `ef-game-net` | 4-client integration test proving zero hidden-info leaks, reconnect snapshot restore |
| **G4** | Parlor Car diegetic 3D hub, cross-genre campaign state, deck-modification anomalies, Spoiler Firewall progression | `ef-campaign-core`, Parlor Car scene module | End-to-end hub transition: Parlor Car → Duel Arena → Stage Play Theater → return |
| **G5** | Stage3D VTuber theater runtime, VRM/glTF avatars, spring-bone physics, ARKit-to-VRM lip-sync, dual-engine audio cues | `ef-stage3d-runtime`, `ef-audio-bridge` | 1:1 `audio_cue_id` playback sync, commercial fail-closed voice gate verified |
| **G6** | Planetary Set Packs 1–3 (`Herta Space Station`, `Jarilo-VI`, `Xianzhou Luofu`) + boss phase transforms & holographic summons | `assets/sets/*`, `ef-mtg-sets` | Playable prologue + first two arc campaigns, draft/deck validation green |
| **G7** | `Penacony` 250-card Commander draft set, allied-pair designated commanders, dynamic HOYO-MiX boss-phase audio transitions | `assets/sets/penacony/*`, draft engine | Full 4-player pod draft + sealed deck verification |
| **G8** | `Amphoreus` & `Planarcadia` sets, Elation meta-rule twists, full Books 1–4B Spoiler Firewall audit | `assets/sets/amphoreus/*`, `assets/sets/planarcadia/*` | Complete campaign arc progression + firewall lint pass |
| **G9** | `wasm32` web delivery optimization under `/elysianfields`, cross-platform packaging, AccessKit screen-reader certification, CI budget lock | `web/`, CI pipelines | Native + `wasm32` release parity within defined CI budgets |
| **G10** | Endgame roguelike loop: 3-plane Divergent & Simulated Universe DAG, Currency Wars economy/shop/Star-Merge/Bonds/synthesis, PvPvE betrayal layer, Threshold Protocol `0..=8`, 2–4p Co-Op Archenemy raids, and `GuidanceLevel` tooltips | `ef-roguelike-core`, `ef-currency-wars`, `ef-roguelike-pvpve`, `ef-roguelike-ui`, `docs/game/ENDGAME_ROGUELIKE.md` | Pure-Rust headless unit & integration suites green (`fmt`, `clippy -D warnings`, `test --offline`), zero `bevy_render`/`wgpu` deps |
| **G11** | `120 Hz` XPBD Cosserat hair, panel cloth & physically-accurate stockings/fishnets optics + tiered hardware path-tracing (`ef-render-pathtrace`), 19-bone humanoid FK/retargeting (`ef-rig-anim`), pluggable `UpscalerBackend`, NRC/NTC neural rendering & demodulation contracts, three-domain differential testing (`ef-diff-render`, `ef-diff-gameplay`, `ef-diff-gui`), cross-genre meta-campaign hub (`ef-campaign-meta`), production asset baking (`ef-asset-baker`), chunked bulk MTGJSON campaigns (`ef-mtg-bulk`), Git-LFS promotion/upload planning (`ef-lfs-publisher`), multi-backend GPU golden ratchets (`ef-gpu-golden`), declarative scenario DSL & 40 scenarios (`ef-mtg-scenario-dsl`), multiplayer threat-assessment bot AI (`ef-mtg-bot-ai`), 14-format tournament corpus & Swiss engine (`ef-mtg-tournament`), universal MTG engine/CLI/MCP (**154 tools**), offline 4-format set importer & Git-LFS auditor, asset pipeline, headless card asset generation (`PEN` 246-card set + 70-card planar expansion + 40 starter-world cards = **356 full-descriptor cards**), Scene Studio gizmos/inspector, Beyond-Arena 3D card models / swarm clarity / deckbuilder / interactive match replay (`ef-mtg-deckbuilder`, `ef-arena-table-ux`, `ef-match-controller`), headless Bevy 3D tabletop runtime (`ef-bevy-table-3d`), extended MTG CR mechanics (`ef-mtg-mechanics`), 2–6p Commander lobby (`ef-commander-lobby`), 5-world story campaign UX (`ef-story-campaign-ux`), adaptive HOYO-MiX audio director (`ef-audio-director`), offline voice cast bridge (`ef-voice-cast-bridge`), synchronized VFX choreography timeline (`ef-vfx-timeline`), live roguelike run engine (`ef-roguelike-run-engine`), 1v3 Trashy Raccoon PvPvE betrayal coordinator (`ef-pvpve-betrayal-engine`), ranked ladder / Ascension `A0`–`A20` / meta-progression (`ef-meta-progression`), universal 12-family card factory (`ef-mtg-card-factory`), multi-platform render viewport planner (`ef-render-viewport-plan`), 11-axis extended QA soak & readiness scorecard (`ef-qa-corpus-extended`), pass-descriptor bridge (`ef-viewport-wgpu-bridge`), resumable multi-set ingest (`ef-set-ingest-cli`), delayed spectator broadcast HUD (`ef-spectator-broadcast-ui`), live 10-screen client loop (`ef-live-client-loop`), Stage3D theater player (`ef-stage3d-theater-player`), 24-pod Commander AI playtest harness (`ef-commander-ai-playtest`), HSR +60 planar expansion (`ef-hsr-planar-expansion`), net session sync coordinator (`ef-net-session-sync`), accessible Arena telemetry HUD (`ef-arena-telemetry-hud`), GPU arena lifecycle verifier (`ef-gpu-arena-verifier`), cross-layer formal proofs (`ef-formal-proofs`), Loom async concurrency audit (`ef-loom-concurrency`), `naga 30.0.2` WGSL shader lab (`ef-shader-lab`), Bevy `0.20.1` 6-node `EfRenderGraph`/RTXDI 3.0 renderer plugin (`ef-bevy-renderer`), offscreen GPU capture harness (`ef-gpu-offscreen`), neural rendering frontier contracts (`ef-neural-render-frontier`), hierarchical virtual geometry & 64 KB residency pool (`ef-virtual-geometry`), GPU-driven virtual texturing & async streaming (`ef-asset-streaming`), Solari 0.20 lighting & PSR policy (`ef-solari-lighting`), static archetype ECS verification (`ef-ecs-verifier`), GPU-resident sub-ECS swarms (`ef-gpu-ecs-swarms`), full CR 613/614–616/727 rules parity (`ef-mtg-full-rules-audit`), live headless Bevy arena slice (`ef-arena-playable-slice`), complete 51-act / 416-card HSR story campaign (`ef-hsr-story-campaign-complete`), declarative `clap 4.6` CLI (`ef-cli`/`ef-game-app`), 6-mode playable shell (`ef-playable-shell`), exact CR 616 replacement DAG solver (`ef-mtg-subgames`), expanded G35/G37 formal proofs — Formal Proof Ratchet III (**26 Kani** / **19** in `ef-formal-proofs`, **12 Loom** / **7 async**, **44 Verus** / **72 VCs**, **67 Lean** theorems), interactive 6-mode duel (`ef-interactive-duel`), live Bevy `0.20.1` window bridge (`ef-live-window-bridge`), 6-scene GPU offscreen compute & hosiery PSR (`ef-gpu-offscreen`), framed 4p Commander/PvPvE transport loop & chaos soak (`ef-net-transport`), offline HOYO-MiX & Voicebox audio playback bridge (`ef-audio-playback-bridge`), 28,000-card 23-layout streaming catalog audit & coverage ratchet (`ef-mtg-catalog-scale`), 4-platform release packager with SHA-256 & CycloneDX 1.5 SPDX SBOM (`ef-release-packager`), 5-profile desktop/Wasm (`/elysianfields`) launch runner (`ef-desktop-wasm-runner`), 5-tier tactical live AI director with explainable decision traces (`ef-live-ai-director`), 8-player Booster Draft / 6-pack Sealed Pool & HSR Planar Expansion draft engine (`ef-draft-sealed-engine`), ranked season ladder / Glicko-2 / matchmaking / rewards / telemetry ops (`ef-ranked-season-ops`), RTX 4090 / CPU fallback Scenes 7 & 8 XPBD cloth and LSS hair compute (`ef-gpu-cloth-hair-compute`), declarative `clap 4.6` Asset Studio CLI bridge (`ef-studio-cli-bridge`), Formal Proof Ratchet IV (**30 Kani** / **23** in `ef-formal-proofs` + **7** in `ef-gpu-arena-verifier`, **54 Verus** / **88 VCs** across 7 modules, **84 Lean** theorems across 4 modules, 0 escapes), offline Commander deck harvester (`ef-commander-deck-harvester`), XMage Java DSL & multi-log differential oracle (`ef-xmage-log-oracle`), 28,000+ card greedy Commander set-cover & pairwise `t=2` corpus with monotonic ratchet (`ef-commander-full-corpus`), authoritative 4–6p Commander pod server (`ef-multiplayer-pod-server`), 3D VBAP 5.1 / Woodworth ITD spatial audio director (`ef-spatial-audio-director`), versioned `EFRP` replay theater format (`ef-replay-theater-format`), RTX 4090 / CPU fallback Scenes 9 & 10 path-traced tabletop & hosiery optics II (`ef-gpu-pathtrace-tabletop`), vendor-agnostic upscaler/frame-generation bridge (`ef-upscaler-framegen-bridge`), VRM summon rig/spring-bone/material bridge (`ef-vrm-summon-rig-bridge`), deterministic Oracle rule compiler (`ef-oracle-rule-compiler`), 1,000-pod headless multiplayer Commander chaos simulator (`ef-commander-chaos-simulator`), Formal Proof Ratchet V (**34 Kani** / **27** in `ef-formal-proofs` + **7** in `ef-gpu-arena-verifier`, **66 Verus** across 8 modules, **105 Lean** theorems across 5 modules, 0 escapes), tabletop HUD UX (`ef-tabletop-hud-ux`), 5-lesson / 20-step tutorial campaign coach (`ef-tutorial-campaign-coach`), 5-source offline corpus ingestor bridge (`ef-corpus-ingestor-bridge`), dual-format HSR-MD Stage3D compiler (`ef-hsrmd-stage-compiler`), `calibre-studio` audiobook cast export (`ef-audiobook-cast-export`), Inscryption-style 6-node genre transition bridge (`ef-inscryption-genre-bridge`), holographic summon director (`ef-holo-summon-director`), RTX 4090 Scene 11 volumetric holographic summon compute (`ef-gpu-holo-summon-render`), dynamic board clarity governor (`ef-board-clarity-governor`), deep nested CR 727 recursive subgame engine (`ef-recursive-subgame-engine`), full CR 613.1–613.11 / CR 613.8 layer dependency solver (`ef-layer-dependency-solver`), cross-card wild-card Commander permutation matrix (`ef-commander-permutation-matrix`), Divergent Universe 12-Path equation engine (`ef-divergent-universe-equations`), Currency Wars conserved integer market & blind auction (`ef-currency-wars-market`), Trashy Raccoon 1v3 betrayal director & 200-raid fairness soak (`ef-raccoon-betrayal-director`), Formal Proof Ratchet VI (`FV6`: `38` Kani / `76` Verus / `123` Lean / `15` Loom / `10` async), unified 3-domain differential triad harness (`ef-diff-triad-harness`), end-to-end live release gate (`ef-live-release-gate`) & **39-pillar `ef-game-app`** | `ef-cloth-hair-sim`, `ef-render-pathtrace`, `ef-rig-anim`, `ef-diff-render`, `ef-diff-gameplay`, `ef-diff-gui`, `ef-campaign-meta`, `ef-asset-baker`, `ef-mtg-bulk`, `ef-lfs-publisher`, `ef-gpu-golden`, `ef-mtg-scenario-dsl`, `ef-mtg-bot-ai`, `ef-mtg-tournament`, `ef-tabletop-3d`, `ef-bevy-table-3d`, `ef-net-commander`, `ef-vfx-summon`, `ef-vfx-timeline`, `ef-audio-director`, `ef-voice-cast-bridge`, `ef-vrm-stage`, `ef-game-app`, `ef-mtg-subgames`, `ef-mtg-oracle`, `ef-mtg-corpus`, `ef-mtg-importer`, `ef-mtg-mechanics`, `ef-commander-lobby`, `ef-story-campaign-ux`, `ef-roguelike-run-engine`, `ef-pvpve-betrayal-engine`, `ef-meta-progression`, `ef-mtg-card-factory`, `ef-mtg-catalog-scale`, `ef-release-packager`, `ef-desktop-wasm-runner`, `ef-live-ai-director`, `ef-draft-sealed-engine`, `ef-ranked-season-ops`, `ef-gpu-cloth-hair-compute`, `ef-studio-cli-bridge`, `ef-commander-deck-harvester`, `ef-xmage-log-oracle`, `ef-commander-full-corpus`, `ef-multiplayer-pod-server`, `ef-spatial-audio-director`, `ef-replay-theater-format`, `ef-gpu-pathtrace-tabletop`, `ef-upscaler-framegen-bridge`, `ef-vrm-summon-rig-bridge`, `ef-oracle-rule-compiler`, `ef-commander-chaos-simulator`, `ef-tabletop-hud-ux`, `ef-tutorial-campaign-coach`, `ef-corpus-ingestor-bridge`, `ef-hsrmd-stage-compiler`, `ef-audiobook-cast-export`, `ef-inscryption-genre-bridge`, `ef-holo-summon-director`, `ef-gpu-holo-summon-render`, `ef-board-clarity-governor`, `ef-recursive-subgame-engine`, `ef-layer-dependency-solver`, `ef-commander-permutation-matrix`, `ef-divergent-universe-equations`, `ef-currency-wars-market`, `ef-raccoon-betrayal-director`, `ef-diff-triad-harness`, `ef-live-release-gate`, `ef-render-viewport-plan`, `ef-qa-corpus-extended`, `ef-viewport-wgpu-bridge`, `ef-set-ingest-cli`, `ef-spectator-broadcast-ui`, `ef-live-client-loop`, `ef-stage3d-theater-player`, `ef-commander-ai-playtest`, `ef-hsr-planar-expansion`, `ef-net-session-sync`, `ef-arena-telemetry-hud`, `ef-gpu-arena-verifier`, `ef-formal-proofs`, `ef-loom-concurrency`, `ef-shader-lab`, `ef-neural-render-frontier`, `ef-virtual-geometry`, `ef-asset-streaming`, `ef-solari-lighting`, `ef-ecs-verifier`, `ef-gpu-ecs-swarms`, `ef-mtg-full-rules-audit`, `ef-arena-playable-slice`, `ef-hsr-story-campaign-complete`, `ef-playable-shell`, `ef-interactive-duel`, `ef-live-window-bridge`, `ef-net-transport`, `ef-audio-playback-bridge`, `ef-bevy-renderer`, `ef-gpu-offscreen`, `ef-asset-pipeline`, `ef-card-assets`, `ef-scene-studio`, `ef-engine-mcp`, `docs/game/HAIR_CLOTH_HOSIERY_SPEC.md`, `docs/game/PATH_TRACING_NEURAL_RENDERING.md`, `docs/game/DIFFERENTIAL_TESTING_FRAMEWORK.md`, `docs/game/CAMPAIGN_AND_PRODUCTION_OPS.md`, `docs/game/TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md`, `docs/game/UNIVERSAL_MTG_ENGINE_AND_MCP.md`, `docs/game/ASSET_TOOLING_AND_BEVY_STUDIO.md`, `docs/game/CARD_ASSET_PRODUCTION.md`, `docs/game/MTG_IMPORTER_AND_LFS_ASSETS.md`, `docs/game/BEVY_3D_TABLETOP_RUNTIME.md`, `docs/game/AUDIO_VFX_CHOREOGRAPHY.md`, `docs/game/ROGUELIKE_ENDGAME_AND_PVPVE.md`, `docs/game/UNIVERSAL_CARDS_AND_RENDER_PIPELINE.md`, `docs/game/FORMAL_VERIFICATION_STANDARDS.md`, `docs/game/BEVY_LIVE_RENDERER_ARCHITECTURE.md`, `docs/game/NEURAL_RENDERING_FRONTIER_2026.md`, `docs/game/VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md`, `docs/game/SOLARI_020_LIGHTING_AND_PSR.md`, `docs/game/FORMAL_ECS_AND_GPU_SWARMS.md`, `docs/game/PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md`, `docs/game/CLAP_CLI_AND_PLAYABLE_SHELL.md`, `docs/game/INTERACTIVE_PLAYABLE_BUILD.md`, `docs/game/RELEASE_PACKAGING_AND_28K_CATALOG.md`, `docs/game/DRAFT_LIVE_AI_AND_RANKED_OPS.md`, `docs/game/STUDIO_CLI_AND_RTX4090_CLOTH_HAIR.md`, `docs/game/FULL_CARD_COMMANDER_CORPUS_AND_LOG_ORACLES.md`, `docs/game/MULTIPLAYER_POD_AUDIO_AND_REPLAY.md`, `docs/game/RTX4090_PATHTRACE_HOSIERY_AND_VRM_SUMMONS.md`, `docs/game/ORACLE_COMPILER_CHAOS_SIM_AND_FV5.md`, `docs/game/TABLETOP_UX_TUTORIAL_AND_CORPUS_BRIDGE.md`, `docs/game/HSRMD_STAGE3D_AUDIOBOOK_AND_GENRE_BRIDGE.md`, `docs/game/HOLO_SUMMON_AND_BOARD_CLARITY.md`, `docs/game/RECURSIVE_SUBGAMES_AND_PERMUTATION_CORPUS.md`, `docs/game/DIVERGENT_UNIVERSE_AND_RACCOON_PVPVE.md`, `docs/game/FORMAL_RATCHET_VI_AND_RELEASE_GATE.md` | All **123 game crates** (`109` headless + `14` ECS/renderer/GPU/app) green offline (`fmt`, `clippy -D warnings`, `test --offline`), **137/137 CI verify gates**, 39-pillar vertical slice (`--play-mode`, `--render-offscreen`), Formal Proof Ratchet VI (`FV6`: 38 Kani / 76 Verus / 123 Lean / 15 Loom / 10 async, 0 escapes), 28k catalog ratchet (`8335`/`8663` bps), 28k Commander corpus ratchet (`28,000/28,000` in `57` 4p pods, `364/364` pairwise `t=2`) & clean-room doc/link verification passing |

---

## 7. Unified G51–G66 Desktop, Multiplayer, Modes & WASM Layer

Built directly on top of the post-G50 engine snapshot, **164 typed MCP tools** (`ef-engine-mcp` / `ef-cli`) and **44 vertical-slice pillars** (`ef-game-app --headless-vertical-slice`) unify first-class native desktop play, multi-room dedicated Commander networking, Browser WASM delivery, rich card rendering/explanation, and parallel worktree orchestration:

| Crate | Layer | Role |
| --- | --- | --- |
| `ef-commander-dedicated-server` | Multiplayer | Multi-room dedicated Commander TCP server, Rule-0 sync, spectator redaction, reconnect catch-up, and `.efreplay` verification |
| `ef-commander-tcp-net` | Multiplayer | Live EFNT framed TCP pod server and non-blocking client transport |
| `ef-ws-multiplayer-gateway` | Web / Multiplayer | COOP/COEP/CSP static web bundle server and RFC 6455 `/ws` relay to upstream dedicated server |
| `ef-arena-bevy-gui` | Desktop GUI | Native Bevy desktop Arena Commander client (`SoloVsBots`, `HostPod`, `JoinPod`, `ConnectDedicatedServer`) |
| `ef-arena-deckbuilder-ui` | Desktop / Web UI | Interactive Commander deckbuilder, legality diagnostics, Rule-0 overrides, and MTGA import/export |
| `ef-decklist-import` | Deckbuilder | 13-format external decklist parser and round-trip validator (`--import-deck`, `--deck-format`) |
| `ef-commander-deck-compiler` | Deckbuilder | Deck compilation, color-identity legality, mana curve, and analytics |
| `ef-card-renderer-core` | Rendering | Deterministic multi-LOD SVG card renderer with bounds and overlap checks |
| `ef-rich-card-text` | Rendering | Rich oracle/flavor text tokenizer, auto-fit layout, WCAG symbol contrast, and XML-safe SVG output |
| `ef-mechanic-explainer` | UX / Onboarding | Mechanic catalog, interaction tips, rejection-code explanations, and tooltip stacks |
| `ef-hsr-story-mode-campaign` | Modes | 6-chapter HSR planetary story campaign with boss phases and Spoiler Firewall checks |
| `ef-divergent-roguelike-session` | Modes | Divergent Universe roguelike session engine with resonances, dual-path equations, and ledger invariants |
| `ef-pvpve-raccoon-mode` | Modes | 1v3 Trashy Raccoon betrayal raid mode with Turn-1 anti-griefing and conserved vault/bounty accounting |
| `ef-commander-smart-bots` | AI | Redacted-snapshot smart Commander bots across 5 HSR character personalities |
| `ef-interactive-tutorial-flow` | Onboarding | 5-chapter interactive tutorial flow with mistake undo, 3-tier hints, and save round-trips |
| `ef-wasm-web-client` | Web | `wasm32-unknown-unknown` Browser client with wide-viewport Inspector drawer reflow and live `/ws` play |
| `ef-design-workbench` | Authoring | Parallel custom card pack merger, validator, and deterministic balance analytics |
| `ef-swarm-worktree` | Tooling | `ef-worktree` parallel git worktree orchestrator and safety invariant checker |

---

## 8. Unified G65–G75 Player UX, Limited, Cosmetics, Mobile, Spectator & Mulligan Coach Layer

Built directly on top of the G51–G66 layer, the workspace now spans **207 workspace members** (**200 `ef-*` crates**, **180 game crates**, **133** `#![forbid(unsafe_code)]` game crates locked in `formal/tcb-ratchet.json` and **135** live including `ef-mulligan-keep-coach` and `ef-wasm-web-client`), **164 typed MCP tools**, **137/137 CI verify gates**, and **49/49 headless vertical-slice pillars** (`ef-game-app --headless-vertical-slice`), with **Formal Proof Ratchet VI (`FV6`)** locked at `38` Kani harnesses / `76` Verus `proof fn`s / `123` Lean 4 theorems / `15` Loom 0.7 models (`10` async) and `0` proof escapes:

| Pillar | Crate | Layer | Role |
| --- | --- | --- | --- |
| 45 | `ef-deck-collection-manager` | Deck / Collection | Persistent multi-deck vault, tags/favorites, bracket scoring, goldfish simulator, ownership gaps, and Markdown shopping list |
| 45 | `ef-deck-upgrade-advisor` | Deck / Advisor | Decklist v1→v2 diffing, ratio/mana-base audits, color-identity delta, and legal upgrade recommendations |
| 45 | `ef-card-search-filter` | Search / Catalog | Structured MTG/HSR query parser, predicate evaluator, facet counts, and deterministic catalog filtering |
| 46 | `ef-hsr-set-dfc-sagas` | HSR Sets | `EFX` double-faced transform commanders, Planeswalker commanders, Saga enchantments, precons, and balance analytics |
| 46 | `ef-draft-sealed-gui-ux` | Limited UX | 8-player Booster Draft (L-R-L passing, pack redaction, auto-pick) and 6-pack Sealed Pool auto-builder with land suggestions |
| 46 | `ef-sideboard-bo3-ux` | Tournament UX | Best-of-3 sideboard swaps, play/draw locks, companion legality re-check, match scoreboard, and clean post-match revert |
| 47 | `ef-commander-politics-hud` | Multiplayer UX | 4-player Commander politics deals, reputation ledger, commander damage/poison alerts, and table threat radar |
| 47 | `ef-stack-trigger-ux` | Rules UX | LIFO stack tower, CR 603.3b trigger ordering, Arena priority hold modes, and modal/X/commander-tax cost breakdown |
| 47 | `ef-arena-board-presets` | Tabletop UX | Camera/layout presets, zone browser with face-down Exile redaction, 500-token stack grouping, and 12 counter badges |
| 48 | `ef-commander-matchmaker` | Matchmaking | Pod matchmaking queue, Swiss Bo3 & Commander pod standings, leaderboard rankings, and season rollover summaries |
| 48 | `ef-quests-mastery-pass` | Progression | Daily/weekly quests with rerolls, Trailblaze Mastery pass levels, achievements, cosmetics, currencies, and checksummed envelopes |
| 48 | `ef-cosmetics-playmats` | Cosmetics | Sleeves, playmats, card-style SVG overlays, avatars, titles, board-pet fidgets, reduced motion, and Commercial fallback |
| 49 | `ef-mobile-touch-shell` | Mobile UX | Responsive layout breakpoints, gesture actions, handedness-aware phase ring, zoom controls, and thermal frame pacing |
| 49 | `ef-voice-emote-director` | Audio / Emotes | 12-event voice/emote catalog, OmniVoice tags, cooldowns/preemption, ducking envelope, and fail-closed Commercial fallback |
| 49 | `ef-live-match-spectator-hud` | Broadcast UX | Delay-gated spectator HUD, anti-snipe hand redaction, conserved `10_000` bps win-prob sparklines, and highlight bookmarks |

Three additional `#![forbid(unsafe_code)]` support crates (`ef-combat-choreography-ux`, `ef-procedural-card-art`, and `ef-turn-phase-cinema-ux`) also entered the protected TCB baseline, bringing `formal/tcb-ratchet.json` from `115` to **`133`** protected crates with zero escapes or regressions.

### G73–G75 Additions (Priority Ergonomics, QA Gauntlets & Mulligan Coach)

| Wave | Component / Crate | Role |
| --- | --- | --- |
| G73 | `ef-stack-trigger-ux`, `ef-commander-dedicated-server`, `ef-arena-bevy-gui`, `ef-wasm-web-client` | Smart Auto-Pass (`auto_pass_no_moves` / `SetAutoPassNoMoves`), Full Control toggle, full G67–G72 Arena suite mounted in both Desktop Bevy and Browser WASM, and per-object SVG `art_seed` salting |
| G74 | `ef-release-packager` + Desktop/Story/Roguelike/Betrayal QA suites | Cross-platform bundle manifests & compliance gate, headless Bevy `0.20.1` Desktop GUI frame-step harness, and full Story, Divergent Roguelike, and PvPvE Betrayal playthrough gauntlets |
| G75 | `ef-mulligan-keep-coach` (`#![forbid(unsafe_code)]`) | Deterministic `wasm32`-clean opening-hand keep scorer (`0..=10_000` bps), beginner verdicts, coaching tips, and London mulligan bottom-card picker |
| G75 | `ef-commander-dedicated-server/tests/commander_stress_corpus.rs` | Deterministic 16-game 4p Commander stress corpus, `.efreplay` round-trip verification, spectator redaction checks, and Smart Auto-Pass parity test |

For step-by-step offline launch instructions covering Desktop, Dedicated TCP/WS Commander, Browser WASM, Smart Auto-Pass/Full Control, Mulligan Coach, and the 16-game stress corpus, see [`DESKTOP_AND_WEB_PLAYTEST_GUIDE.md`](./DESKTOP_AND_WEB_PLAYTEST_GUIDE.md).
