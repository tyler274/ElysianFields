# Subcrate Architecture & DRY Audit (G116)

Baseline audit generated on `feat/g116-dry-refactor` (base `afa5f70`) using
`scripts/audit_dry_duplication.py`. All measurements below are derived directly
from the workspace `Cargo.toml` and `crates/` Rust sources with zero network access.

## 1. Executive Summary & Measured Baseline

| Metric | Baseline Value |
| --- | ---: |
| Total workspace crates | 245 |
| Total Rust source files (`.rs`) | 1,978 |
| Total Rust LOC | 948,164 |
| Merge candidates (`loc < 400` or single-file with `<= 1` internal dependent) | 2 |
| Direct external deps bypassing `{ workspace = true }` | 9 (0 already hoisted) |
| Hand-rolled math structs (`Vec2/Vec3/Vec4/Mat3/Mat4/Quat`) | 11 hits / 9 files |
| `fn fnv1a*` occurrences (incl. new canonical `ef-core` helpers) | 142 hits / 100 files |
| `fn sha256*` occurrences (incl. new canonical `ef-core` helpers) | 36 hits / 23 files |
| `struct SplitMix64` occurrences (incl. new canonical `ef-core` helper) | 18 hits / 18 files |
| `struct XorShift*` occurrences | 0 hits / 0 files |
| `fn encode_wav*` occurrences (incl. new canonical `ef-core` helper) | 2 hits / 2 files |
| `enum DecklistVisibility*` occurrences | 4 hits / 4 files |

Key takeaway: the workspace does not suffer from stub-crate sprawl (only
`elysian-smoke` at 118 LOC and `elysian-bevy-probe` at 212 LOC fall below 400 LOC).
Instead, DRY debt concentrates in **duplicated micro-primitives** across ~100
files (FNV-1a, SHA-256, SplitMix64, hand-rolled `Vec3`/`Quat`, `DecklistVisibility`)
and **domain-adjacent subcrates** that can be consolidated behind clear domain
boundaries in Phases 2-4.

## 2. 245-Crate Domain Cluster Map

| Domain Cluster | Crates | `.rs` Files | Rust LOC | Merge Candidates | Notes |
| --- | ---: | ---: | ---: | ---: | --- |
| `ef-other` | 30 | 249 | 151,128 | 0 | Shells, bridges, MCP server (`ef-engine-mcp`), app entrypoints (`ef-game-app`, `ef-wasm-web-client`), solvers |
| `ef-clinic-platform` | 20 | 173 | 83,288 | 0 | Shared `ef-core`, clinic/mobile domains, servers, desktops, `ef-pgwire`, `ef-extension`, `ef-public-site` |
| `ef-asset-3d-vfx` | 19 | 146 | 62,182 | 0 | Asset baking/streaming, VRM/stage3d rigs, VFX timelines, lapidary/gemology catalogs |
| `ef-mtg` | 19 | 131 | 61,922 | 0 | Comprehensive Rules, mechanics, cards, corpus, oracle, bot AI, tournament, deckbuilder |
| `ef-roguelike-story` | 19 | 139 | 56,597 | 0 | Roguelike runs, Currency Wars, Divergent Universe, PvPvE betrayal, story/tutorial campaigns |
| `ef-card-deck` | 17 | 165 | 70,339 | 0 | Card rendering, rich text, search, Scryfall/oracle synthesis, deck import/upgrade/collection |
| `ef-tabletop-ux` | 17 | 147 | 54,415 | 0 | Tabletop layout, combat/turn/stack/targeting UX, drafts, cosmetics, stats, quests |
| `ef-commander` | 15 | 134 | 74,868 | 0 | Commander lobby, matchmaker, synergy graph, chaos simulator, smart bots, TCP/dedicated server |
| `ef-verify-qa-diff` | 15 | 84 | 33,646 | 0 | Differential harnesses, soak tests, Kani/Verus/Loom proofs, perf benches, purple-team audit |
| `ef-gpu` | 13 | 101 | 48,786 | 0 | Pathtracing, offscreen/golden frames, cloth/hair compute, holo-summon, virtual geometry, Solari |
| `ef-hsr` | 12 | 75 | 43,294 | 0 | HSR sets, planar/DFC sagas, story campaign, HSR-MD stage compiler, HoYo catalogs/materials |
| `ef-arena` | 11 | 133 | 85,742 | 0 | Arena GUI state/Bevy GUI/E2E, playable slice, telemetry HUD, onboarding, deckbuilder UI |
| `ef-net-server` | 11 | 86 | 38,985 | 0 | Replicon transport/sync, WS gateway, pod server, live sessions/AI/window/release gate |
| `bevy-*` | 10 | 79 | 28,993 | 0 | Upstreamable MIT/Apache-2.0 crates: WESL shaders, audio, weather, gemcut, kinetic UI, hair |
| `ef-audio-voice` | 8 | 74 | 28,243 | 0 | Audio/spatial directors, playback bridge, voice cast/emote, stem mixer, wiki voices, audiobook |
| `m1-*` | 5 | 44 | 15,940 | 0 | Accessibility, streaming perf, text i18n, mobile lifecycle, web delivery |
| `avian-*` | 2 | 16 | 9,466 | 0 | `avian-fluid-sim`, `avian-avbd-cloth` |
| `elysian-*` | 2 | 2 | 330 | 2 | `elysian-smoke` (118 LOC, 1 dependent), `elysian-bevy-probe` (212 LOC, 0 dependents) |

