---
name: ef-bevy-ux-and-visual-qa
description: Layer 3 Bevy 0.20.1 client integration, Desktop-to-WASM-to-Mobile target priority, naga 30.0.2 WESL shader validation, MTG Arena UX parity, P5R/Metaphor/ZZZ kinetic menus, and 3-tier visual QA (Vulkan, Chrome WASM, RTX 4090 PSNR).
---

# Bevy UX, Cross-Platform Rendering & 3-Tier Visual QA (Layer 3)

Defines client UI/UX architecture, shader validation, platform rollout priority, and visual verification gates for Bevy `0.20.1` game clients. Pair with `ef-pathtrace-neural-rendering`, `ef-hair-cloth-hosiery`, and `ef-perf-memory-profiling`.

---

## 1. Bevy `0.20.1` Plugin & ECS Integration Mandate

- **Target engine version:** `Bevy 0.20.1` across all client rendering, input, UI, audio, and scene crates.
- **Explicit Plugin/ECS boundary:** Register every client feature as a focused `Plugin` with typed `SystemSet` ordering, explicit `Resource` ownership, and `Component` state machines. Never leak `bevy_ecs`, `bevy_render`, or `wgpu` dependencies into pure-Rust headless rules/simulation crates.
- **Headless simulation parity:** Client plugins render snapshots emitted by headless simulation crates and emit typed player intents; game logic never lives inside UI button callbacks or shader uniforms.

---

## 2. Target Priority: Desktop -> Browser WASM -> Mobile

Deliver and verify features in strict platform order:

1. **Desktop (Primary):** Native Vulkan (plus DXR 1.2 / Metal 3/4 parity) with full HDR, hardware ray tracing, and complete high-detail asset tiers.
2. **Browser WASM (Secondary):** `wasm32-unknown-unknown` hosted under `/elysianfields`:
   - Enforce `Cross-Origin-Opener-Policy: same-origin` (COOP) and `Cross-Origin-Embedder-Policy: require-corp` (COEP) headers for `SharedArrayBuffer` / worker threading support.
   - Use **WebGL2 LDR hue-preserving tone curves** when WebGPU is unavailable so saturated highlights, card frames, and skin tones do not clip into muddy neon hues.
   - Keep bundle loading streamed and verify zero console errors or unhandled promise rejections.
3. **Mobile (Tertiary):** Vulkan/Metal SoC profiles using inline ray queries, half-res temporal GI, and reduced guide/ribbon LODs inside sustained thermal budgets.

---

## 3. Shader Validation (`naga 30.0.2` WESL)

Validate every WGSL / WESL shader offline with **`naga 30.0.2`** before submitting rendering or material changes:

- Compile and validate cleanly across all three backends: **WGSL**, **SPIR-V**, and **MSL**.
- Reject implicit precision loss, uninitialized locals, missing binding decorations, and backend-only extensions outside explicit feature guards.
- Wire shader validation into the fast headless CI tier so broken shaders fail without requiring a GPU runner.

---

## 4. MTG Arena Parity Checklist

Card-game table UX must meet or exceed modern digital CCG ergonomics:

- **Auto-pass & smart stops:** Automatic priority passing when no legal actions exist, configurable phase stops, full-control toggle, and unmistakable visual indicators when holding priority.
- **Crisp mana font & pip readability:** Vector/crisp mana symbols rendered consistently across cost pips, floating mana pools, hybrid/Phyrexian symbols, and stack cards without blurry scaling or overlapping text.
- **1,000+ token clarity:** Visually stack identical tokens with clear counters, tap-state separation, and instant inspect/expand views so boards exceeding 1,000 tokens remain legible and responsive.
- **Rule-0 deckbuilder:** Pre-game lobby and deckbuilder support explicit Rule-0 house-rule toggles, format validation, sideboards/commanders, and clear legality feedback before matchmaking starts.

---

## 5. P5R / Metaphor / ZZZ Kinetic Menus (`bevy-kinetic-ui`)

Menus and battle transitions should feel razor-sharp, expressive, and instantaneous on demand:

- Build kinetic UI transitions on **`bevy-kinetic-ui`** using critically damped or tunable **spring physics** (never linear slide tweens or sluggish fixed fades).
- Use asymmetric angled framing, bold typographic contrast, responsive hover/focus anticipation, and rhythmic audio cues synced to animation beats.
- **0 ms skip rule:** Every transition, reveal, title sweep, and menu animation must support immediate **0 ms skip** (on click, confirm, or rapid navigation input) so repeat play and tournament pacing never stall.
- Respect reduced-motion accessibility flags by snapping springs directly to rest states while keeping focus feedback unambiguous.

---

## 6. 3-Tier Visual QA Gate

Visual correctness requires passing all three tiers appropriate to the change:

| QA Tier | Environment | Required Evidence |
| --- | --- | --- |
| **Tier 1: Desktop Vulkan Pass** | Native desktop Vulkan window | Interactive visual pass verifying layout, focus states, lighting, transparency, hair/cloth/hosiery close-ups, and clean frame pacing with zero validation errors |
| **Tier 2: Chrome WASM Pass** | Headless/real Chrome loading `/elysianfields?v=<n>` | Cache-busted `?v=<n>` URL load confirming COOP/COEP headers, WebGL2/WebGPU canvas render, **recorded `BROWSER_HOST_FACTS`**, zero console/page errors, and screenshot capture |
| **Tier 3: RTX 4090 Offscreen Regression** | Dedicated RTX 4090 running `ef-gpu-offscreen` | Deterministic golden-frame capture with **PSNR threshold check** against approved baselines and **zero GPU/VRAM memory leaks** across repeated mount/unmount cycles |

Never substitute a software-WebGPU screenshot for hardware FPS sign-off, and label every capture with its exact tier, resolution, API, and hardware class (`ef-perf-memory-profiling`).

---

## 7. Sign-Off Checklist

- [ ] Client code uses `Bevy 0.20.1` plugins/ECS; headless domain crates remain free of render/GPU deps.
- [ ] Desktop, Browser WASM (`/elysianfields`, COOP/COEP, WebGL2 LDR hue-preserving tone curves), and Mobile targets considered in priority order.
- [ ] `naga 30.0.2` WESL validation passes across WGSL, SPIR-V, and MSL.
- [ ] MTG Arena parity items (auto-pass, mana font, 1,000+ token clarity, Rule-0 deckbuilder) verified.
- [ ] Kinetic menus use `bevy-kinetic-ui` springs with working 0 ms skip.
- [ ] Applicable 3-tier visual QA evidence (Desktop Vulkan, Chrome WASM `?v=<n>` + `BROWSER_HOST_FACTS`, RTX 4090 `ef-gpu-offscreen` PSNR + zero-leak) attached.
