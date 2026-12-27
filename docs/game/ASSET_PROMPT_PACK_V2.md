# Asset Prompt Pack V2

Clean-room replacement prompt catalog emitted by `ef-asset-prompt-forge`
(`crates/ef-asset-prompt-forge/src/pack_v2.rs`). Pure ASCII, `#![forbid(unsafe_code)]`,
`wasm32`-clean, trademark-free, and spoiler-safe.

## Pack Metadata

- **Pack ID**: `asset-prompt-pack-v2`
- **Schema Version**: `2`
- **Total Entries**: `36`
- **FNV-1a 64-bit Digest**: `b5bf0fc4d7e5a43a`
- **SHA-256 Digest**: `7561eeb165a916b80cfc6c4366568b9bb87a45fce0dd55e81f4280e1cb507eea`
- **Commercial Narrator Fallback UUID**: `00613a3b-6460-4b4c-81df-13b06418310e`
- **Clean-Room Validation Gate**: `PASS (0 violations via validate_prompt_pack_v2)`

## Category Summary

| Category | Count | Key Clean-Room Specifications |
| --- | ---: | --- |
| AnyHair Groom Card & Atlas | 8 | `2048x2048`, `4..=8` multi-plane UV columns, `580..=604` master guides, flow-map direction, strand clump density, angel-ring specular breakup, negative prompts |
| Peak Intaglio & Essex Crystal Relief (6 busts + 6 crests) | 12 | `<= 256x256` heightfield spec, reverse-carved depth strata, frosted matte engraving vs polished table, refractive dispersion rim lighting, dark velvet backing |
| Kinetic Menu UI Plates | 9 | `PunkCutout`, `PainterlySerif`, and `StickerOrbit` (3 Z-layers each), angled ink brushstrokes, halftone textures, wax-seal/parchment accents, diagonal speed-line wipes, sticker/tape overlays, crisp alpha cutouts |
| Adaptive Stereo Audio & SFX Mood Briefs | 7 | `48 kHz / 2 ch` stereo, Lapidary Bench foley, Ante wager gavel/seal tension, Decklist Visibility reveal sting, kinetic menu swooshes/slashes, 3-tier `126 BPM` D minor combat intensity stems |
| **Total** | **36** | Deterministic FNV-1a + SHA-256 digest and JSON/Markdown exporters |

## 1. AnyHair Groom Card & Atlas Prompts

| ID | Silhouette | Atlas | Planes | Guides | Support Zones |
| --- | --- | --- | ---: | ---: | --- |
| `v2-hair-layered-hime` | `layered_hime` | `2048x2048` | 6 | 592 | Head, Temple, Chest, Back |
| `v2-hair-twin-drill` | `twin_drill` | `2048x2048` | 8 | 604 | Head, Temple, Chest, Back |
| `v2-hair-asymmetric-bob` | `asymmetric_bob` | `2048x2048` | 4 | 584 | Head, Temple |
| `v2-hair-astral-cascade` | `flowing_astral_cascade` | `2048x2048` | 8 | 600 | Head, Temple, Chest, Back |
| `v2-hair-braided-updo` | `braided_updo` | `2048x2048` | 6 | 588 | Head, Temple |
| `v2-hair-spiky-battle-crop` | `spiky_battle_crop` | `2048x2048` | 5 | 580 | Head, Temple |
| `v2-hair-swept-wolf-cut` | `swept_wolf_cut` | `2048x2048` | 6 | 596 | Head, Temple, Back |
| `v2-hair-ribboned-ponytail` | `ribboned_ponytail` | `2048x2048` | 6 | 594 | Head, Temple, Back |

Each hair brief maps directly onto `bevy-any-hair` multi-plane ribbon atlases
and anatomical XPBD/AVBD support zones (`Head`, `Temple`, `Chest`, `Back`).

## 2. Peak Intaglio & Essex Crystal Relief Prompts