### 2.1 Smallest Crates (Bottom 12 by LOC)

| Crate | Domain | LOC | Files | Internal Dependents |
| --- | --- | ---: | ---: | ---: |
| `elysian-smoke` | `elysian-*` | 118 | 1 | 1 |
| `elysian-bevy-probe` | `elysian-*` | 212 | 1 | 0 |
| `ef-encoder` | `ef-clinic-platform` | 440 | 2 | 2 |
| `ef-boundaries` | `ef-verify-qa-diff` | 624 | 2 | 0 |
| `ef-tabletop-3d` | `ef-tabletop-ux` | 669 | 6 | 3 |
| `ef-net-commander` | `ef-net-server` | 820 | 5 | 6 |
| `ef-harness` | `ef-verify-qa-diff` | 883 | 2 | 4 |
| `ef-qa-soak` | `ef-verify-qa-diff` | 999 | 4 | 0 |
| `ef-mtg-cr` | `ef-mtg` | 1,055 | 5 | 12 |
| `ef-stage3d-core` | `ef-asset-3d-vfx` | 1,065 | 5 | 17 |
| `ef-game-shell` | `ef-other` | 1,128 | 4 | 3 |
| `ef-vrm-stage` | `ef-asset-3d-vfx` | 1,161 | 6 | 3 |

## 3. Duplicate Pattern Inventory (Pre-Migration)

### 3.1 Hand-Rolled Math Structs (11 hits / 9 files)

- `crates/bevy-any-hair/src/math.rs`: `pub struct Vec2` (L10), `pub struct Vec3` (L31)
- `crates/bevy-gemcut-core/src/geometry.rs`: `pub struct Vec3` (L37)
- `crates/bevy-raytraced-audio/src/math.rs`: `pub struct Vec3` (L20)
- `crates/ef-gpu-holo-summon-render/src/scene11_holo_summon.rs`: `struct Vec3` (L274)
- `crates/ef-gpu-pathtrace-tabletop/src/scene10_hosiery_ii.rs`: `struct Vec3` (L185)
- `crates/ef-gpu-pathtrace-tabletop/src/scene9_tabletop.rs`: `struct Vec3` (L182)
- `crates/ef-render-pathtrace/src/bvh.rs`: `pub struct Vec3` (L16)
- `crates/ef-rig-anim/src/math.rs`: `pub struct Vec3` (L10), `pub struct Quat` (L131)
- `crates/ef-spatial-audio-director/src/pan.rs`: `pub struct Vec3` (L38)

