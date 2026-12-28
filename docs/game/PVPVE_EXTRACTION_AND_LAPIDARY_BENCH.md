# PvPvE Extraction Satchel, Betrayal Drops, and Lapidary Bench Integration

Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean integration uniting
three crates with zero external dependency churn:

- `crates/ef-lapidary-extraction` (`src/bench.rs`) -- bridges real
  `bevy-gemcut-core` geometry building, Fraunhofer-calibrated spectral
  raytracing, and Snell-refracted intaglio relief marching directly into
  `PlayerVault` card minting.
- `crates/ef-roguelike-pvpve` (`src/extraction.rs`) -- adds
  `PvPvEExtractionBag`, encounter win loot bundles, betrayal drop hooks, safe
  extraction, and FNV-1a-checksummed `ExtractionVaultProfileV1` JSON
  persistence.
- `crates/ef-pvpve-betrayal-engine` (`src/satchel_hook.rs`) -- binds live
  Trashy Raccoon betrayal events and terminal raid settlements to
  unsecured-satchel mineral transfers.

---

## 1. End-to-End Flow

```text
Encounter Win
  -> award_encounter_loot_to_vault / PvPvEExtractionBag::award_encounter_loot
     - RoughMineralLot -> unsecured raid_satchel
     - LearnedDesignRecord -> permanent append-only LapidaryGrimoire
     - MasterIntaglioSchematicRecord -> permanent append-only LapidaryGrimoire
  -> Optional move_to_safe_pocket (default 2 slots, max 4)
  -> Raid Event:
     - Trashy Raccoon betrayal (trigger_raccoon_betrayal_with_satchels):
       ONLY unsecured raid_satchel rough minerals transfer to the betrayer's
       raid_satchel (or dropped_loot_pool). Safe-pocket minerals, secured
       stash, learned designs, master intaglio schematics, and soulbound
       starter decks NEVER drop.
     - Terminal settlement (settle_raid_extractions):
       SurvivorsWin extracts loyalists; ArchRaccoonWins extracts betrayers;
       BossWins wipes unsecured raid satchels only.
  -> Lapidary Bench (ef_lapidary_extraction::mint_forged_card_from_gemcut):
     - Builds 3D half-space mesh from GemCAD .asc or PresetCut.
     - Runs bevy_gemcut_core::trace_gem_optics for the lot's MineralSpecies.
     - Converts raw [0.0, 1.0] metrics to clamped fixed-point OpticalMetricsBps.
     - Optionally evaluates procedural relief heightfield via trace_intaglio_ray.
     - Consumes ONLY the secured mineral lot; NEVER removes designs/schematics.
     - Mints ForgedVariantCard and resolves IntaglioTier.
  -> Persistent SaveProfile-compatible snapshot (ExtractionVaultProfileV1):
     - Schema v1, player_id, monotonic revision, PlayerVault, FNV-1a 64-bit
       checksum verified strictly on deserialize.
```

---

## 2. Fail-Closed Guarantees

`mint_forged_card_from_gemcut` validates every invariant **before** consuming
a mineral lot or inserting a forged card:

| Condition | Error Variant | Mineral Consumed? |
| --- | --- | --- |
| Duplicate card instance ID | `BenchMintError::DuplicateCardInstance` | No |
| Design not in `LapidaryGrimoire` | `BenchMintError::DesignNotLearned` | No |
| Mineral in `raid_satchel` or `safe_pocket` | `BenchMintError::MineralUnsecured` | No |
| Mineral lot missing | `BenchMintError::Forge(ForgeError::MineralUnavailable(..))` | No |
| `EssexDomeReverseIntaglio` without schematic ID | `BenchMintError::MasterSchematicRequired` | No |
| Master schematic ID not in grimoire | `BenchMintError::MasterSchematicNotLearned` | No |
| Master schematic lacks `essex_capable` flag | `BenchMintError::SchematicNotEssexCapable` | No |
| Malformed `.asc` diagram | `BenchMintError::GemFormat(..)` | No |

`ExtractionVaultProfileV1::from_json` rejects wrong `schema_version`, empty
`player_id`, and any checksum mismatch (`ChecksumMismatch`).

---

## 3. Measured `bevy-gemcut-core` Cut-to-Card Metrics

Captured offline from `bench_minting_tests` using `PresetCut::RoundBrilliant`
(`73` facets, `1.6842 mm^3` mesh volume, `1953` primary rays traced per stone):

| Mineral | Raw ISO | Raw COS | Raw Fire | Raw Scint | Raw Windowing | BPS (ISO/COS/Fire/Scint/Win) | Sample Grade & Score |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Diamond (`Imperial`, `5.20 ct`) | `0.8841` | `0.6948` | `0.0960` | `0.1781` | `0.0715` | `8841 / 6948 / 960 / 1781 / 715` | `Radiant` (`6181` BPS) |
| Quartz (`Low`, `1.00 ct`) | `0.8625` | `0.7160` | `0.0309` | `0.1479` | `0.1254` | `8625 / 7160 / 309 / 1479 / 1254` | `Faceted` (`4018` BPS) |

Diamond achieves `3.11x` higher dispersion fire (`960` vs `309` BPS) and lower
pavilion windowing leakage (`715` vs `1254` BPS) directly from Cauchy dispersion
and Fresnel/TIR raytracing without any synthetic score inflation.

Note on `IntaglioTier`: `IntaglioTier::from_ascendancy` keeps `Prismatic` as
`FrontSignetIntaglio`, `Flawless` without master schematic as
`ReverseCharacterIntaglio`, and `Flawless` + learned Essex-capable schematic +
peak optics (`iso >= 9000`, `cos >= 9000`, `fire >= 8500`, `window <= 500`) as
`EssexCrystalMasterwork`. Because raw physical raytracer `fire` and `scint`
indices reside in lower sub-ranges of `[0.0, 1.0]`, future calibration can tune
perceptual BPS curves in `ascendancy.rs` while keeping `optical_metrics_to_bps`
strictly faithful to physical measurements.

---

## 4. Verification Commands

Run offline with `CARGO_BUILD_JOBS=2` and `-j 2`:

```bash
cargo fmt -p ef-lapidary-extraction -p ef-roguelike-pvpve -p ef-pvpve-betrayal-engine -- --check
cargo clippy --offline -j 2 -p ef-lapidary-extraction -p ef-roguelike-pvpve -p ef-pvpve-betrayal-engine --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-lapidary-extraction -p ef-roguelike-pvpve -p ef-pvpve-betrayal-engine
cargo test --offline -j 2 -p ef-lapidary-extraction -p ef-roguelike-pvpve -p ef-pvpve-betrayal-engine
python3 scripts/check_wall.py
```
