# Lapidary Bench 3D UI, Extraction Satchel HUD, and Ante Wager Modal

`crates/ef-lapidary-bevy-ui` is a standalone, `#![forbid(unsafe_code)]`,
`wasm32`-clean Bevy `0.20.1` plugin crate bridging:

- `bevy-gemcut-core` (real half-space geometry, 12 preset cuts, spectral raytracing)
- `bevy-wesl-gemstone` (shader permutations, `IntaglioShaderMode`, material descriptors)
- `bevy-kinetic-ui` (theme presets, analytical harmonic springs, `REDUCED_MOTION` instant settles, `UiSfxEvent`)
- `ef-lapidary-extraction` (bench minting, permanent grimoire, satchel/safe-pocket rules, opt-in unanimous ante escrow, soulbound starter floor)

## 1. Plugin & Headless Safety

`LapidaryBevyUiPlugin` runs cleanly under Bevy `0.20.1` `MinimalPlugins` with
zero window or GPU requirements:

- Composes `BevyKineticUiPlugin` and `BevyGemstonePlugin` only if not already added.
- Registers `LapidaryPlayerVault`, `LapidaryBenchState`, `ExtractionSatchelHudState`,
  `AnteWagerModalState`, `LapidaryKineticState`, and `LapidaryMeshPreviewHandle`.
- Guards 3D gemstone mesh generation behind `Option<ResMut<Assets<Mesh>>>`,
  converting `bevy_gemcut_core::build_gem_mesh` outputs into Bevy `Mesh` assets
  only when rendering asset storage is present.

## 2. Lapidary Bench 3D State & Preview Bridge (`src/bench.rs`)

- **Mineral Selector**: All 12 `MineralSpecies` spanning `Quartz` through `Diamond` (`ALL_MINERALS`).
- **Cut Selector**: All 12 built-in `PresetCut` designs (`ALL_CUTS`).
- **Intaglio Tier Preview (`IntaglioTierPreview`)**:
  - `None` -> `STANDARD FACETED` (`DesktopHdr`, `IntaglioShaderMode::None`)
  - `FrontSignet` -> `FRONT SIGNET INTAGLIO` (`IntaglioFront`, `IntaglioShaderMode::Front`)
  - `ReverseCharacter` -> `REVERSE CHARACTER INTAGLIO` (`ReverseIntaglioHdr`, `IntaglioShaderMode::Reverse`)
  - `EssexCrystalMasterwork` -> `ESSEX CRYSTAL MASTERWORK` (`EssexCrystalFull`, `IntaglioShaderMode::EssexCrystal`)
- **Live Optical Readout (`BenchOpticsReadout`)**: Displays unit and fixed-point BPS metrics (`ISO`, `COS`, `Fire`, `Scintillation`, `Windowing`), `score_bps`, `AscendancyGrade`, `shimmer_tier`, ray count, facet count, and mesh volume.
- **Mint Button Action (`execute_bench_mint`)**: Invokes `ef_lapidary_extraction::mint_forged_card_from_gemcut`. Fails closed without mutating player stock on:
  - Unsecured mineral lots (in `raid_satchel` or `safe_pocket`)
  - Unlearned lapidary designs
  - `EssexDomeReverseIntaglio` requests lacking a permanently learned Master Intaglio Schematic

## 3. Extraction Satchel HUD (`src/satchel.rs`)

`ExtractionSatchelHudState` synchronizes strictly from `PlayerVault` each tick:

- **Secured Vault Slots**: Extracted lots eligible for bench forging.
- **Unsecured Satchel Slots**: In-raid lots dropped on raid wipe or raccoon betrayal.
- **Safe-Pocket Indicator**: Occupied/capacity counters (`SAFE POCKET X/Y`).
- **Raccoon Betrayal Warning Badge**: `None`, `Elevated`, or `Critical` (triggers on 3+ unsecured lots or any `Specimen`/`Imperial` lot at risk).
- **Permanent Grimoire Badge**: Reports learned designs and Master Intaglio Schematics (append-only, never lost on wipe).
- **Soulbound Starter Floor Badge**: Confirms `legal_starter_deck_count >= 1` and counts unlosable `SoulboundStarter` cards.

## 4. Opt-In Unanimous Ante Wager Modal (`src/ante.rs`)

- Defaults disabled (`open == false`, `policy.enabled == false`).
- Supports all 3 enforcement modes:
  - `PlayerNegotiated`
  - `NpcEnforced` (records clamped broker `fee_bps` in settlement ledger)
  - `EnvironmentalEnforced` (1-seat minimum anomaly toll)
- Renders per-seat opt-in consent checkboxes (`SeatConsentRow`).
- Blocks `CardProvenance::SoulboundStarter` cards immediately with an explicit
  `SOULBOUND_STARTER_BLOCKED` error banner (`blocks_soulbound == true`).
- Executes atomic accept/lock (`AnteEscrow::lock`), atomic decline/cancel, and
  single-shot winner/environmental/refund settlements.

## 5. Kinetic Theme Integration (`src/kinetic.rs`)

- Drives `open_spring`, `hover_spring`, and `ante_modal_spring` using `bevy-kinetic-ui::SpringScalar`.
- Enforces `MotionMode::ReducedMotion` with 0 ms instant settles (`last_step_ms == 0.0`)
  and softens `FlashInvert` audio transients.
- Emits structured `LapidaryUiSfxCue` messages and mirrors them into `bevy-kinetic-ui::UiSfxEvent`.

## 6. Verification

```bash
CARGO_BUILD_JOBS=2 cargo metadata --offline --locked --format-version 1 > /dev/null
cargo fmt -p ef-lapidary-bevy-ui -- --check
CARGO_BUILD_JOBS=2 cargo clippy --offline -j 2 -p ef-lapidary-bevy-ui --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-lapidary-bevy-ui
CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p ef-lapidary-bevy-ui
python3 scripts/check_wall.py
```
