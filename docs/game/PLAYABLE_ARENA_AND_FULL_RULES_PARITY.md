# Playable Arena, Full Rules Parity & Complete Story Campaign

Authoritative specification for the three Milestone **G34** showcase crates uniting full MTG Comprehensive Rules parity, the live headless Bevy `0.20.1` playable arena slice with 1,000-token GPU swarm clarity, and the complete Book 1–5B (`v1.0`–`v4.8`) HSR story campaign inside the **82-crate** Elysian Fields game subsystem.

Related specs: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`FORMAL_ECS_AND_GPU_SWARMS.md`](./FORMAL_ECS_AND_GPU_SWARMS.md) · [`ARENA_UX_AND_RULES_PARITY.md`](./ARENA_UX_AND_RULES_PARITY.md) · [`TUTORIAL_AND_ONBOARDING.md`](./TUTORIAL_AND_ONBOARDING.md) · [`BEVY_3D_TABLETOP_RUNTIME.md`](./BEVY_3D_TABLETOP_RUNTIME.md) · [`AUDIO_VFX_CHOREOGRAPHY.md`](./AUDIO_VFX_CHOREOGRAPHY.md) · [`CAMPAIGN_AND_PRODUCTION_OPS.md`](./CAMPAIGN_AND_PRODUCTION_OPS.md) · [`TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md`](./TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md) · [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md)

---

## 1. Architecture Overview

All three crates are pure-Rust, `#![forbid(unsafe_code)]`, `serde`-serializable, strictly deterministic (FNV-1a 64-bit checksums/digests), `wasm32`-clean, and free of GPU windowing or renderer dependencies.

```mermaid
flowchart LR
    subgraph Rules["ef-mtg-full-rules-audit"]
        LR["layers_and_replacements\nCR 613 (1-7d) & CR 614-616"]
        SG["subgames\nCR 727 nesting & CR 104.4b loop guard"]
        FX["fixtures\n112 deterministic fixtures (7 x 16)"]
    end

    subgraph Slice["ef-arena-playable-slice"]
        SES["session\nOnboarding -> Tutorial -> Match -> Rematch"]
        SW["swarm_clarity\n1,000 tokens + 5 WCAG profiles + 3D summons"]
        AUD["schedule_audit\n15-system Bevy ECS & ef-ecs-verifier"]
    end

    subgraph Story["ef-hsr-story-campaign-complete"]
        CAT["campaign_catalog\n7 Books + 16 Novellas = 51 acts, 416 cards"]
        PROG["progression_and_spoiler\nBook-indexed Spoiler Firewall & boss gates"]
        BR["theater_audio_bridge\nBoss Phase 2 music, 0 ms skip, Commercial gate"]
    end

    subgraph Integration["CLI / MCP & Vertical Slice"]
        MCP["ef-engine-mcp / ef-cli\n94 tools & 73/73 CI gates"]
        APP["ef-game-app\nPillar 23 (23/23 pillars)"]
    end

    LR --> MCP
    SG --> MCP
    FX --> MCP
    SES --> MCP
    SW --> MCP
    AUD --> MCP
    CAT --> MCP
    PROG --> MCP
    BR --> MCP

    Rules --> APP
    Slice --> APP
    Story --> APP
```

---

## 2. Full MTG Rules Parity (`ef-mtg-full-rules-audit`)

Evaluates the authoritative engine against [`MagicCompRules-20261106.txt`](../../assets/rules/MagicCompRules-20261106.txt) across three modules:

- **`layers_and_replacements.rs`** — Comprehensive CR **613** layers 1–7d audit (copy, control, text, type, color, ability, 7a CDA, 7b set base, 7c modify + counters, 7d switch), CR **613.7** timestamp/ID tie-breaks, acyclic *Blood Moon* + *Urborg* dependency (both timestamp orders), *Humility* + *Opalescence* CR **613.8b** cycle fallback (both timestamp orders), CR **614.15** self-replacement before general, CR **616.1** controller choice, CR **614.5** single-use guard, CR **903.9a** commander redirection, and CR **615.1** prevention shield consumption.
- **`subgames.rs`** — CR **727** recursive subgame nesting audit (noting CR **730** numbering in the 2026-11-06 rules text) via `ef-mtg-subgames`: depth 1–3 LIFO unwind, `HalveLifeRoundedUp` / `FixedLifeLoss` / `None`, strict `max_depth` rejection, empty-unwind rejection, JSON snapshot round-trip, command-zone & commander-tax/damage isolation, and CR **104.4b** `evaluate_mandatory_loop_guard` (`DrawByLoop`, `OptionalExitAvailable`, `StepCapExceeded`, `NoLoopDetected`).
- **`fixtures.rs`** — **112 deterministic fixtures** (7 categories × 16 each, exceeding the 108-fixture floor) spanning `ef-mtg-cr`, `ef-mtg-rules`, `ef-mtg-mechanics`, `ef-mtg-subgames`, `ef-mtg-tournament` (2p Bo3, 4p Commander/cEDH Swiss, 5p Star, 6p Grand Melee/Emperor), and `ef-qa-corpus-extended`. Every fixture verifies zero panics, zero loop escapes, deterministic checksums, and expected outcomes.

> **Tracked Upstream Follow-Up (`ef-mtg-subgames`)**: In `crates/ef-mtg-subgames/src/replacement_dag.rs`, `select_next_rule` uses a greedy 1-step `next_mag` lookahead. For *Doubling Season* + *Hardened Scales* at `amount=1`, tie-breaking yields optimal `4` (`MaximizeFirst`) / `3` (`MinimizeFirst`). At `amount=3`, however, `3 * 2 = 6 > 3 + 1 = 4` causes `MaximizeFirst` to return `7` (instead of global max `8`) and `MinimizeFirst` to return `8` (instead of global min `7`). Audit fixtures `repl_04_ds_hs_3_max` and `repl_05_ds_hs_3_min` pin the current deterministic behavior pending a global-search follow-up in `ef-mtg-subgames`.

---

## 3. Playable Bevy `0.20.1` Arena Slice & GPU Swarm Clarity (`ef-arena-playable-slice`)

Unites upstream `bevy::ecs` (`World`, `Schedule`, `App`) with live session, tutorial, UX, telemetry, 3D tabletop, renderer graph, GPU swarm, and static schedule verification crates:

- **`session.rs`** — End-to-end headless session (`SlicePhase`: `Onboarding` → `TutorialHandHolding` → `LiveMatchTable` → `VictorySettled` → `RematchActive` → `ReturnedToTitle`) driving `ef-live-client-loop`, `ef-mtg-tutorial` (HandHeld gentle recovery, hesitation assist, on-demand coach, lesson completion), `ef-arena-table-ux` (`ArenaTableLayoutFrame` with clusters, 3-card hand fan, 12-step phase strip, compressed stack, targeting arrows, clarity toggle + SFX), and headless Bevy `App` (`Tabletop3dRuntimePlugin` + `EfRendererPlugin::default()` 6-stage graph), verifying pause/resume, disconnect/reconnect, all 8 client modes, and distinct deterministic rematch digests.
- **`swarm_clarity.rs`** — **1,000-token** GPU swarm clarity bridge coupling `ef-gpu-ecs-swarms` (1,000 tokens + 1,024 VFX + 256 foil shards + 128 strand proxies, 24 frames, ping-pong compaction, explicit `sync_barrier`, 48 B `FrameStatGpu` bulk read-back, zero-leak arena audit, `< 5%` CPU overhead) with `ef-arena-telemetry-hud` (all **5 WCAG** color-vision profiles, unique shape glyphs, loop-stack compression, `TacticalFlatOverlay`, `<= 128` draw-call LOD budget) and `ef-bevy-table-3d` (`SummonTriggered`, `PathAuraBound`, `ClarityModeChanged`, exact token conservation, finite rig poses, HDR-safe aura tints).
- **`schedule_audit.rs`** — 15-system playable-slice `ScheduleSpec` audited via `ef-ecs-verifier` alongside `EfRenderGraph` (6 systems) and `ef-live-client-loop` (10 systems), proving **0 concurrent conflicts**, **0 residual dirty-set conflicts**, **0 remaining dirty markers**, negative `ResidualDirtyRead` detection + auto-repair, and live upstream `bevy::ecs` `World` + `Schedule` + `ApplyDeferred` barrier flush verification.