| ID | Motif Kind | Mode | Mineral | Cut | Depth (mm) |
| --- | --- | --- | --- | --- | ---: |
| `v2-intaglio-bust-astrolabe-sage` | `arcane_character_bust` | `essex_dome_reverse_intaglio` | Sapphire | OvalBrilliant | 3.40 |
| `v2-intaglio-bust-clockwork-warden` | `arcane_character_bust` | `reverse_pavilion_intaglio` | Topaz | EmeraldStep | 3.00 |
| `v2-intaglio-bust-sylvan-cantor` | `arcane_character_bust` | `essex_dome_reverse_intaglio` | Emerald | CushionAntique | 3.20 |
| `v2-intaglio-bust-crimson-duelist` | `arcane_character_bust` | `reverse_pavilion_intaglio` | Ruby | PearTeardrop | 3.10 |
| `v2-intaglio-bust-void-cartographer` | `arcane_character_bust` | `essex_dome_reverse_intaglio` | Amethyst | MarquiseNavette | 3.60 |
| `v2-intaglio-bust-quartz-alchemist` | `arcane_character_bust` | `essex_dome_reverse_intaglio` | Diamond | RoundBrilliant | 3.50 |
| `v2-intaglio-crest-solar-scales` | `signet_crest_relief` | `reverse_pavilion_intaglio` | Citrine | OctagonStep | 2.20 |
| `v2-intaglio-crest-eclipse-key` | `signet_crest_relief` | `reverse_pavilion_intaglio` | Aquamarine | ShieldKite | 2.40 |
| `v2-intaglio-crest-thorned-compass` | `signet_crest_relief` | `essex_dome_reverse_intaglio` | Garnet | OvalCabochon | 2.50 |
| `v2-intaglio-crest-quill-anvil` | `signet_crest_relief` | `reverse_pavilion_intaglio` | SmokyQuartz | CushionStep | 2.30 |
| `v2-intaglio-crest-twin-lanterns` | `signet_crest_relief` | `essex_dome_reverse_intaglio` | Peridot | HexagonBrilliant | 2.40 |
| `v2-intaglio-crest-starwheel-crown` | `signet_crest_relief` | `essex_dome_reverse_intaglio` | Spinel | RadiantCut | 2.60 |

Heightfield outputs target `bevy-gemcut-core::intaglio::ReliefHeightfield`
(`<= 256x256`) and `bevy-wesl-gemstone` compile-time `INTAGLIO`,
`REVERSE_INTAGLIO`, and `ESSEX_CRYSTAL` permutations without altering the
locked `2480`-byte uniform ABI.

## 3. Kinetic Menu UI Plate Prompts

| ID | Theme | Z | Role | Resolution | Angle (deg) | Alpha |
| --- | --- | ---: | --- | --- | ---: | --- |
| `v2-ui-punk-backdrop-halftone` | `punk_cutout` | 0 | `backdrop_halftone_ghost` | `1920x1080` | 21.5 | `false` |
| `v2-ui-punk-panel-cutout` | `punk_cutout` | 2 | `foreground_skewed_panel` | `1024x512` | -9.0 | `true` |
| `v2-ui-punk-wipe-speedlines` | `punk_cutout` | 3 | `diagonal_wipe_overlay` | `1920x1080` | 21.5 | `true` |
| `v2-ui-painterly-backdrop-parchment` | `painterly_serif` | 0 | `backdrop_halftone_ghost` | `1920x1080` | 28.0 | `false` |
| `v2-ui-painterly-panel-waxseal` | `painterly_serif` | 2 | `foreground_skewed_panel` | `1024x512` | -7.5 | `true` |
| `v2-ui-painterly-wipe-brushstroke` | `painterly_serif` | 3 | `diagonal_wipe_overlay` | `1920x1080` | 28.0 | `true` |
| `v2-ui-sticker-backdrop-orbit` | `sticker_orbit` | 0 | `backdrop_halftone_ghost` | `1920x1080` | 18.0 | `false` |
| `v2-ui-sticker-panel-tape` | `sticker_orbit` | 2 | `foreground_skewed_panel` | `1024x512` | -16.5 | `true` |
| `v2-ui-sticker-wipe-shard` | `sticker_orbit` | 3 | `diagonal_wipe_overlay` | `1920x1080` | 18.0 | `true` |

Angles and Z-layers align directly with `bevy-kinetic-ui` presets while leaving
Z-layer `1` open for the live 3D focal stage and keeping all plates free of
baked copy, franchise characters, or copyrighted logos.

## 4. Adaptive Stereo Audio & SFX Mood Briefs

| ID | Kind | Format | BPM | LUFS | Duration (s) | Loop |
| --- | --- | --- | ---: | ---: | ---: | --- |
| `v2-audio-lapidary-bench-foley` | `lapidary_foley` | `48000Hz/2ch` | n/a | -18.0 | 12.0 | `true` |
| `v2-audio-ante-wager-tension` | `ante_tension` | `48000Hz/2ch` | 72 | -15.5 | 8.0 | `true` |
| `v2-audio-decklist-reveal-sting` | `decklist_reveal_sting` | `48000Hz/2ch` | n/a | -14.0 | 2.8 | `false` |
| `v2-audio-kinetic-menu-sfx` | `kinetic_menu_sfx` | `48000Hz/2ch` | n/a | -14.5 | 4.0 | `false` |
| `v2-audio-combat-stem-tier-1` | `combat_stem_tier_1` | `48000Hz/2ch` | 126 | -16.0 | 32.0 | `true` |
| `v2-audio-combat-stem-tier-2` | `combat_stem_tier_2` | `48000Hz/2ch` | 126 | -14.0 | 32.0 | `true` |
| `v2-audio-combat-stem-tier-3` | `combat_stem_tier_3` | `48000Hz/2ch` | 126 | -12.0 | 32.0 | `true` |