### 3.2 `SplitMix64` PRNG Implementations (17 duplicates + 1 canonical in `ef-core`)

- `bevy-*` (upstreamable, must NOT depend on `ef-core`):
  - `crates/bevy-raytraced-audio/src/math.rs:460`
  - `crates/bevy-weather-core/src/lightning.rs:636`
- `ef-*` (migrate to `ef_core::SplitMix64`):
  - `crates/ef-commander-ai-playtest/src/pod_runner.rs:1204`
  - `crates/ef-commander-chaos-simulator/src/sim.rs:347`
  - `crates/ef-commander-dedicated-server/tests/replicon_security_fuzz.rs:26`
  - `crates/ef-deck-collection-manager/src/goldfish.rs:9`
  - `crates/ef-diff-gameplay/src/state_diff.rs:236`
  - `crates/ef-divergent-universe-equations/src/rng.rs:24`
  - `crates/ef-hsr-sets/src/penacony_draft.rs:151`
  - `crates/ef-live-ai-director/src/search.rs:32`
  - `crates/ef-mtg-corpus/src/corpus.rs:44`
  - `crates/ef-mtg-deckbuilder/src/mulligan.rs:13`
  - `crates/ef-mtg-tournament/src/corpus_runner.rs:1388`
  - `crates/ef-net-transport/src/fault.rs:11`
  - `crates/ef-patient-bank/src/generator.rs:37`
  - `crates/ef-recursive-subgame-engine/src/hash.rs:83`
  - `crates/ef-voice-emote-director/src/types.rs:58`

### 3.3 `sha256` Non-Test Implementations (15 files outside `ef-core`)

- `crates/ef-asset-prompt-forge/src/generator.rs:1051`
- `crates/ef-card-art-audio-pipeline/src/mirror.rs:535`
- `crates/ef-clinic-workflows/src/ehr_channels.rs:879,967`
- `crates/ef-clinical-lib/src/hash.rs:72,84`
- `crates/ef-commander-dedicated-server/src/room.rs:1659`
- `crates/ef-engine-mcp/src/tools.rs:18827`
- `crates/ef-extension/src/sha256.rs:20,94`
- `crates/ef-hoyo-model-catalog/src/catalog.rs:1112,1119`
- `crates/ef-mtg-corpus-verifier/src/coverage.rs:168`
- `crates/ef-mtg-importer/src/lfs_pack.rs:191`
- `crates/ef-patient-bank/src/generator.rs:523`
- `crates/ef-pgwire/src/crypto.rs:25`
- `crates/ef-public-site/src/sha256.rs:20`
- `crates/ef-release-packager/src/sha256.rs:229,237`
- `crates/ef-wiki-voice-catalog/src/catalog.rs:272,359`

(Total 15 non-test duplicate files; `ef-core/src/digest.rs` is the canonical source.)

### 3.4 `fnv1a`, `encode_wav`, and `DecklistVisibility`

- `fnv1a*`: 142 hits across 100 files (100+ local re-implementations; migrate `ef-*` crates to `ef_core::digest::{fnv1a_64, fnv1a_64_update, fnv1a_64_str}`).
- `encode_wav*`: `crates/ef-audio-playback-bridge/src/mixer.rs:398` (along with `soft_knee_limit` at `mixer.rs:211` and `constant_power_pan_gains` at `kinetic_sfx.rs:456`; migrate to `ef_core::pcm`).
- `DecklistVisibility*`: 4 definitions across `ef-format-ruleset-engine/src/overrides.rs:115`, `ef-mtg-bot-ai/src/probability.rs:98`, `ef-mtg-deckbuilder/src/rule0.rs:19`, and `ef-voice-emote-director/src/narrator_events.rs:46`.

### 3.5 Direct External Dependencies (Bypassing `{ workspace = true }`)

All 9 remaining direct external dependencies are platform-gated target
dependencies that are NOT yet hoisted into `[workspace.dependencies]`:

