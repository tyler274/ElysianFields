---
name: ef-asset-pipeline-cleanroom
description: Layer 3 game asset pipeline and clean-room licensing playbook covering external offline mirrors, zero committed binaries, Dev vs fail-closed Commercial swap gating, PMX/PromptForge/AnyHair/GemCAD+Intaglio/WikiVoice contracts, and the MIT/Apache-2.0 zero-IP crate wall.
---

# Game Asset Pipeline & Clean-Room Hygiene (Layer 3)

Enforces strict separation between redistributable open-source game-engine code and local third-party, fan-art, or reference asset mirrors. Always pair with `elysian-swarm-driver` (Layer 1) and `elysian-cli-mcp-architecture` (Layer 1).

---

## 1. External Offline Mirrors (Zero Committed Binaries)

All proprietary, reference, or large binary media lives strictly outside Git repositories behind environment-configured offline mirrors:

| Environment Variable | Mirror Contents | Allowed Usage |
| --- | --- | --- |
| `$HOYOVERSE_MODEL_MIRROR` | Local PMX/MMD character meshes, textures, rigging references | Offline `Dev` profile import and visual parity testing only |
| `$GEMOLOGY_DESIGN_MIRROR` | GemCAD / Intaglio faceting diagrams, optical IOR/dispersion references | Offline optical/geometry ingestion and shader calibration |
| `$HSR_REPO` | Read-only local reference corpus, lore/data indexes, and audio-manifest references | Offline indexing and cross-check queries only (never mutate) |
| `$VOICE_MIRROR` | Local `.ogg` / 24 kHz WAV voice references and cloned-voice datasets | Offline `Dev` profile voice synthesis only |

Hard hygiene rules:

- **Zero committed binaries:** Never commit meshes, textures, `.pmx`, `.wav`, `.ogg`, `.mp3`, `.glb`, `.vrm`, font blobs, or downloaded archives into source repositories.
- **Zero absolute local paths:** Never hardcode user-specific absolute paths (such as personal workspace prefixes) in code, configs, tests, manifests, or docs. Always resolve through env vars or relative repo roots.
- **Offline-by-default fail-fast:** Importers and tests never touch the network when a mirror env var is unset or missing; return a typed error naming the missing env var/key and continue only when explicitly supplied.

---

## 2. `Dev` vs Fail-Closed `Commercial` Swap Gate

Route every third-party or cloned-voice asset lookup through `ef-asset-swap-orchestrator` using an explicit distribution profile:

- **`DistributionProfile::Dev`:** Permits local mirror-backed assets (`$HOYOVERSE_MODEL_MIRROR`, `$VOICE_MIRROR`, `$HSR_REPO`, `$GEMOLOGY_DESIGN_MIRROR`) strictly for local non-commercial development, internal profiling, and visual QA.
- **`DistributionProfile::Commercial`:** **Fails closed** on any asset tagged `non_commercial_only: true`, any missing provenance/license record, or any unswapped mirror reference.
  - Visual/mesh slots must resolve to clean-room original or commercially licensed replacements with verified SHA-256 checksums.
  - Cloned wiki `.ogg` voice profiles are unconditionally tagged `non_commercial_only: true`. Every voice cast entry must carry both an original synthetic `design_prompt` and the locked fallback narrator UUID **`00613a3b-6460-4b4c-81df-13b06418310e`** so commercial builds never leak cloned voices.
- Add automated CI/unit assertions verifying `Commercial` mode rejects every `non_commercial_only` fixture and swaps cleanly to licensed fallbacks.

---

## 3. Asset Importer & Interchange Contracts

Each importer converts external offline formats into deterministic, engine-native IR inside pure-Rust libraries (following `elysian-cli-mcp-architecture`):

1. **PMX Contract:** Parse vertex positions, normals, UVs, bone hierarchies, rigid bodies, joints, and morph targets with strict bounds checking and zero panics on truncated/malformed input. Preserve rest-space UVs for downstream strain-coupled shading. Emit attribution metadata marking imported assets `non_commercial_only: true`.
2. **PromptForge Contract:** Maintain deterministic, versioned prompt/manifest schemas for procedural and clean-room replacement asset generation (seed, style lock, license tag, SHA-256 output digest). Never embed unreviewed binary outputs or secret API keys.
3. **AnyHair Contract:** Convert strand/curve hair guides into fixed-topology segment chains carrying anatomical support-zone labels (`Head`, `Temple`, `Chest`, `Back`), rest lengths, and root skinning weights bounded inside `SimulationArenaBudget`.
4. **GemCAD + Intaglio Contract:** Parse faceting tier angles, index gears, pavilion/crown ratios, and symmetry groups into watertight analytical mesh/SDF definitions with physical refractive index (IOR) and Abbe dispersion tables. Verify manifoldness and finite normals offline.
5. **WikiVoice Contract:** Catalog local `.ogg` clips with SHA-256 hashes, speaker IDs, transcript normalization, loudness normalization to 24 kHz mono WAV in scratch storage, explicit `non_commercial_only: true` tagging, and mandatory fallback narrator UUID `00613a3b-6460-4b4c-81df-13b06418310e`.

---

## 4. Strict MIT/Apache-2.0 Zero-Game-IP Crate Wall

Keep reusable engine, simulation, geometry, shading, audio, and UI crates **upstreamable under `MIT OR Apache-2.0`** with **zero copyrighted game IP**:

- Zero game character names, trademarked titles, franchise logos, proprietary lore strings, or copyrighted dialogue inside generic engine crates, public RustDoc, examples, or unit test fixtures.
- Isolate any game-specific data packs, adaptation bindings, and flavor catalogs in dedicated leaf crates/packs clearly separated from upstreamable core crates.
- Enforce automated clean-room scans in CI checking for forbidden IP tokens, missing SPDX license headers, leaked absolute paths, and accidental binary commits.

---

## 5. Sign-Off Checklist

- [ ] All external media resolves via `$HOYOVERSE_MODEL_MIRROR`, `$GEMOLOGY_DESIGN_MIRROR`, `$HSR_REPO`, or `$VOICE_MIRROR`; zero committed binaries or user-specific paths.
- [ ] `ef-asset-swap-orchestrator` passes `Dev` lookup and fails closed under `Commercial` for `non_commercial_only: true` assets.
- [ ] Every voice cast entry defines an original `design_prompt` and narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e`.
- [ ] PMX, PromptForge, AnyHair, GemCAD+Intaglio, and WikiVoice importers validate bounds offline with typed errors.
- [ ] Upstreamable `MIT OR Apache-2.0` crates contain zero copyrighted game IP.