Combat tiers `1..=3` share exact `126 BPM` D minor phase locking over 32-second
seamless loops so runtime mixers can crossfade or stack layers cleanly without
tempo drift. Every brief pins `non_commercial_clone_allowed = false` and carries
the locked narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e`.

## Git-LFS Replacement Workflow

Source repositories keep **zero committed binary media** (no `.png`, `.wav`,
`.ogg`, `.mp3`, `.glb`, `.pmx`, or `.vrm` blobs in Git history outside
dedicated Git-LFS asset packs). Replacement binaries move through a strict
three-stage provenance pipeline:

1. **Export Deterministic Briefs**: Emit JSON via `render_prompt_pack_v2_json(&pack)`
   and archive the pair of digests (`fnv1a_64_digest` and `sha256_digest`).
   Offline reference lookups during `Dev` prototyping read strictly from
   environment-configured external mirrors (`$HOYOVERSE_MODEL_MIRROR`,
   `$GEMOLOGY_DESIGN_MIRROR`, `$HSR_REPO`, `$VOICE_MIRROR`) without mutating
   mirrors or hardcoding user-specific paths.
2. **Generate & Stage Candidate Artifacts (`GeneratedCandidate`)**: Produce
   clean-room original binaries externally in an asset repository or LFS-tracked
   bucket using `.gitattributes` pointer rules for large atlases, heightfields,
   UI plates, and stereo stems:
   ```text
   assets/generated/pack_v2/**/*.png filter=lfs diff=lfs merge=lfs -text
   assets/generated/pack_v2/**/*.wav filter=lfs diff=lfs merge=lfs -text
   assets/generated/pack_v2/**/*.ogg filter=lfs diff=lfs merge=lfs -text
   assets/generated/pack_v2/**/*.exr filter=lfs diff=lfs merge=lfs -text
   ```
   Commit only LFS pointer files and SHA-256 provenance manifests; verify each
   candidate carries `license_tag: "CC0-clean-room-original"` and zero
   embedded third-party IP or metadata watermarks.
3. **Approve & Pin Final Artifacts (`CleanRoomFinal`)**: After visual, audio,
   and clean-room sign-off, record the verified lowercase 64-char SHA-256 hex
   digest in `AssetLifecycleRegistry`, clear `temporary_source_ref` to `None`,
   and promote the slot from `GeneratedCandidate` to `CleanRoomFinal`.

## `DistributionProfile::Commercial` Swap Gate Tie-In

All Pack V2 assets route through the unified swap gate (`ef-asset-swap-orchestrator`
and `AssetLifecycleRegistry::evaluate_release_gate`):

- **`DistributionProfile::Dev`**: Permits local mirror-backed references and
  `GeneratedCandidate` previews strictly for internal profiling, visual parity,
  and audio integration testing, emitting structured advisory counts.
- **`DistributionProfile::Commercial`**: **Fails closed** if any single slot:
  - remains in `TemporaryMirror` or `GeneratedCandidate` rather than `CleanRoomFinal`;
  - retains a non-`None` `temporary_source_ref` pointing at any external mirror;
  - omits or fails validation of its lowercase 64-char SHA-256 digest;
  - carries `non_commercial_only: true` or `non_commercial_clone_allowed: true`;
  - drifts from the locked commercial narrator fallback UUID
    `00613a3b-6460-4b4c-81df-13b06418310e`; or
  - fails `validate_prompt_pack_v2` (empty prompt, non-ASCII / em dash, local
    path leak, issue-tracker key prefix, blocked IP token, or restricted spoiler
    literal).

Because `pack_v2` ships every entry with `origin_state: GeneratedCandidate` and
clean-room validated prompts, teams can iterate immediately in `Dev` while
requiring explicit SHA-256-pinned LFS replacements before any `Commercial`
release build passes the gate.

## Offline Verification

```bash
CARGO_BUILD_JOBS=2 cargo fmt -p ef-asset-prompt-forge -- --check
CARGO_BUILD_JOBS=2 cargo clippy --offline -j 2 -p ef-asset-prompt-forge --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 cargo check --offline -j 2 --target wasm32-unknown-unknown --lib -p ef-asset-prompt-forge
CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p ef-asset-prompt-forge
python3 scripts/check_wall.py
```