| Manifest | Target Section | Dependency | Spec |
| --- | --- | --- | --- |
| `crates/ef-bevy-web-app/Cargo.toml` | `wasm32` | `console_error_panic_hook` | `0.1.7` |
| `crates/ef-bevy-web-app/Cargo.toml` | `wasm32` | `wasm-bindgen` | `=0.2.129` |
| `crates/ef-bevy-web-app/Cargo.toml` | `wasm32` | `web-sys` | `=0.3.106` |
| `crates/ef-clinic-desktop/Cargo.toml` | `linux` | `fontique` | `0.11.1` (fontconfig-dlopen) |
| `crates/ef-clinic-desktop/Cargo.toml` | `linux` | `winit` | `0.30.13` (wayland) |
| `crates/ef-mobile-desktop/Cargo.toml` | `linux` | `fontique` | `0.11.1` (fontconfig-dlopen) |
| `crates/ef-mobile-desktop/Cargo.toml` | `linux` | `winit` | `0.30.13` (wayland) |
| `crates/ef-mobile-client/Cargo.toml` | `android` | `android-activity` | `0.6.1` |
| `crates/m1-mobile-lifecycle/Cargo.toml` | `android` | `android-activity` | `0.6.1` |

## 4. Canonical Shared Crate Policy

All versions below are hoisted in root `Cargo.toml` `[workspace.dependencies]`
at the exact versions already resolved in `Cargo.lock` (zero external fetches
under `--offline`).

### 4.1 Upstreamable `MIT OR Apache-2.0` `bevy-*` and `avian-*` Crates

These crates MUST remain free of `ef-*` workspace dependencies so they can be
published or upstreamed independently. They consume optimized ecosystem crates
directly via `{ workspace = true }`:

- Linear algebra & SIMD math: `glam = "0.33.12"` (also `ef_core::glam`)
- Zero-copy GPU buffers / POD casts: `bytemuck = { version = "1.25.2", features = ["derive"] }`
- Fast cryptographic & content hashing: `blake3 = "1.8.9"`
- Inline buffers, bitsets, float checks, iteration: `smallvec = "1.16.7"`, `bitflags = "2.13.2"`, `approx = "0.5.1"`, `itertools = "0.15.0"`
- RNG, parallelism, numeric traits, total-order floats: `rand = "0.10.5"`, `rayon = "1.12.0"`, `num-traits = "0.2.19"`, `ordered-float = "5.5.1"`
- Collections, graphs, arenas, geometry: `rustc-hash = "2.1.5"`, `hashbrown = "0.17.2"`, `indexmap = "2.15.0"`, `petgraph = "0.8.3"`, `slotmap = "1.1.1"`, `parry3d = "0.31.1"`

### 4.2 Game & Platform `ef-*` Crates

All `ef-*` crates depend on `ef-core = { workspace = true }` (which is
`#![forbid(unsafe_code)]`, `wasm32`-clean, and zero Bevy/GPU deps) and reuse:

- `ef_core::digest::{FNV1A_OFFSET_BASIS_64, FNV1A_PRIME_64, fnv1a_64, fnv1a_64_update, fnv1a_64_str, sha256, sha256_hex, blake3_hash, blake3_hex, hex_encode}`
- `ef_core::prng::SplitMix64`
- `ef_core::pcm::{WAV_HEADER_BYTES, WavHeader, WavError, encode_wav_pcm_s16le, parse_wav_header, soft_knee_limit, constant_power_pan_gains}`
- `ef_core::glam` and `ef_core::blake3` re-exports (or direct workspace deps when minimizing compile fan-in)

New code in `ef-*` MUST NOT introduce local copies of `fnv1a*`, `sha256*`,
`SplitMix64`, `Vec2/Vec3/Vec4/Mat3/Mat4/Quat`, or `encode_wav_pcm_s16le`.

## 5. Ordered Refactor & Consolidation Roadmap

### Phase 2 (`[G116.2]`): Primitive Deduplication in `ef-*` Core & Gameplay Crates

