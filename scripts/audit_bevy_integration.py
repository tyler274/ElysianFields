#!/usr/bin/env python3
"""Full-repo Bevy 0.20.1 integration audit and machine-checked coverage gate.

Scans every workspace member declared in root ``Cargo.toml`` (plus detects any
unlisted crates under ``crates/``), parses runtime/dev/build dependencies and
``bevy`` features, detects comment-stripped ``impl Plugin for ...`` declarations
and workspace ``add_plugins(...)`` call sites, traces wiring from
``ef-game-app`` (native binary ``src/main.rs``) and ``ef-arena-bevy-gui``, and
classifies every crate into three honest tiers:

  - **Tier A** — Pure Headless Rules / Formal / Data / CLI / ViewModel Core
    (legitimately engine-agnostic; tracks whether a live Bevy plugin calls it).
  - **Tier B** — Real Bevy ``0.20.1`` Plugin Crate Wired Into
    ``ef-game-app`` / ``ef-arena-bevy-gui`` (runtime ``bevy`` dep + real
    ``impl Plugin`` + actually registered in the live game ``App``).
  - **Tier C** — Disconnected / Custom-Wrapper / Stub Crate (missing required
    upstream Bevy ``0.20.1`` plugin/feature such as ``bevy_pbr``,
    ``bevy_solari``, ``meshlet``, ``bevy_replicon``, ``avian3d``,
    ``bevy_audio``, ``bevy_feathers``, ``bevy_picking``, ``bevy_gizmos``,
    ``webgl2``, ``webgpu``, ``android-game-activity``, or unwired from the live
    ``ef-game-app`` / ``ef-arena-bevy-gui`` runtime).

Exit codes:
  - ``0``: Audit completed (and passed ``--strict`` if requested).
  - ``1``: ``--strict`` gate failed (Tier C crates, unlisted/missing workspace
    members, or zero Tier B live-wired plugins).
  - ``2``: Operational error (e.g. missing root ``Cargo.toml``).
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import tomllib
from collections import Counter
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

TRACKED_UPSTREAM_KEYS: tuple[str, ...] = (
    "bevy_pbr",
    "bevy_solari",
    "meshlet",
    "bevy_replicon",
    "avian3d",
    "bevy_audio",
    "bevy_feathers",
    "bevy_picking",
    "bevy_gizmos",
    "bevy_gltf",
    "bevy_animation",
    "bevy_render",
    "bevy_core_pipeline",
    "bevy_ui",
    "bevy_ui_render",
    "bevy_winit",
    "bevy_window",
    "bevy_state",
    "bevy_light",
    "accesskit",
    "wgpu",
    "naga",
    "webgl2",
    "webgpu",
    "android-game-activity",
)

KEY_SUMMARY_FEATURES: tuple[str, ...] = (
    "bevy_pbr",
    "bevy_solari",
    "meshlet",
    "bevy_replicon",
    "avian3d",
    "bevy_audio",
    "bevy_feathers",
    "bevy_picking",
    "bevy_gizmos",
    "bevy_gltf",
    "bevy_animation",
    "webgl2",
    "webgpu",
    "android-game-activity",
)

# Crates that legitimately belong to the non-game Curie Clinic / M1 feasibility
# / shared non-game foundation tracks in this monorepo.
NON_GAME_HEADLESS_CRATES: frozenset[str] = frozenset({
    "elysian-smoke",
    "ef-core",
    "ef-clinic-domain",
    "ef-harness",
    "ef-boundaries",
    "ef-clinic-server",
    "ef-connected-care",
    "ef-clinic-workflows",
    "ef-clinical-lib",
    "ef-encoder",
    "ef-patient-bank",
    "ef-mobile-domain",
    "ef-mobile-server",
    "ef-extension",
    "ef-public-site",
    "ef-migration-rehearsal",
    "ef-pgwire",
})

NON_GAME_BEVY_CRATES: frozenset[str] = frozenset({
    "elysian-bevy-probe",
    "m1-accessibility",
    "m1-streaming-perf",
    "m1-text-i18n",
    "m1-mobile-lifecycle",
    "m1-web-delivery",
    "ef-ui-catalog",
    "ef-clinic-client",
    "ef-clinic-desktop",
    "ef-mobile-client",
    "ef-mobile-desktop",
})

# Game crates whose domain genuinely requires upstream Bevy 0.20.1 subsystems
# (3D PBR / Solari / Meshlet / Physics / Networking / Audio / UI / Picking /
# Gizmos / Platform shipping) rather than remaining custom wrappers or
# disconnected stubs. Each entry maps crate_name -> (domain, recommended_bevy, required_any_of).
EXPECTS_BEVY_SUBSYSTEM: dict[str, tuple[str, str, tuple[str, ...]]] = {
    # --- 3D Tabletop, PBR, Solari, Meshlet, Shaders, GPU ---
    "ef-solari-lighting": (
        "rendering_3d",
        "bevy/bevy_solari + bevy/bevy_pbr (SolariPlugins, SolariLighting, RaytracingMesh3d)",
        ("bevy_solari",),
    ),
    "ef-virtual-geometry": (
        "rendering_3d",
        "bevy/meshlet + bevy/bevy_pbr (MeshletPlugin, MeshletMesh3d)",
        ("meshlet",),
    ),
    "ef-bevy-renderer": (
        "rendering_3d",
        "bevy/bevy_pbr + bevy/bevy_gizmos + bevy/bevy_picking + bevy/bevy_gltf",
        ("bevy_pbr",),
    ),
    "ef-bevy-table-3d": (
        "rendering_3d",
        "bevy/bevy_pbr + bevy/bevy_gizmos + bevy/bevy_picking (Camera3d, Mesh3d, StandardMaterial)",
        ("bevy_pbr",),
    ),
    "ef-tabletop-3d": (
        "rendering_3d",
        "avian3d 0.8.0 + bevy/bevy_pbr + bevy/bevy_picking (wire Tabletop3dPlugin into live App)",
        ("bevy_pbr",),
    ),
    "ef-render-pathtrace": (
        "rendering_3d",
        "bevy/bevy_solari + bevy/bevy_pbr (replace text-only Solari tier enum with live Solari capability bridge)",
        ("bevy_solari", "bevy_pbr"),
    ),
    "ef-render-viewport-plan": (
        "rendering_3d",
        "bevy/bevy_render + bevy/bevy_pbr (drive Camera3d/RenderTarget budgets inside Bevy RenderApp)",
        ("bevy_pbr",),
    ),
    "ef-viewport-wgpu-bridge": (
        "shader_gpu",
        "bevy/bevy_render + bevy/bevy_pbr (integrate custom pass descriptors as Bevy RenderGraph nodes)",
        ("bevy_pbr",),
    ),
    "ef-shader-lab": (
        "shader_gpu",
        "bevy/bevy_pbr Material / Shader asset pipeline (keep naga offline validator, register live WGSL materials)",
        ("bevy_pbr",),
    ),
    "ef-gpu-offscreen": (
        "shader_gpu",
        "bevy/bevy_render headless capture or keep isolated as CI GPU verifier (currently raw wgpu 30.0.2)",
        ("bevy_pbr", "bevy_render"),
    ),
    "ef-gpu-cloth-hair-compute": (
        "shader_gpu",
        "bevy/bevy_render compute node + bevy/bevy_pbr material hook (currently raw wgpu 30.0.2)",
        ("bevy_pbr",),
    ),
    "ef-gpu-pathtrace-tabletop": (
        "shader_gpu",
        "bevy/bevy_solari + bevy/bevy_pbr (currently raw wgpu 30.0.2 standalone compute)",
        ("bevy_solari", "bevy_pbr"),
    ),
    "ef-gpu-holo-summon-render": (
        "shader_gpu",
        "bevy/bevy_pbr + bevy/bevy_gizmos volumetric/hologram material plugin (currently raw wgpu 30.0.2)",
        ("bevy_pbr",),
    ),
    "ef-gpu-ecs-swarms": (
        "shader_gpu",
        "bevy/bevy_render instanced Extract/RenderPlugin for 1000+ tokens",
        ("bevy_pbr", "bevy_render"),
    ),
    "ef-gpu-arena-verifier": (
        "shader_gpu",
        "bevy/bevy_render allocator/profiling diagnostics bridge",
        ("bevy_pbr", "bevy_render"),
    ),
    "ef-neural-render-frontier": (
        "rendering_3d",
        "bevy/bevy_solari + bevy/bevy_pbr custom RenderApp post-process node",
        ("bevy_solari", "bevy_pbr"),
    ),
    "ef-upscaler-framegen-bridge": (
        "rendering_3d",
        "bevy/bevy_render + bevy/bevy_pbr DLSS/FSR/XeSS temporal upscaling hook",
        ("bevy_pbr",),
    ),
    "ef-asset-streaming": (
        "rendering_3d",
        "bevy/bevy_asset + bevy/meshlet streaming AssetLoader / IoTaskPool bridge",
        ("meshlet", "bevy_pbr"),
    ),
    "ef-vfx-summon": (
        "vfx_animation",
        "bevy/bevy_pbr + bevy/bevy_gizmos + bevy/bevy_animation (wire SummonVfxPlugin into live App)",
        ("bevy_pbr",),
    ),
    "ef-vfx-timeline": (
        "vfx_animation",
        "bevy/bevy_animation + bevy/bevy_pbr event-driven summon timeline",
        ("bevy_animation", "bevy_pbr"),
    ),
    "ef-holo-summon-director": (
        "vfx_animation",
        "bevy/bevy_pbr + bevy/bevy_animation + bevy/bevy_gltf holographic summon rig plugin",
        ("bevy_pbr", "bevy_animation"),
    ),
    "ef-card-summon-3d-fx": (
        "vfx_animation",
        "bevy/bevy_pbr + bevy/bevy_gizmos card-summon VFX plugin",
        ("bevy_pbr",),
    ),
    "ef-vrm-stage": (
        "vfx_animation",
        "bevy/bevy_gltf + bevy/bevy_animation + bevy/bevy_pbr (wire StageTheaterPlugin into live App)",
        ("bevy_gltf", "bevy_animation", "bevy_pbr"),
    ),
    "ef-vrm-summon-rig-bridge": (
        "vfx_animation",
        "bevy/bevy_gltf + bevy/bevy_animation skeleton/spring-bone bridge",
        ("bevy_gltf", "bevy_animation"),
    ),
    "ef-rig-anim": (
        "vfx_animation",
        "bevy/bevy_animation + bevy/bevy_gltf (currently pure-Rust FK solver only)",
        ("bevy_animation", "bevy_gltf"),
    ),
    "ef-cloth-hair-sim": (
        "vfx_animation",
        "avian3d 0.8.0 or Bevy FixedUpdate simulation Plugin + bevy/bevy_pbr mesh deformation",
        ("avian3d", "bevy_pbr"),
    ),
    "ef-scene-studio": (
        "rendering_3d",
        "bevy/bevy_pbr + bevy/bevy_gizmos + bevy/bevy_picking + bevy/bevy_feathers (wire SceneStudioPlugin)",
        ("bevy_pbr", "bevy_gizmos"),
    ),
    "ef-stage3d-theater-player": (
        "vfx_animation",
        "bevy/bevy_gltf + bevy/bevy_animation + bevy/bevy_audio live theater playback",
        ("bevy_gltf", "bevy_audio"),
    ),
    "ef-card-art-audio-pipeline": (
        "assets_media",
        "bevy/bevy_asset + bevy/bevy_audio AssetLoader pipeline for card textures and stems",
        ("bevy_audio",),
    ),
    "ef-procedural-card-art": (
        "rendering_3d",
        "bevy/bevy_render / bevy/bevy_asset procedural Image/Material generator (currently SVG strings only)",
        ("bevy_pbr", "bevy_render"),
    ),
    # --- Audio & Voice ---
    "ef-audio-director": (
        "audio_voice",
        "bevy/bevy_audio (AudioPlayer, PlaybackSettings, SpatialAudioSink, Volume)",
        ("bevy_audio",),
    ),
    "ef-audio-playback-bridge": (
        "audio_voice",
        "bevy/bevy_audio live stem playback & -6 dB ducking mixer plugin",
        ("bevy_audio",),
    ),
    "ef-spatial-audio-director": (
        "audio_voice",
        "bevy/bevy_audio (SpatialListener, SpatialAudioSink / HRTF-VBAP bridge)",
        ("bevy_audio",),
    ),
    "ef-stem-mixer-hud": (
        "audio_voice",
        "bevy/bevy_audio + bevy/bevy_feathers (real 7-stem gain/ducking mixer plugin & HUD)",
        ("bevy_audio",),
    ),
    "ef-tabletop-audio-haptics": (
        "audio_voice",
        "bevy/bevy_audio (card foley & WUBRG mana chimes instead of cue-only state)",
        ("bevy_audio",),
    ),
    "ef-voice-cast-bridge": (
        "audio_voice",
        "bevy/bevy_audio (Voicebox WAV playback + Commercial narrator fallback gate)",
        ("bevy_audio",),
    ),
    "ef-voice-emote-director": (
        "audio_voice",
        "bevy/bevy_audio (voice-line playback + cooldown/ducking plugin)",
        ("bevy_audio",),
    ),
    "ef-audiobook-cast-export": (
        "audio_voice",
        "bevy/bevy_audio preview playback bridge (or keep export-only CLI helper)",
        ("bevy_audio",),
    ),
    # --- Networking & Multiplayer ---
    "ef-net-commander": (
        "networking",
        "bevy_replicon 0.45.11 (RepliconPlugins + VisibilityFilter; wire CommanderNetPlugin into live App)",
        ("bevy_replicon",),
    ),
    "ef-net-transport": (
        "networking",
        "bevy_replicon 0.45.11 (add impl Plugin EFNT transport bridge & wire into live App)",
        ("bevy_replicon",),
    ),
    "ef-commander-tcp-net": (
        "networking",
        "bevy_replicon 0.45.11 custom transport plugin (currently raw std::net TCP bypassing ECS replication)",
        ("bevy_replicon",),
    ),
    "ef-commander-dedicated-server": (
        "networking",
        "bevy_replicon 0.45.11 headless dedicated server plugin",
        ("bevy_replicon",),
    ),
    "ef-multiplayer-pod-server": (
        "networking",
        "bevy_replicon 0.45.11 authoritative pod server plugin",
        ("bevy_replicon",),
    ),
    "ef-ws-multiplayer-gateway": (
        "networking",
        "bevy_replicon 0.45.11 WebSocket transport adapter for browser cross-play",
        ("bevy_replicon",),
    ),
    "ef-net-session-sync": (
        "networking",
        "bevy_replicon 0.45.11 Replicated components & VisibilityFilter (replace custom delta sync)",
        ("bevy_replicon",),
    ),
    # --- UI / UX / Gizmos / Picking / Game Shell / Screens ---
    "ef-game-shell": (
        "ui_shell",
        "bevy/bevy_state + bevy/bevy_ui + bevy/bevy_feathers (wire ElysianGameShellPlugin into live App)",
        ("bevy_feathers",),
    ),
    "ef-live-window-bridge": (
        "ui_shell",
        "bevy/bevy_winit + bevy/bevy_picking + bevy/bevy_gizmos (wire LiveWindowBridgePlugin into live App)",
        ("bevy_picking", "bevy_gizmos"),
    ),
    "ef-roguelike-ui": (
        "ui_shell",
        "bevy/bevy_ui + bevy/bevy_feathers (wire RoguelikeUiPlugin into ef-game-app / ef-arena-bevy-gui)",
        ("bevy_feathers",),
    ),
    "ef-arena-playable-slice": (
        "ui_shell",
        "impl Plugin wrapping EfRendererPlugin + Tabletop3dRuntimePlugin + live ArenaBevyGuiPlugin",
        ("bevy_pbr",),
    ),
    "ef-targeting-arrow-ux": (
        "ui_hud_ux",
        "bevy/bevy_gizmos + bevy/bevy_picking (3D/2D Bezier targeting arrows via Gizmos instead of data-only model)",
        ("bevy_gizmos", "bevy_picking"),
    ),
    "ef-combat-choreography-ux": (
        "ui_hud_ux",
        "bevy/bevy_gizmos + bevy/bevy_animation (live combat arrows & lunge choreography)",
        ("bevy_gizmos", "bevy_animation"),
    ),
    "ef-tabletop-hand-layout": (
        "ui_hud_ux",
        "bevy/bevy_picking + avian3d 0.8.0 (real pointer drag/hover observers & spring-lift)",
        ("bevy_picking", "avian3d"),
    ),
    "ef-turn-phase-cinema-ux": (
        "ui_hud_ux",
        "bevy/bevy_animation + bevy/bevy_ui (live phase banners & card flip easing)",
        ("bevy_animation",),
    ),
    "ef-stack-trigger-ux": (
        "ui_hud_ux",
        "bevy/bevy_feathers + bevy/bevy_picking (interactive stack tower plugin)",
        ("bevy_feathers", "bevy_picking"),
    ),
    "ef-tabletop-hud-ux": (
        "ui_hud_ux",
        "bevy/bevy_feathers + bevy/bevy_ui (native HUD plugin)",
        ("bevy_feathers",),
    ),
    "ef-tabletop-shortcuts-a11y": (
        "ui_hud_ux",
        "bevy/bevy_input_focus + bevy_a11y / accesskit (native shortcut & radial-wheel plugin)",
        ("accesskit",),
    ),
    "ef-arena-telemetry-hud": (
        "ui_hud_ux",
        "bevy/bevy_feathers + bevy_diagnostic (live frame/readability telemetry overlay)",
        ("bevy_feathers",),
    ),
    "ef-crossplatform-perf-hud": (
        "ui_hud_ux",
        "bevy/bevy_diagnostic + bevy/bevy_feathers (real FrameTimeDiagnosticsPlugin overlay)",
        ("bevy_feathers",),
    ),
    "ef-commander-politics-hud": (
        "ui_hud_ux",
        "bevy/bevy_feathers (real Bevy ECS HUD panel plugin)",
        ("bevy_feathers",),
    ),
    "ef-draft-sealed-gui-ux": (
        "ui_hud_ux",
        "bevy/bevy_feathers + bevy/bevy_picking (real Draft/Sealed pick screen plugin)",
        ("bevy_feathers", "bevy_picking"),
    ),
    "ef-library-scry-tutor-ux": (
        "ui_hud_ux",
        "bevy/bevy_picking + bevy/bevy_feathers (drag-reorder Scry/Surveil modal plugin)",
        ("bevy_picking", "bevy_feathers"),
    ),
    "ef-sideboard-bo3-ux": (
        "ui_hud_ux",
        "bevy/bevy_feathers (native Bo3 sideboard swap modal plugin)",
        ("bevy_feathers",),
    ),
    "ef-live-match-spectator-hud": (
        "ui_hud_ux",
        "bevy/bevy_feathers + bevy_replicon (live delay-gated spectator HUD plugin)",
        ("bevy_feathers", "bevy_replicon"),
    ),
    "ef-spectator-broadcast-ui": (
        "ui_hud_ux",
        "bevy/bevy_feathers + bevy_replicon (broadcast camera & win-prob overlay plugin)",
        ("bevy_feathers", "bevy_replicon"),
    ),
    "ef-replay-match-theater": (
        "ui_hud_ux",
        "bevy/bevy_feathers + bevy/bevy_animation (live replay scrubber & camera theater plugin)",
        ("bevy_feathers", "bevy_animation"),
    ),
    "ef-cosmetics-playmats": (
        "rendering_3d",
        "bevy/bevy_pbr (3D StandardMaterial playmats, metallic sleeves & animated pet meshes)",
        ("bevy_pbr",),
    ),
    "ef-arena-board-presets": (
        "rendering_3d",
        "bevy/bevy_pbr + Camera3d presets (wire camera rigs to live 3D arena)",
        ("bevy_pbr",),
    ),
    "ef-table-chat-whispers": (
        "ui_hud_ux",
        "bevy_replicon 0.45.11 VisibilityFilter + bevy/bevy_feathers (live redacted chat overlay)",
        ("bevy_replicon", "bevy_feathers"),
    ),
    "ef-roguelike-bevy-screens": (
        "ui_hud_ux",
        "bevy/bevy_ui + bevy/bevy_feathers + bevy/bevy_state (convert pure view-models into live Bevy Plugin)",
        ("bevy_feathers",),
    ),
    "ef-story-campaign-ux": (
        "ui_hud_ux",
        "bevy/bevy_ui + bevy/bevy_feathers + bevy/bevy_audio (live campaign screen plugin)",
        ("bevy_feathers", "bevy_audio"),
    ),
    "ef-interactive-tutorial-flow": (
        "ui_hud_ux",
        "bevy/bevy_gizmos + bevy/bevy_picking (highlight spotlights & guided pointer prompts)",
        ("bevy_gizmos", "bevy_picking"),
    ),
    "ef-arena-onboarding-quests": (
        "ui_hud_ux",
        "bevy/bevy_ui + bevy/bevy_feathers (Color Challenge onboarding screen plugin)",
        ("bevy_feathers",),
    ),
    "ef-arena-table-ux": (
        "ui_hud_ux",
        "bevy/bevy_picking + bevy/bevy_gizmos (wire hand fan & cast dock to live Bevy pointer events)",
        ("bevy_picking", "bevy_gizmos"),
    ),
    "ef-arena-ux": (
        "ui_hud_ux",
        "bevy/bevy_feathers + bevy/bevy_picking (wire priority stops & combat preview into live ECS)",
        ("bevy_feathers", "bevy_picking"),
    ),
    # --- Multi-Platform Shipping (WASM / Mobile / Desktop Runner) ---
    "ef-desktop-wasm-runner": (
        "platform_shipping",
        "bevy/webgl2 + bevy/webgpu + bevy/bevy_winit + bevy/android-game-activity",
        ("webgl2", "webgpu", "android-game-activity"),
    ),
    "ef-wasm-web-client": (
        "platform_shipping",
        "bevy/webgl2 + bevy/webgpu (ships custom HTML/JS/SVG instead of real Bevy 0.20.1 WASM canvas)",
        ("webgl2", "webgpu"),
    ),
    "ef-mobile-touch-shell": (
        "platform_shipping",
        "bevy/android-game-activity + TouchInput/safe-area Bevy plugin (currently pure-integer state machine)",
        ("android-game-activity",),
    ),
}

# Host binary / top-level orchestrator crate (not a Plugin library itself).
HOST_BINARY_CRATES: frozenset[str] = frozenset({"ef-game-app"})

RUST_PLUGIN_IMPL_RE = re.compile(
    r"\bimpl\s+(?:<[^>]*>\s*)?(?:[A-Za-z0-9_]+::)*Plugin\s+for\s+([A-Za-z0-9_]+)"
)
ADD_PLUGINS_RE = re.compile(r"\.add_plugins\s*\(")
EF_IDENT_RE = re.compile(r"\bef_[a-z0-9_]+\b")
UPPER_IDENT_RE = re.compile(r"\b[A-Z][A-Za-z0-9_]*Plugin\b")


@dataclass(frozen=True)
class CrateAuditRecord:
    name: str
    path: str
    domain: str
    tier: str  # "A", "B", or "C"
    sub_status: str
    bevy_dep_kind: str  # "dependencies", "dev-dependencies", "build-dependencies", "none"
    bevy_features: list[str]
    upstream_deps: list[str]
    plugin_impls: list[str]
    self_add_plugins_calls: int
    external_add_plugins_callers: list[str]
    direct_dep_of: list[str]
    transitive_dep_of: list[str]
    live_plugin_wired: bool
    called_by_live_gui: bool
    recommended_bevy_upstream: str
    reason: str


@dataclass(frozen=True)
class AuditReport:
    total_workspace_members: int
    unlisted_crate_dirs: list[str]
    missing_member_dirs: list[str]
    tier_counts: dict[str, int]
    sub_status_counts: dict[str, int]
    domain_counts: dict[str, int]
    upstream_feature_adoption: dict[str, list[str]]
    crates_with_bevy_dep: list[str]
    crates_with_plugin_impl: list[str]
    live_wired_plugin_crates: list[str]
    tier_c_crates: list[str]
    strict_ok: bool
    strict_failures: list[str]
    crates: list[CrateAuditRecord]


def strip_rust_comments_and_strings(source: str) -> str:
    """Replace Rust comments and string literals with spaces, keeping newlines."""
    out: list[str] = []
    i = 0
    n = len(source)
    block_depth = 0
    in_line_comment = False
    in_string = False

    while i < n:
        ch = source[i]
        nxt = source[i + 1] if i + 1 < n else ""

        if in_line_comment:
            if ch == "\n":
                in_line_comment = False
                out.append("\n")
            else:
                out.append(" ")
            i += 1
            continue

        if block_depth > 0:
            if ch == "/" and nxt == "*":
                block_depth += 1
                out.extend((" ", " "))
                i += 2
            elif ch == "*" and nxt == "/":
                block_depth -= 1
                out.extend((" ", " "))
                i += 2
            elif ch == "\n":
                out.append("\n")
                i += 1
            else:
                out.append(" ")
                i += 1
            continue

        if in_string:
            if ch == "\\" and i + 1 < n:
                out.append(" ")
                out.append("\n" if nxt == "\n" else " ")
                i += 2
                continue
            if ch == '"':
                in_string = False
                out.append(" ")
                i += 1
                continue
            out.append("\n" if ch == "\n" else " ")
            i += 1
            continue

        if ch == "/" and nxt == "/":
            in_line_comment = True
            out.extend((" ", " "))
            i += 2
            continue
        if ch == "/" and nxt == "*":
            block_depth = 1
            out.extend((" ", " "))
            i += 2
            continue
        if ch == '"':
            in_string = True
            out.append(" ")
            i += 1
            continue

        out.append(ch)
        i += 1

    return "".join(out)


def _extract_paren_block(text: str, open_paren_idx: int) -> str:
    """Extract balanced parentheses contents starting at ``open_paren_idx``."""
    depth = 0
    for idx in range(open_paren_idx, len(text)):
        if text[idx] == "(":
            depth += 1
        elif text[idx] == ")":
            depth -= 1
            if depth == 0:
                return text[open_paren_idx + 1 : idx]
    return text[open_paren_idx + 1 :]


def _infer_headless_domain(name: str) -> str:
    if name in NON_GAME_HEADLESS_CRATES:
        return "non_game_legacy"
    if name in NON_GAME_BEVY_CRATES:
        return "non_game_bevy_legacy"
    if any(
        k in name
        for k in (
            "gui-state",
            "client-ux",
            "deckbuilder-ui",
            "card-renderer",
            "rich-card-text",
            "mechanic-explainer",
            "card-search",
            "mulligan-keep",
            "mana-autotapper",
            "board-clarity",
            "tutorial-campaign-coach",
            "match-stats",
            "replay-theater-format",
            "arena-gui-e2e",
            "deck-share-diff",
        )
    ):
        return "headless_viewmodel_ux"
    if any(
        k in name
        for k in (
            "formal",
            "loom",
            "ecs-verifier",
            "diff-",
            "qa-",
            "audit",
            "release-gate",
            "gpu-golden",
        )
    ):
        return "testing_formal"
    if any(k in name for k in ("hsr-set", "hsr-planar", "hsr-story", "design-workbench")):
        return "card_sets_content"
    if any(
        k in name
        for k in (
            "decklist",
            "scryfall",
            "corpus",
            "mtg-bulk",
            "mtg-catalog",
            "mtg-importer",
            "mtg-oracle",
            "oracle-",
            "xmage",
            "set-ingest",
            "deck-harvester",
        )
    ):
        return "data_ingest_corpus"
    if (
        re.search(r"(?:^|-)cli(?:-|$)", name)
        or any(
            k in name
            for k in (
                "-mcp",
                "lfs-",
                "release-packager",
                "swarm-worktree",
                "asset-pipeline",
                "asset-baker",
                "card-assets",
                "hsrmd-stage",
            )
        )
    ):
        return "tooling_cli_pipeline"
    if any(
        k in name
        for k in (
            "bot-ai",
            "smart-bots",
            "ai-director",
            "ai-playtest",
            "chaos-simulator",
            "permutation-matrix",
            "tournament",
            "matchmaker",
        )
    ):
        return "ai_sim_tournament"
    if any(
        k in name
        for k in (
            "roguelike",
            "currency-wars",
            "raccoon",
            "pvpve",
            "divergent",
            "campaign",
            "story-duel",
            "meta-progression",
            "quests",
            "ranked-season",
            "draft-sealed-engine",
            "inscryption",
            "interactive-duel",
            "live-client-loop",
            "playable-shell",
            "commander-live-session",
            "commander-lobby",
            "match-controller",
            "stage3d-core",
        )
    ):
        return "game_modes_session"
    if any(
        k in name
        for k in (
            "mtg-rules",
            "mtg-cr",
            "mtg-cards",
            "mtg-subgames",
            "mtg-politics",
            "mtg-mechanics",
            "mtg-card-factory",
            "mtg-scenario",
            "mtg-tutorial",
            "format-ruleset",
            "layer-dependency",
            "recursive-subgame",
            "commander-rules",
            "commander-deck-compiler",
            "mtg-deckbuilder",
            "deck-upgrade",
            "deck-collection",
            "commander-synergy",
        )
    ):
        return "game_rules_core"
    return "game_rules_core"


def _dependency_closure(start: str, dep_graph: dict[str, set[str]]) -> set[str]:
    seen: set[str] = set()
    stack = [start]
    while stack:
        current = stack.pop()
        for dep in dep_graph.get(current, ()):
            if dep in dep_graph and dep not in seen:
                seen.add(dep)
                stack.append(dep)
    return seen


def _scan_crate_rust_sources(
    crate_dir: Path,
) -> tuple[list[str], list[str], set[str], set[str]]:
    """Return (plugin_impls, add_plugins_arg_blocks, ef_idents, upper_plugin_idents)."""
    src_dir = crate_dir / "src"
    plugin_impls: list[str] = []
    add_plugins_blocks: list[str] = []
    ef_idents: set[str] = set()
    upper_plugin_idents: set[str] = set()

    if not src_dir.is_dir():
        return plugin_impls, add_plugins_blocks, ef_idents, upper_plugin_idents

    for rs_path in sorted(src_dir.rglob("*.rs")):
        try:
            raw = rs_path.read_text(encoding="utf-8", errors="ignore")
        except OSError:
            continue
        cleaned = strip_rust_comments_and_strings(raw)
        for match in RUST_PLUGIN_IMPL_RE.finditer(cleaned):
            pname = match.group(1)
            if pname not in plugin_impls:
                plugin_impls.append(pname)
        for match in ADD_PLUGINS_RE.finditer(cleaned):
            open_idx = match.end() - 1
            add_plugins_blocks.append(_extract_paren_block(cleaned, open_idx))
        ef_idents.update(EF_IDENT_RE.findall(cleaned))
        upper_plugin_idents.update(UPPER_IDENT_RE.findall(cleaned))

    return plugin_impls, add_plugins_blocks, ef_idents, upper_plugin_idents


def _detect_bevy_features(manifest: dict[str, Any]) -> tuple[str, list[str], set[str]]:
    """Return (bevy_dep_kind, sorted_bevy_features, upstream_keys_present)."""
    bevy_dep_kind = "none"
    bevy_features: set[str] = set()
    upstream_keys: set[str] = set()

    for section in ("dependencies", "dev-dependencies", "build-dependencies"):
        deps = manifest.get(section, {})
        if not isinstance(deps, dict):
            continue
        for dep_name, dep_spec in deps.items():
            if section == "dependencies" and dep_name in TRACKED_UPSTREAM_KEYS:
                upstream_keys.add(dep_name)
            if dep_name == "bevy":
                if bevy_dep_kind == "none":
                    bevy_dep_kind = section
                if isinstance(dep_spec, dict):
                    feats = dep_spec.get("features", [])
                    if isinstance(feats, list):
                        for feat in feats:
                            if isinstance(feat, str):
                                bevy_features.add(feat)
                                if feat in TRACKED_UPSTREAM_KEYS:
                                    upstream_keys.add(feat)

    # Also check optional Cargo features that activate `bevy/<feat>`.
    cargo_features = manifest.get("features", {})
    if isinstance(cargo_features, dict):
        for _fname, fvals in cargo_features.items():
            if not isinstance(fvals, list):
                continue
            for val in fvals:
                if isinstance(val, str) and val.startswith("bevy/"):
                    feat = val.split("/", 1)[1]
                    bevy_features.add(feat)
                    if feat in TRACKED_UPSTREAM_KEYS:
                        upstream_keys.add(feat)

    return bevy_dep_kind, sorted(bevy_features), upstream_keys


def audit_workspace(repo_root: Path) -> AuditReport:
    """Audit all workspace members in ``repo_root``."""
    root_cargo = repo_root / "Cargo.toml"
    if not root_cargo.is_file():
        raise FileNotFoundError(f"Root Cargo.toml not found: {root_cargo}")

    ws_data = tomllib.loads(root_cargo.read_text(encoding="utf-8"))
    members_raw = ws_data.get("workspace", {}).get("members", [])
    members = [str(m) for m in members_raw]

    crates_root = repo_root / "crates"
    crate_dirs_on_disk = (
        sorted(
            p.name
            for p in crates_root.iterdir()
            if p.is_dir() and (p / "Cargo.toml").is_file()
        )
        if crates_root.is_dir()
        else []
    )
    member_dir_names = {Path(m).name for m in members if Path(m).parts[:1] == ("crates",)}
    unlisted_crate_dirs = sorted(set(crate_dirs_on_disk) - member_dir_names)
    missing_member_dirs = sorted(
        m for m in members if not (repo_root / m / "Cargo.toml").is_file()
    )

    # First pass: read every workspace member manifest and scan src/.
    manifests: dict[str, dict[str, Any]] = {}
    member_paths: dict[str, str] = {}
    dep_graph: dict[str, set[str]] = {}
    bevy_info: dict[str, tuple[str, list[str], set[str]]] = {}
    plugin_impls_map: dict[str, list[str]] = {}
    add_plugins_map: dict[str, list[str]] = {}
    ef_idents_map: dict[str, set[str]] = {}
    plugin_owner_map: dict[str, list[str]] = {}

    for rel_member in members:
        crate_dir = repo_root / rel_member
        cargo_path = crate_dir / "Cargo.toml"
        if not cargo_path.is_file():
            continue
        data = tomllib.loads(cargo_path.read_text(encoding="utf-8"))
        pkg = data.get("package", {})
        name = str(pkg.get("name", Path(rel_member).name))
        manifests[name] = data
        member_paths[name] = rel_member

        runtime_deps = data.get("dependencies", {})
        dep_graph[name] = set(runtime_deps.keys()) if isinstance(runtime_deps, dict) else set()
        bevy_info[name] = _detect_bevy_features(data)

        pimpls, ap_blocks, ef_ids, _upper_ids = _scan_crate_rust_sources(crate_dir)
        plugin_impls_map[name] = pimpls
        add_plugins_map[name] = ap_blocks
        ef_idents_map[name] = ef_ids
        for p in pimpls:
            plugin_owner_map.setdefault(p, []).append(name)

    # Compute external `.add_plugins(...)` callers for each crate's Plugin structs.
    external_callers: dict[str, set[str]] = {n: set() for n in manifests}
    for caller_name, blocks in add_plugins_map.items():
        if not blocks:
            continue
        joined = "\n".join(blocks)
        for plugin_name, owners in plugin_owner_map.items():
            if re.search(rf"\b{re.escape(plugin_name)}\b", joined):
                for owner in owners:
                    if owner != caller_name:
                        external_callers[owner].add(caller_name)

    # Check live entrypoints: `ef-game-app/src/main.rs` and `ef-arena-bevy-gui`.
    anchor_apps = ("ef-game-app", "ef-arena-bevy-gui", "ef-wasm-web-client")
    closures = {app: _dependency_closure(app, dep_graph) for app in anchor_apps if app in manifests}

    live_main_entry_crates: set[str] = set()
    main_rs = repo_root / "crates" / "ef-game-app" / "src" / "main.rs"
    if main_rs.is_file():
        main_clean = strip_rust_comments_and_strings(
            main_rs.read_text(encoding="utf-8", errors="ignore")
        )
        if re.search(
            r"\brun_native_arena_gui(?:_with_deck|_with_options|_visual_qa_with_options)?\b",
            main_clean,
        ):
            live_main_entry_crates.add("ef-arena-bevy-gui")
        # Also detect any direct `.add_plugins(...)` in main.rs.
        for ap_match in ADD_PLUGINS_RE.finditer(main_clean):
            block = _extract_paren_block(main_clean, ap_match.end() - 1)
            for plugin_name, owners in plugin_owner_map.items():
                if re.search(rf"\b{re.escape(plugin_name)}\b", block):
                    live_main_entry_crates.update(owners)

    # Propagate live plugin wiring through `external_callers` from `live_main_entry_crates`
    # and `ef-arena-bevy-gui`.
    live_wired_plugins: set[str] = set(live_main_entry_crates)
    if "ef-arena-bevy-gui" in manifests:
        for owner, callers in external_callers.items():
            if "ef-arena-bevy-gui" in callers:
                live_wired_plugins.add(owner)
    # Transitive propagation if a live wired plugin calls `.add_plugins(...)` on another plugin.
    changed = True
    while changed:
        changed = False
        for owner, callers in external_callers.items():
            if owner not in live_wired_plugins and (callers & live_wired_plugins):
                live_wired_plugins.add(owner)
                changed = True

    # Determine which workspace crates are actually referenced by `ef-arena-bevy-gui`
    # (directly in src/ or transitively via its closure).
    gui_closure = closures.get("ef-arena-bevy-gui", set())
    gui_src_idents = ef_idents_map.get("ef-arena-bevy-gui", set())

    # Track real upstream feature adoption across all workspace members.
    upstream_adoption: dict[str, list[str]] = {k: [] for k in KEY_SUMMARY_FEATURES}
    for name in sorted(manifests):
        _kind, _feats, ukeys = bevy_info[name]
        for key in KEY_SUMMARY_FEATURES:
            if key in ukeys:
                upstream_adoption[key].append(name)

    records: list[CrateAuditRecord] = []
    for name in sorted(manifests):
        rel_path = member_paths[name]
        bevy_kind, bevy_feats, ukeys = bevy_info[name]
        pimpls = plugin_impls_map[name]
        self_ap = len(add_plugins_map[name])
        ext_callers = sorted(external_callers[name])
        direct_of = sorted(app for app in anchor_apps if app in manifests and name in dep_graph[app])
        trans_of = sorted(app for app in anchor_apps if app in closures and name in closures[app])
        has_runtime_bevy = bevy_kind == "dependencies"
        is_live_wired = name in live_wired_plugins and has_runtime_bevy and bool(pimpls)

        crate_ident = name.replace("-", "_")
        called_by_gui = (
            name in gui_closure
            and (
                crate_ident in gui_src_idents
                or name not in dep_graph.get("ef-arena-bevy-gui", set())
            )
        )

        # Honest 3-tier classification.
        if is_live_wired:
            tier = "B"
            sub_status = "B_live_wired"
            domain = "bevy_live_app"
            recommended = "Maintain & migrate UI/3D/audio/net gaps to bevy_pbr, bevy_feathers, bevy_picking, bevy_gizmos, bevy_audio, bevy_replicon"
            reason = (
                f"Real Bevy runtime dep + impl Plugin ({', '.join(pimpls)}) "
                f"and wired into live ef-game-app/ef-arena-bevy-gui App."
            )
        elif name in HOST_BINARY_CRATES:
            tier = "C"
            sub_status = "C_host_missing_plugins"
            domain = "bevy_live_app"
            recommended = "Mount 3D PBR, Solari, Meshlet, Avian3D, bevy_replicon, bevy_audio, and bevy_feathers plugins inside main.rs live App"
            reason = (
                "Host binary shell launches only ef-arena-bevy-gui::run_native_arena_gui_with_deck; "
                "no other Plugin crate is registered via .add_plugins(...) in src/main.rs or src/lib.rs."
            )
        elif name in NON_GAME_BEVY_CRATES:
            tier = "C"
            sub_status = "C_dormant_non_game_plugin"
            domain = "non_game_bevy_legacy"
            recommended = "Isolate or keep dormant outside game runtime workspace profile"
            reason = (
                f"Non-game Curie Clinic / M1 prototype Bevy plugin crate "
                f"(impl Plugin: {', '.join(pimpls) or 'none'}); not wired into game runtime."
            )
        elif name in EXPECTS_BEVY_SUBSYSTEM:
            domain, recommended, required_any = EXPECTS_BEVY_SUBSYSTEM[name]
            missing_req = [k for k in required_any if k not in ukeys]
            if has_runtime_bevy and pimpls and not missing_req:
                tier = "C"
                sub_status = "C_plugin_unwired"
                reason = (
                    f"Has runtime bevy + impl Plugin ({', '.join(pimpls)}) + required feature(s), "
                    f"but NOT registered inside live ef-game-app/ef-arena-bevy-gui App."
                )
            elif has_runtime_bevy and pimpls:
                tier = "C"
                sub_status = "C_plugin_unwired"
                reason = (
                    f"Has runtime bevy + impl Plugin ({', '.join(pimpls)}), but NOT wired into live "
                    f"ef-game-app/ef-arena-bevy-gui App AND missing upstream feature(s): {', '.join(missing_req)}."
                )
            else:
                tier = "C"
                sub_status = "C_missing_upstream_bevy"
                raw_note = ""
                if "wgpu" in ukeys:
                    raw_note = " (uses raw wgpu directly)"
                elif "naga" in ukeys:
                    raw_note = " (uses raw naga directly)"
                elif "bevy_light" in ukeys:
                    raw_note = " (uses bevy_light only)"
                reason = (
                    f"Game {domain} crate missing required upstream Bevy 0.20.1 "
                    f"feature/dep ({', '.join(required_any)}){raw_note}; "
                    f"not wired as a live Bevy Plugin."
                )
        elif has_runtime_bevy and pimpls:
            # Unexpected/new game plugin crate not yet wired into live App.
            tier = "C"
            sub_status = "C_plugin_unwired"
            domain = "unclassified_plugin"
            recommended = "Wire Plugin into live ef-game-app / ef-arena-bevy-gui App or justify standalone status"
            reason = (
                f"Has runtime bevy + impl Plugin ({', '.join(pimpls)}) "
                f"but is NOT registered in live ef-game-app/ef-arena-bevy-gui App."
            )
        elif name in NON_GAME_HEADLESS_CRATES:
            tier = "A"
            sub_status = "A_dormant_non_game"
            domain = "non_game_legacy"
            recommended = "N/A (engine-agnostic legacy non-game core)"
            reason = "Pure headless non-game Curie Clinic / foundation crate; no Bevy dependency expected."
        else:
            tier = "A"
            domain = _infer_headless_domain(name)
            recommended = "N/A (legitimately engine-agnostic headless core)"
            if called_by_gui:
                sub_status = "A_wired_core"
                reason = "Pure headless core/ViewModel actively consumed by live ef-arena-bevy-gui."
            else:
                sub_status = "A_standalone_core"
                reason = (
                    "Pure headless rules/formal/data/CLI/sim core; legitimately engine-agnostic "
                    "(not directly called by live ef-arena-bevy-gui)."
                )

        records.append(
            CrateAuditRecord(
                name=name,
                path=rel_path,
                domain=domain,
                tier=tier,
                sub_status=sub_status,
                bevy_dep_kind=bevy_kind,
                bevy_features=bevy_feats,
                upstream_deps=sorted(ukeys),
                plugin_impls=pimpls,
                self_add_plugins_calls=self_ap,
                external_add_plugins_callers=ext_callers,
                direct_dep_of=direct_of,
                transitive_dep_of=trans_of,
                live_plugin_wired=is_live_wired,
                called_by_live_gui=called_by_gui,
                recommended_bevy_upstream=recommended,
                reason=reason,
            )
        )

    tier_counts = dict(sorted(Counter(r.tier for r in records).items()))
    sub_status_counts = dict(sorted(Counter(r.sub_status for r in records).items()))
    domain_counts = dict(sorted(Counter(r.domain for r in records).items()))
    bevy_dep_crates = [r.name for r in records if r.bevy_dep_kind != "none"]
    plugin_crates = [r.name for r in records if r.plugin_impls]
    live_wired = [r.name for r in records if r.tier == "B"]
    tier_c = [r.name for r in records if r.tier == "C"]

    strict_failures: list[str] = []
    if unlisted_crate_dirs:
        strict_failures.append(f"Unlisted crate directories under crates/: {unlisted_crate_dirs}")
    if missing_member_dirs:
        strict_failures.append(f"Workspace members missing Cargo.toml: {missing_member_dirs}")
    if not live_wired:
        strict_failures.append("Zero Tier B live-wired Bevy Plugin crates found.")
    if tier_c:
        strict_failures.append(
            f"{len(tier_c)} Tier C disconnected/custom-wrapper/stub crate(s) remain."
        )

    return AuditReport(
        total_workspace_members=len(members),
        unlisted_crate_dirs=unlisted_crate_dirs,
        missing_member_dirs=missing_member_dirs,
        tier_counts=tier_counts,
        sub_status_counts=sub_status_counts,
        domain_counts=domain_counts,
        upstream_feature_adoption=upstream_adoption,
        crates_with_bevy_dep=bevy_dep_crates,
        crates_with_plugin_impl=plugin_crates,
        live_wired_plugin_crates=live_wired,
        tier_c_crates=tier_c,
        strict_ok=not strict_failures,
        strict_failures=strict_failures,
        crates=records,
    )


def render_markdown(report: AuditReport) -> str:
    """Render a deterministic Markdown summary of an ``AuditReport``."""
    lines: list[str] = [
        "# Bevy 0.20.1 Integration Audit Summary",
        "",
        f"- **Total workspace members**: {report.total_workspace_members}",
        f"- **Unlisted crate dirs**: {len(report.unlisted_crate_dirs)}",
        f"- **Missing member dirs**: {len(report.missing_member_dirs)}",
        f"- **Tier A (Pure Headless Core)**: {report.tier_counts.get('A', 0)}",
        f"- **Tier B (Live-Wired Bevy Plugin)**: {report.tier_counts.get('B', 0)}",
        f"- **Tier C (Disconnected / Custom-Wrapper / Stub)**: {report.tier_counts.get('C', 0)}",
        f"- **Crates with `bevy` dep (any section)**: {len(report.crates_with_bevy_dep)}",
        f"- **Crates with `impl Plugin`**: {len(report.crates_with_plugin_impl)}",
        f"- **Strict gate**: {'PASS' if report.strict_ok else 'FAIL'}",
        "",
        "## Upstream Bevy 0.20.1 Feature / Crate Adoption",
        "",
        "| Feature / Crate | Count | Crates |",
        "| --- | ---: | --- |",
    ]
    for feat, adopters in report.upstream_feature_adoption.items():
        listed = ", ".join(f"`{c}`" for c in adopters) if adopters else "*(none)*"
        lines.append(f"| `{feat}` | {len(adopters)} | {listed} |")

    lines.extend([
        "",
        "## Tier C Disconnected / Custom-Wrapper / Stub Crates",
        "",
        "| Crate | Sub-Status | Domain | Upstream Bevy 0.20.1 Target |",
        "| --- | --- | --- | --- |",
    ])
    for rec in report.crates:
        if rec.tier == "C":
            lines.append(
                f"| `{rec.name}` | `{rec.sub_status}` | `{rec.domain}` | {rec.recommended_bevy_upstream} |"
            )

    lines.append("")
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Audit full-repo Bevy 0.20.1 integration across all workspace members."
    )
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Repository root directory (default: parent of scripts/).",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit machine-readable JSON output.",
    )
    parser.add_argument(
        "--markdown",
        action="store_true",
        help="Emit Markdown summary output.",
    )
    parser.add_argument(
        "--strict",
        action="store_true",
        help="Exit non-zero (1) if any Tier C crate or workspace mismatch exists.",
    )
    args = parser.parse_args(argv)

    try:
        report = audit_workspace(args.repo_root)
    except (FileNotFoundError, tomllib.TOMLDecodeError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2

    if args.json:
        print(json.dumps(asdict(report), indent=2))
    elif args.markdown:
        print(render_markdown(report))
    else:
        print(
            f"Bevy 0.20.1 Audit: {report.total_workspace_members} members | "
            f"Tier A={report.tier_counts.get('A', 0)} | "
            f"Tier B={report.tier_counts.get('B', 0)} | "
            f"Tier C={report.tier_counts.get('C', 0)} | "
            f"strict={'PASS' if report.strict_ok else 'FAIL'}"
        )
        for failure in report.strict_failures:
            print(f"  - {failure}", file=sys.stderr if args.strict else sys.stdout)

    if args.strict and not report.strict_ok:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
