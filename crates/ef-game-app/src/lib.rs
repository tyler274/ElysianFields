//! Runnable Elysian Fields headless vertical-slice orchestration library.
//!
//! Unites all forty-nine vertical-slice pillars on top of Bevy `0.20.1`, Avian `0.8`,
//! `bevy_replicon 0.45`, and `AccessKit 0.24.1` without requiring a GPU or window:
//! 1. Act 0 Herta Space Station guided tutorial (`ef-game-shell`, `ef-arena-ux`,
//!    `ef-tabletop-3d`, `ef-vfx-summon`)
//! 2. 4-player Commander skirmish with fog-of-war redaction (`ef-net-commander`,
//!    `ef-mtg-politics`, `ef-mtg-rules`)
//! 3. Plane 1 Divergent Universe + Currency Wars + Trashy Raccoon PvPvE
//!    (`ef-roguelike-core`, `ef-currency-wars`, `ef-roguelike-pvpve`)
//! 4. Stage3D animated play theater with VRM pose mapping and loopback Voicebox
//!    cue validation (`ef-stage3d-core`, `ef-vrm-stage`)
//! 5. Dormant clinic cartridge isolation and AccessKit region verification
//!    (`ef-game-shell`, `accesskit`)
//! 6. Universal MTG subgames/layers, Oracle showcase compilation, Judge Scenarios,
//!    and Penacony/Planar catalogs + Commander Draft (`ef-mtg-subgames`,
//!    `ef-mtg-oracle`, `ef-mtg-corpus`, `ef-hsr-sets`)
//! 7. Path-tracing tier/BVH/hosiery/budget audits, 19-bone humanoid retargeting
//!    with cloth-capsule export, and Scene Studio gizmo/undo/inspector/hot-reload
//!    (`ef-render-pathtrace`, `ef-rig-anim`, `ef-cloth-hair-sim`, `ef-scene-studio`)
//! 8. Meta-campaign progression & save integrity, sample production asset baking,
//!    bulk MTG coverage ratchet, Git-LFS CDN pack/upload planning, and GPU golden
//!    baseline verification (`ef-campaign-meta`, `ef-asset-baker`, `ef-mtg-bulk`,
//!    `ef-lfs-publisher`, `ef-gpu-golden`)
//! 9. Beyond-Arena animated 3D card models, extreme token/combo clarity, London
//!    Mulligan + Bo3 sideboard deckbuilder, and interactive match replay parity
//!    (`ef-mtg-deckbuilder`, `ef-arena-table-ux`, `ef-match-controller`)
//! 10. Bevy 3D tabletop runtime, extended MTG mechanics parity suite, 4-player
//!     Commander lobby (Rule 0, redaction, timers, emotes, reconnect, spectator
//!     delay), and 5-world HSR story campaign across all 356 cards
//!     (`ef-bevy-table-3d`, `ef-mtg-mechanics`, `ef-commander-lobby`,
//!     `ef-story-campaign-ux`)
//! 11. Adaptive HOYO-MiX audio director (`-6.0 dB` ducking + Boss Phase 2
//!     stinger + fail-closed commercial voice gate), offline 9-speaker voice
//!     cast bridge (non-verbal tags, lexicon overrides, monotonic subtitles),
//!     and synchronized VFX choreography (`Cinematic`/`FastTurbo`/
//!     `InstantTacticalSkip` `0ms` blocking) (`ef-audio-director`,
//!     `ef-voice-cast-bridge`, `ef-vfx-timeline`)
//! 12. Branching roguelike run engine & daily challenge seed verification,
//!     4-player PvPvE Trashy Raccoon betrayal across all 3 outcomes with strict
//!     economy conservation, and meta-progression ranked ladder / Ascension /
//!     cosmetic unlock / tamper-evident v2 save round-trip
//!     (`ef-roguelike-run-engine`, `ef-pvpve-betrayal-engine`,
//!     `ef-meta-progression`)
//! 13. Universal 12-family card factory, multi-platform render viewport plan
//!     with anisotropic hosiery passes, and 11-axis extended QA soak + release
//!     readiness scorecard (`ef-mtg-card-factory`, `ef-render-viewport-plan`,
//!     `ef-qa-corpus-extended`)
//! 14. Compiled cross-platform pass-descriptor bridge with 48 B 16-byte-aligned
//!     hosiery uniforms, resumable multi-set offline ingest with LFS OID dedup,
//!     and delay-gated spectator broadcast HUD with exact integer win-prob
//!     trendlines and clip bookmark reels (`ef-viewport-wgpu-bridge`,
//!     `ef-set-ingest-cli`, `ef-spectator-broadcast-ui`)
//! 15. Live 10-screen client loop FSM with pause/resume/reconnect lifecycle,
//!     synchronized Stage3D theater playback with visemes, Spoiler Firewall,
//!     Commercial audio gate & 0 ms skip, and 24-pod seeded 4p Commander AI
//!     playtest fairness & replay parity (`ef-live-client-loop`,
//!     `ef-stage3d-theater-player`, `ef-commander-ai-playtest`)
//! 16. HSR +60 planar card expansion (`BLB`, `XZA`, `AMC`, `AEC`; 416 combined
//!     unique IDs) with Spoiler Firewall, authoritative multiplayer Commander
//!     delta-snapshot sync with per-seat redaction, reconnect catch-up & desync
//!     recovery, and accessible Arena telemetry HUD across 5 color-vision
//!     profiles with 1,000-token LOD budget & hesitation hints
//!     (`ef-hsr-planar-expansion`, `ef-net-session-sync`,
//!     `ef-arena-telemetry-hud`)
//! 17. Fixed-budget GPU arena lifecycle verifier (multi-platform VRAM caps,
//!     48 B / 16 B-aligned hosiery uniforms, 300-frame zero-leak soak),
//!     cross-layer formal invariant suite (10 engine/net/UI models), and
//!     Loom lock-free & async concurrency audit (`ef-gpu-arena-verifier`,
//!     `ef-formal-proofs`, `ef-loom-concurrency`)
//! 18. Live WGSL shader lab validation (9 naga-checked shaders, 48 B hosiery
//!     & 64 B `UnifiedPathReservoir` ABI), Bevy `0.20.1` 6-node `EfRenderGraph`
//!     with zero-growth double-buffered extraction, 300-frame profiler, RTXDI
//!     3.0 `ReconnectionMode::Footprint`, and DLSS-RR auto-decorrelation, plus
//!     4-scene 512x512 offscreen GPU capture with zero leaked bytes
//!     (`ef-shader-lab`, `ef-bevy-renderer`, `ef-gpu-offscreen`)
//! 19. Neural rendering frontier: `TTB-DVSM` `O(1)` fast-weight novel-view
//!     synthesis (`kv_cache_bytes == 0`), *DiffusionRenderer* 5-channel inverse
//!     G-buffer and 4-preset forward relight manifest, Linear Swept Spheres
//!     (LSS) hair and hosiery-cord primitives, `8DNA` cooperative-vector neural
//!     BRDF MLP, and multi-layer reservoir splatting disocclusion thresholds
//!     (`ef-neural-render-frontier`)
//! 20. Virtual geometry & asset streaming: hierarchical meshlet DAG
//!     (`64`-`128` tris/cluster), `<= 1.0 px` SSE gap-free cut selection, skinned
//!     meshlet assemblies, `64 KB` demand-paged cluster residency pool, sparse
//!     virtual texturing (`16x` anisotropic border `>= 4 px`), per-frame upload
//!     caps (`<= 4 MiB` Desktop, `<= 1.5 MiB` Mobile/WebGPU), and fence-pinned
//!     LRU eviction (`ef-virtual-geometry`, `ef-asset-streaming`)
//! 21. Solari 0.20 lighting & PSR policy: upstream `bevy_light` planetary presets,
//!     `OffWithDlssRr45` default vs `UnifiedOptIn` / `DisabledMobileWebGpu` policy,
//!     banned spatial radius halving, dielectric specular boost, dual-TLAS zero-leak
//!     ping-pong audit, extended PSR/hosiery routing, 2D envmap CDF NEE, and exact
//!     VRPT ray-budget conservation (`ef-solari-lighting`)
//! 22. Formal archetype ECS verification & GPU-resident sub-ECS swarms: static
//!     concurrent & residual dirty-set conflict detection on `EfRenderGraph` and
//!     `ef-live-client-loop`, 120-frame 1,024-token + 2,048-VFX SoA ping-pong
//!     compaction soak, 48 B 16-byte-aligned `FrameStatGpu` ring, and exact arena
//!     zero-leak conservation (`ef-ecs-verifier`, `ef-gpu-ecs-swarms`)
//! 23. Full CR 613/614-616/727 rules parity, playable Bevy arena slice & complete
//!     Book 1-5B HSR story campaign: 112 deterministic rules/Commander fixtures,
//!     onboarding/tutorial/match/rematch + 1,000-token GPU swarm clarity + static
//!     and runtime ECS schedule audit, and 7 Main Books + 16 Novellas (51 acts,
//!     416 unique cards, Spoiler Firewall, Commercial narrator fallback & 0 ms skip)
//!     (`ef-mtg-full-rules-audit`, `ef-arena-playable-slice`,
//!     `ef-hsr-story-campaign-complete`)
//! 24. Declarative `clap 4.6` playable shell & exact CR 616 replacement DAG solver:
//!     6-mode launcher, `SaveProfileV1` atomic backup recovery, keyboard parity,
//!     `0 ms` instant skip, Desktop & Mobile/WebGPU streaming budgets, Spoiler
//!     Firewall archive block, *Doubling Season* + *Hardened Scales* exact global
//!     optima (`8`/`7` at `amount=3`, `4`/`3` at `amount=1`), and expanded G35
//!     Kani/Loom counts (`ef-playable-shell`, `ef-mtg-subgames`, `ef-formal-proofs`,
//!     `ef-loom-concurrency`)
//! 25. Interactive playable build & 6-scene GPU offscreen compute: 6-mode
//!     `InteractiveSession` showcase with replay determinism & `SaveProfileV1`
//!     round-trips, `InteractiveSession -> WindowBridge` adapter, live headless
//!     Bevy `0.20.1` window bridge (AccessKit `0.24.1`, 5 input families, `0 ms`
//!     skip), and 6-scene `ef-gpu-offscreen` suite (canonical 4 + Scene 5
//!     1,024-entity GPU-ECS swarm compute + Scene 6 hosiery/foil PSR, zero leaks)
//!     (`ef-interactive-duel`, `ef-live-window-bridge`, `ef-gpu-offscreen`)
//! 26. Live multiplayer transport, offline audio playback bridge & Formal Proof
//!     Ratchet III: framed 4p Commander & PvPvE Trashy Raccoon zero-leak loop
//!     with reconnect catch-up and SplitMix64 chaos soak (`ef-net-transport`),
//!     offline HOYO-MiX equal-power Phase 1->2 crossfade, `-6.0 dB` ducking,
//!     `288,044 B` 24 kHz stereo WAV & fail-closed `Commercial` voice fallback
//!     (`ef-audio-playback-bridge`), and Formal Proof Ratchet III (`19` Kani
//!     in `ef-formal-proofs` / `26` workspace total, `44` Verus / `72` VCs,
//!     `67` Lean 4.35.0 theorems)
//! 27. 28,000-card catalog scale audit, 4-platform release packaging & desktop/Wasm
//!     runner: 28,000 streamed cards across all 23 layouts and 12 mechanic families
//!     passing `formal/mtg-catalog-ratchet.json` (`ef-mtg-catalog-scale`), 4-platform
//!     bundle manifests with FIPS 180-4 SHA-256 checksums and CycloneDX 1.5 SPDX SBOM
//!     verification (`ef-release-packager`), and 5-profile desktop/Wasm
//!     (`/elysianfields`) launch validation with fail-closed probes
//!     (`ef-desktop-wasm-runner`)
//! 28. Live AI director, 8-player Booster Draft / 6-pack Sealed Pool & ranked season
//!     ops: 5-tier bounded tactical search with explainability, live InteractiveSession
//!     integration, and 4-pod playtest check (`ef-live-ai-director`), deterministic
//!     360-card 8-player Booster Draft, 90-card Sealed Pool & HSR Planar Expansion
//!     draft (`ef-draft-sealed-engine`), and Glicko-2 ladder, 4p zero-sum conservation,
//!     promotion shields, idempotent rewards, soft reset, checksummed save sync,
//!     widening matchmaking & offline telemetry rollups (`ef-ranked-season-ops`)
//! 29. RTX 4090 / CPU fallback cloth & hair compute, Asset Studio CLI bridge & Formal
//!     Proof Ratchet IV: Scenes 7 & 8 XPBD cloth (`16x16`) and LSS hair (`32x8`) compute
//!     with strict `naga 30.0.2` validation, zero NaN, and zero arena leaks
//!     (`ef-gpu-cloth-hair-compute`), declarative `clap 4.6` 7-subcommand workflow bridge
//!     unifying 7 studio crates with signed manifests and Commercial gate
//!     (`ef-studio-cli-bridge`), and Formal Proof Ratchet IV (`kani>=30`, `verus>=54`,
//!     `lean>=84`, `ef-formal-proofs`)
//! 30. Full-card Commander corpus & differential log oracles: offline Moxfield /
//!     Archidekt / EDHREC / Commander Spellbook deck harvester
//!     (`ef-commander-deck-harvester`), XMage Java DSL transpiler & Card-Forge / MTGO /
//!     Cockatrice differential log oracle (`ef-xmage-log-oracle`), and 28,000+ card greedy
//!     Commander set-cover, pairwise `t=2` covering array & monotonic coverage ratchet
//!     (`ef-commander-full-corpus`)
//! 31. Authoritative 4-6p Commander pod server, 3D VBAP/ITD spatial audio director &
//!     versioned `EFRP` replay theater format (`ef-multiplayer-pod-server`,
//!     `ef-spatial-audio-director`, `ef-replay-theater-format`)
//! 32. RTX 4090 / CPU fallback path-traced tabletop & hosiery optics II (Scenes 9 & 10),
//!     vendor-agnostic upscaler/frame-generation bridge & VRM summon rig bridge
//!     (`ef-gpu-pathtrace-tabletop`, `ef-upscaler-framegen-bridge`,
//!     `ef-vrm-summon-rig-bridge`)
//! 33. Deterministic Oracle rule compiler, 1,000-pod headless multiplayer Commander chaos
//!     simulator & Formal Proof Ratchet V (`ef-oracle-rule-compiler`,
//!     `ef-commander-chaos-simulator`, `ef-formal-proofs`)
//! 34. Tabletop HUD UX, progressive tutorial campaign coach & 5-source offline corpus
//!     ingestor bridge (`ef-tabletop-hud-ux`, `ef-tutorial-campaign-coach`,
//!     `ef-corpus-ingestor-bridge`)
//! 35. Dual-format HSR-MD Stage3D compiler, `calibre-studio` audiobook cast export &
//!     Inscryption-style 6-node genre transition bridge (`ef-hsrmd-stage-compiler`,
//!     `ef-audiobook-cast-export`, `ef-inscryption-genre-bridge`)
//! 36. Holographic summon director choreography, RTX 4090 Scene 11 volumetric holographic
//!     summon compute & dynamic board clarity governor (`ef-holo-summon-director`,
//!     `ef-gpu-holo-summon-render`, `ef-board-clarity-governor`)
//! 37. Deep nested CR 727 recursive subgame engine, full CR 613.1-613.11 / CR 613.8 layer
//!     dependency solver & wild-card Commander permutation matrix (`ef-recursive-subgame-engine`,
//!     `ef-layer-dependency-solver`, `ef-commander-permutation-matrix`)
//! 38. Divergent Universe 12-Path equation engine, Currency Wars conserved integer market &
//!     blind auction, and Trashy Raccoon 1v3 betrayal director with 200-raid fairness soak
//!     (`ef-divergent-universe-equations`, `ef-currency-wars-market`,
//!     `ef-raccoon-betrayal-director`)

#![forbid(unsafe_code)]

pub mod startup_services;
pub use startup_services::{
    LiveTabletopServicesPlugin, SpatialAudioStartupState, attach_live_tabletop_services,
    build_live_tabletop_services_app, compute_thunder_delay_ms_finite,
    sync_spatial_audio_from_visual_fidelity_system,
};

mod vertical_slice;
pub use vertical_slice::*;