1. **SHA-256 consolidation (15 non-test duplicate files -> `ef_core::digest`)**:
   - Batch 2A (platform/catalog): `ef-clinical-lib`, `ef-clinic-workflows`, `ef-pgwire`, `ef-extension`, `ef-public-site`, `ef-patient-bank`, `ef-release-packager`.
   - Batch 2B (game/asset/MTG): `ef-asset-prompt-forge`, `ef-card-art-audio-pipeline`, `ef-commander-dedicated-server`, `ef-engine-mcp`, `ef-hoyo-model-catalog`, `ef-mtg-corpus-verifier`, `ef-mtg-importer`, `ef-wiki-voice-catalog`.
2. **`SplitMix64` consolidation (15 `ef-*` files -> `ef_core::prng::SplitMix64`)**:
   - Replace identical structs across `ef-commander-*`, `ef-deck-collection-manager`, `ef-diff-gameplay`, `ef-divergent-universe-equations`, `ef-hsr-sets`, `ef-live-ai-director`, `ef-mtg-*`, `ef-net-transport`, `ef-patient-bank`, `ef-recursive-subgame-engine`, `ef-voice-emote-director`.
   - Keep `bevy-raytraced-audio` and `bevy-weather-core` independent of `ef-core` (replace with `rand` or local minimal helper only if needed).
3. **PCM audio consolidation**:
   - Delegate `encode_wav_pcm_s16le`, `soft_knee_limit`, and `constant_power_pan_gains` in `ef-audio-playback-bridge` to `ef_core::pcm`.
4. **Target-specific manifest hygiene**:
   - Hoist `winit`, `fontique`, `android-activity`, `wasm-bindgen`, `web-sys`, and `console_error_panic_hook` into `[workspace.dependencies]` if lockfile-compatible.

### Phase 3 (`[G116.3]`): Math Struct & `fnv1a` Sweep + `DecklistVisibility` Unification

1. **Math struct migration to `glam`**:
   - Upstreamable crates (`bevy-any-hair`, `bevy-gemcut-core`, `bevy-raytraced-audio`): replace hand-rolled `Vec2`/`Vec3` with `glam::{Vec2, Vec3}` directly.
   - `ef-*` crates (`ef-render-pathtrace`, `ef-rig-anim`, `ef-spatial-audio-director`, `ef-gpu-holo-summon-render`, `ef-gpu-pathtrace-tabletop`): replace local `Vec3`/`Quat` with `glam::{Vec3, Quat}`.
2. **`fnv1a` consolidation (top high-duplication clusters first)**:
   - Migrate `ef-arena-*`, `ef-asset-*`, `ef-audio-*`, `ef-card-*`, `ef-commander-*`, `ef-mtg-*`, and remaining `ef-*` crates to `ef_core::digest::fnv1a_64*`, retaining exact existing hash outputs verified by unit tests.
   - Note: `ef-core`'s `fnv1a_64` produces identical bit-exact digests to standard FNV-1a implementations; verify any non-standard seed/prime outliers before migrating.
3. **`DecklistVisibility` single-source-of-truth**:
   - Canonicalize a single `DecklistVisibility` enum in `ef-mtg-deckbuilder` or `ef-format-ruleset-engine` (re-exporting compatibility aliases in `ef-mtg-bot-ai` and `ef-voice-emote-director`) once cycle-free dependency direction is confirmed.

### Phase 4 (`[G116.4]`): Subcrate Consolidation & Merge Groups

Candidates are grouped strictly by cohesive domain boundary and single-owner
lifecycle (never merging `bevy-*`/`avian-*` into `ef-*`, never merging
`ef-clinic-platform` into game crates):

1. **Probe/smoke consolidation (`elysian-*`)**:
   - Evaluate folding `elysian-smoke` (118 LOC) and `elysian-bevy-probe` (212 LOC) only if CI smoke jobs and release packagers no longer expect standalone package names; otherwise keep as explicit fast-probe bins.