---

## 4. Complete Book 1–5B HSR Story Campaign (`ef-hsr-story-campaign-complete`)

Unites `ef-hsr-sets`, `ef-hsr-planar-expansion`, `ef-story-campaign-ux`, `ef-stage3d-theater-player`, `ef-audio-director`, `ef-voice-cast-bridge`, and `ef-vfx-timeline`:

| Metric | Count | Details |
| --- | --- | --- |
| Main Books | **7** | `book-01`..`book-05b` (`v1.0`–`v4.8`), 5-Act play cycle each = **35 acts** |
| Companion Novellas | **16** | `n1-1`..`n5-1`, `nc1`..`nc3`, 1-Act play each = **16 acts** |
| Total Stage-Play Acts | **51** | Across **23** volumes, ordinals aligned with `ef-stage3d-theater-player` |
| Unique Planar Cards | **416** | `356` base (`ef-hsr-sets`) + `60` expansion (`ef-hsr-planar-expansion`), `0` duplicates |
| Canonical Story Encounters | **5 / 5** | Linked from `ef-story-campaign-ux` |
| Boss Bridge Bindings | **23 / 23** | Covering all `5` `WorldAlbum`s and all `5` `ChoreographyKind`s |

- **`progression_and_spoiler.rs`** — Strict book-indexed Spoiler Firewall checking early volumes (`spoiler_tier <= 4`) and early planar cards (`spoiler_book_gate <= 4`) with zero leaks. Enforces a one-way FNV-1a 64-bit hash guard (`LATE_V4_FORBIDDEN_ALIAS_HASH`) so late-arc v4.x restricted entity aliases never appear in Books 1–4B reader-facing metadata and no literal restricted token exists in source or docs. Also enforces prerequisite unlocks, boss-act gating (prior acts cleared first), and non-XP-duplicating replayability.
- **`theater_audio_bridge.rs`** — Compiles every volume boss encounter to `ef-audio-director` (`BossPhaseTwoTransition` music cues, `-6.0 dB` ducking/recovery), `ef-vfx-timeline` summon cues across `Cinematic`/`FastTurbo`/`0 ms` skip, `ef-stage3d-theater-player` baseline visemes/cameras/`0 ms` `SkipInstant`, and `ef-voice-cast-bridge` fail-closed `Commercial` voice licensing (wiki-cloned voices route cleanly to `CANONICAL_NARRATOR_FALLBACK_ID`, while unbacked clones fail closed).

---

## 5. CLI, MCP & Vertical-Slice Integration

- **MCP / CLI tools `#91`–`#94` (94 tools total)** in `ef-engine-mcp` / `ef-cli`:
  - `audit_mtg_full_rules_parity` / `ef-cli rules full-audit [--json]`
  - `run_playable_arena_vertical_slice` / `ef-cli arena playable-slice [--json]`
  - `audit_hsr_story_campaign_complete` / `ef-cli story campaign-audit [--json]`
  - `check_g34_full_rules_and_campaign_readiness` / `ef-cli qa g34-readiness [--json]`
- **CI gates `#70`–`#73` (`73/73` checks)** in `ef-cli ci verify --json`:
  - `mtg_full_rules_112_fixtures`
  - `playable_arena_slice_and_swarms`
  - `hsr_story_51_acts_spoiler_and_voice`
  - `g34_full_rules_and_campaign_readiness`
- **Vertical-Slice Pillar 23 (`23/23` pillars)** in `ef-game-app --headless-vertical-slice`:
  - `full_rules_playable_and_campaign` (`FullRulesPlayableAndCampaignReport`) verifies determinism, all 112 fixtures, the 1,000-token playable arena slice & ECS schedule audit, and the complete 51-act / 416-card HSR campaign with clean Spoiler Firewall and fail-closed Commercial voice gate.