2. **Duplicate-adjacent `ef-replay-*` pair**:
   - `ef-replay-theater-format` (3,644 LOC, 2 dependents) + `ef-replay-match-theater` (6,006 LOC, 1 dependent) -> single `ef-replay-theater` crate with `format` and `player` modules.
3. **Tabletop/ECS thin wrappers**:
   - `ef-tabletop-3d` (669 LOC, 3 dependents) + `ef-bevy-ecs-tabletop` (2,872 LOC, 1 dependent) -> review folding into `ef-bevy-table-3d` or a single `ef-tabletop-ecs` crate once Bevy ECS feature gating is clean.
4. **HSR set / campaign consolidation (optional compile-time win)**:
   - Evaluate feature-gating `ef-hsr-set-herta-belobog`, `ef-hsr-set-luofu-penacony`, `ef-hsr-set-amphoreus-cosmos`, `ef-hsr-set-dfc-sagas` behind `ef-hsr-sets` only if incremental compile latency benefits outweigh parallel-worker disjoint ownership.
5. **Shell/bridge boundary review**:
   - Review `ef-game-shell` (1,128 LOC) vs `ef-playable-shell` (2,696 LOC) for overlapping startup/loop plumbing.

### 5.1 Safe-Merge Preconditions (Mandatory Before Any Phase 2-4 Merge)

Every consolidation or migration PR MUST pass all gates below before merging:

1. **Clean-room wall check**: `python3 scripts/check_wall.py` exits 0.
2. **Formal proof & TCB ratchet**: `python3 scripts/check_proof_ratchet.py` exits 0 (no loss of `#![forbid(unsafe_code)]`, zero proof escapes, Kani/Verus/Lean counts monotonic).
3. **Wasm32 build cleanliness**: `cargo check -p <affected-crates> --target wasm32-unknown-unknown --offline` passes for every headless/client crate.
4. **Offline lockfile discipline**: `cargo metadata --offline --locked --no-deps --format-version 1 > /dev/null` passes with zero new external `[[package]]` stanzas in `Cargo.lock` unless explicitly approved.
5. **CI parity & budget**: `origin/main` CI scope check passes within existing `rust-wasm` / `client_only_merge_secs` budgets; verify any crate rename/removal updates `scripts/ci_scope.py`, `formal/tcb-ratchet.json`, and downstream workspace manifests atomically in one commit.

## 6. Live Consolidation Progress (Waves A-F)

Cumulative reductions measured by `scripts/audit_dry_duplication.py` from `[G116.1]`
baseline (`15a0e79`) through Wave F (`feat/g121-dry-wave-f`):

| Metric | `[G116.1]` Baseline | Wave A (`bea3c91`) | Wave B (`68772d5`) | Wave C (`f1fc273`) | Wave D (`4a652fb`) | Wave E (`9db9210`) | Wave F (`feat/g121-dry-wave-f`) | Delta vs Baseline |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `direct_external_deps` | 9 | 9 | 9 | 9 | 9 | 9 | 0 | -9 (100% inherited) |
| `math_struct` | 11 / 9 files | 7 / 6 files | 7 / 6 files | 7 / 6 files | 7 / 6 files | 7 / 6 files | 7 / 6 files | -4 structs / -3 files |
| `sha256_fn` | 36 / 23 files | 36 / 23 files | 20 / 13 files | 17 / 11 files | 17 / 11 files | 17 / 11 files | 17 / 11 files | -19 hits / -12 files |
| `splitmix64_struct` | 18 / 18 files | 18 / 18 files | 16 / 16 files | 10 / 10 files | 10 / 10 files | 9 / 9 files | 9 / 9 files | -9 structs / -9 files |
| `fnv1a_fn` | 142 / 100 files | 142 / 100 files | 140 / 100 files | 126 / 94 files | 104 / 75 files | 93 / 67 files | 93 / 67 files | -49 hits / -33 files |
| `decklist_visibility_enum` | 4 / 4 files | 2 / 2 files | 3 / 3 files | 2 / 2 files | 2 / 2 files | 2 / 2 files | 2 / 2 files | -2 enums / -2 files |
| `encode_wav_fn` | 2 / 2 files | 2 / 2 files | 2 / 2 files | 2 / 2 files | 2 / 2 files | 2 / 2 files | 2 / 2 files | 0 (diff signature) |

Notes recorded during Waves C-F:

- **Wave F workspace dependency inheritance (0 bypasses)**: hoisted the final 6 platform-gated dependencies (`android-activity`, `console_error_panic_hook`, `fontique`, `wasm-bindgen`, `web-sys`, `winit`) into root `Cargo.toml` `[workspace.dependencies]` and converted all 5 target manifests (`ef-bevy-web-app`, `ef-clinic-desktop`, `ef-mobile-desktop`, `ef-mobile-client`, `m1-mobile-lifecycle`) to `{ workspace = true }` with zero external `Cargo.lock` churn.
- **Wave F fail-closed DRY ratchet**: committed `formal/dry-ratchet.json` (`schema_version: 1`, `direct_external_deps_count: 0`), enforced via `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression` and covered by `scripts/test_audit_dry_duplication.py`. Also migrated `ef-live-settings::settings::fnv1a_64` to re-export `ef_core::digest::fnv1a_64`.

- **Wave E `ef-core::digest` `const fn` upgrade**: `fnv1a_64_update`, `fnv1a_64`, and `fnv1a_64_str` are now `pub const fn`, allowing `const fn` crates (`ef-targeting-arrow-ux`, `ef-mana-autotapper-ux`, `ef-mtg-scenario-dsl`, `ef-roguelike-pvpve`) to re-export canonical `ef-core` implementations directly.
- **Wave E `ef-audio-playback-bridge`**: `soft_knee_limit`, `constant_power_pan_gains`, and `fnv1a_bytes` now re-export canonical `ef_core::{pcm, digest}` functions. `encode_wav_pcm_s16le` remains locally specialized because it accepts `&[i16]` and returns `Result<Vec<u8>, AudioPlaybackError>` rather than `&[f32] -> Vec<u8>`.
- **Wave D `bevy-raytraced-audio` (`glam`)**: `Vec3(pub [f32; 3])` retains its `#[repr(transparent)]` tuple struct layout and `.x()`/`.y()`/`.z()` API for downstream callers (`ef-purple-team-audit`, `ef-raytraced-audio-bevy`, `ef-perf-bench-suite`) while delegating arithmetic (`dot`, `cross`, `length_squared`, `distance`, `lerp`, `min`, `max`, `reflect`, `Add`, `Sub`, `Mul`, `Neg`, `is_finite`) directly to `glam::Vec3`.
- **`elysian-smoke` (118 LOC) and `elysian-bevy-probe` (212 LOC)**: retained intentionally as standalone probe crates because `scripts/audit_bevy_integration.py`, `scripts/ci_scope.py`, `scripts/test_ci_dep_audit.py`, and `scripts/test_ci_scope.py` reference them directly by package name.
- **`ef-live-settings::DecklistVisibility`**: retained separately from `ef_mtg_deckbuilder::DecklistVisibility` because it derives `PartialOrd`/`Ord` and serializes in PascalCase rather than `snake_case`.
- **Remaining non-test `sha256` duplicate**: only `ef-engine-mcp/src/tools.rs` (plus streaming `sha256_file` in `ef-hoyo-model-catalog/src/catalog.rs`).
- **Remaining `SplitMix64` duplicates (8 outside `ef-core`)**: 2 upstreamable `bevy-*` crates (`bevy-raytraced-audio`, `bevy-weather-core`), 1 test fuzz helper (`ef-commander-dedicated-server/tests/replicon_security_fuzz.rs`), and 5 `bevy_replicon`/`naga` crates (`ef-commander-ai-playtest`, `ef-commander-chaos-simulator`, `ef-diff-gameplay`, `ef-live-ai-director`, `ef-net-transport`).
