# HSR Expansion Sets -- Game Design & Balance Specification

Authoritative game-design, balance, power-rail, Limited archetype, and Spoiler Firewall specification covering all **7 modular HSR `DesignPack` sets** (`HSS`, `BLB`, `XLF`, `PNC`, `AMP`, `COS`, `EFX`) plus cross-reference to the **60-card planar expansion** (`BLB`, `XZA`, `AMC`, `AEC` inside `ef-hsr-planar-expansion`).

Every table and digest below is verified against live Rust engine output from `ef_design_workbench::analyze_balance` and `ef_hsr_planar_expansion::analyze_expansion_balance` with zero external dependencies and deterministic FNV-1a hashes.

---

## 1. Seven-Set Portfolio Matrix

| Set Code | Pack ID | Planet / Arc | Cards | Non-Land | Precons | Boss Encounters | Relics | Avg MV | Balance Hash |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `HSS` | `hss-curio-vault` | Herta Space Station | 30 | 26 | 1 | 1 | 5 | 3.23 | `2c7126af6687d660` |
| `BLB` | `blb-eternal-freeze` | Jarilo-VI / Belobog | 30 | 25 | 1 | 1 | 5 | 3.28 | `d9269156a695f38b` |
| `XLF` | `xianzhou-luofu-arbor-knights` | Xianzhou Luofu | 28 | 23 | 1 | 1 | 4 | 3.30 | `2d7fad28eb0275b1` |
| `PNC` | `penacony-reverie-watchmaker` | Penacony | 28 | 23 | 1 | 1 | 4 | 2.91 | `6e139aa97c83ac6d` |
| `AMP` | `amphoreus-flamechase` | Amphoreus | 28 | 26 | 1 | 1 | 4 | 2.96 | `df2204d8877c8a45` |
| `COS` | `cosmic-paths` | Astral Express & Cosmic Paths | 28 | 26 | 1 | 1 | 4 | 3.34 | `96f583a1a721a8e9` |
| `EFX` | `efx-dfc-saga-expansion` | Cross-Cosmic DFC, Saga & PW Expansion | 48 | 42 | 2 | 2 | 6 | 3.26 | `622c3eea3eb32649` |
| **Combined** | **7 merged packs** | **v1.0 - v4.x Core Pool** | **220** | **191** | **8** | **8** | **32** | **3.19** | **`3cda318fda1fec53`** |

*Note on `EFX` blueprint count:* `EFX` ships 48 blueprints representing 44 distinct physical cards plus 4 DFC back faces (`001b`-`004b`), 3 Planeswalker Commanders (`005`-`007`), 4 three-chapter lore Sagas (`008`-`011`), 4 modal Commands/Ultimatums (`012`-`015`), 6 dual lands (`016`-`021`), 5 Path artifacts / Light Cone Equipment (`022`-`026`), 9 Mardu Superbreak cards (`027`-`035`), and 9 Grixis Stellaron cards (`036`-`044`).

*Cross-crate companion catalog (`ef-hsr-planar-expansion`):* 60 additional cards (`BLB` 15, `XZA` 15, `AMC` 15, `AEC` 15) extending the 356-card base `ef-hsr-sets` catalog to **416 unique card IDs** (`determinism_hash = 4879942396482532258`, `avg_mana_value_x100 = 360`, 33 Commander-eligible legendary creatures, 11 ramp, 7 removal/burn, 23 draw/scry).

> **Set-Code Collision Advisory:** Both `ef-hsr-set-herta-belobog` (`blb-eternal-freeze`, 30 `DesignPack` blueprints) and `ef-hsr-planar-expansion` (`BLB`, 15 `ExpansionCardRecord` entries) use the uppercase code `BLB`. Card IDs do not collide (`blb-ef-*` vs `blb-001..blb-015`), but any unified catalog UI should display `(pack_id, set_code)` or migrate the 15-card draft expansion code to `BBU` (*Belobog Underworld*) in a follow-up cleanup ticket.

---

## 2. Commander Color-Pie Balance

### 2.1 Measured WUBRG Distribution Across All 7 Sets

| Set | W | U | B | R | G | Colorless | Multicolor | Imbalance Warnings |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `HSS` | 5 (12.82%) | 11 (28.20%) | 11 (28.20%) | 9 (23.07%) | 3 (7.69%) | 6 | 13 | 0 |
| `BLB` | 11 (26.19%) | 10 (23.80%) | 5 (11.90%) | 11 (26.19%) | 5 (11.90%) | 5 | 15 | 0 |
| `XLF` | 11 (23.91%) | 12 (26.08%) | 6 (13.04%) | 9 (19.56%) | 8 (17.39%) | 2 | 16 | 0 |
| `PNC` | 11 (24.44%) | 12 (26.66%) | 10 (22.22%) | 6 (13.33%) | 6 (13.33%) | 2 | 16 | 0 |
| `AMP` | 9 (25.71%) | 9 (25.71%) | 6 (17.14%) | 5 (14.28%) | 6 (17.14%) | 6 | 10 | 0 |
| `COS` | 8 (20.00%) | 10 (25.00%) | 6 (15.00%) | 9 (22.50%) | 7 (17.50%) | 5 | 14 | 0 |
| `EFX` | 20 (22.98%) | 18 (20.68%) | 21 (24.13%) | 19 (21.83%) | 9 (10.34%) | 2 | 37 | 0 |
| **Combined 7-Set** | **75 (22.45%)** | **82 (24.55%)** | **65 (19.46%)** | **68 (20.35%)** | **44 (13.17%)** | **28** | **121** | **0** |

### 2.2 Measured Color-Pie Distribution (`ef-hsr-planar-expansion`, 60 cards)

| W | U | B | R | G | Colorless | Multicolor |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 26 (29.21%) | 15 (16.85%) | 14 (15.73%) | 19 (21.34%) | 15 (16.85%) | 7 | 36 |

### 2.3 Color-Pie Balance Gates & Next-Wave Tuning

1. **Automated QA Gate (`cross_set_balance_qa.rs`):**
   - Per-set: every color W/U/B/R/G must appear (`count > 0`) and emit zero `ef_design_workbench` warnings (`share_bps <= 4500`).
   - Combined 7-set pool: every color share must stay within **12.00% - 28.00%** (`1_200..=2_800` bps). Current range is **13.17% (G) - 24.55% (U)** -- PASS.
   - Planar expansion (60 cards): every color share must stay within **10.00% - 35.00%** (`1_000..=3_500` bps). Current range is **15.73% (B) - 29.21% (W)** -- PASS.
2. **Design Rebalance Target (Wave 2):** Green (`G`) sits at `13.17%` in the 7-set pool (lowest in `HSS` at `7.69%` and `EFX` at `10.34%` because `EFX` focuses on Mardu `WBR` and Grixis `UBR` precons). Future Abundance/Propagation waves (e.g., Ruan Mei, Lingsha, Huohuo, Screwllum/Simulated Universe) should prioritize **G, GB, and GU** staples to lift Green toward **18% - 20%**.
3. **Color Identity Subset Invariant (CR 903.4):** Every card's `mana_cost.color_identity()` must be a strict subset of its declared `color_identity`. Checked across all 220 `DesignPack` cards and all 60 planar expansion cards (including braced mana pips in rules text).

---

## 3. Mana Curve & Commander Deckbuilding Pillar Targets

### 3.1 Measured Non-Land Mana Curve (7-Set Pool)

| MV | `HSS` | `BLB` | `XLF` | `PNC` | `AMP` | `COS` | `EFX` | **Combined** | **Share** |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 (non-land) | 0 | 0 | 0 | 0 | 0 | 0 | 0 | **0** | 0.0% |
| 1 | 1 | 0 | 0 | 1 | 0 | 0 | 0 | **2** | 1.0% |
| 2 | 7 | 7 | 5 | 6 | 8 | 8 | 7 | **48** | 25.1% |
| 3 | 9 | 8 | 10 | 12 | 12 | 7 | 20 | **78** | 40.8% |
| 4 | 5 | 7 | 5 | 2 | 5 | 5 | 13 | **42** | 22.0% |
| 5 | 3 | 2 | 2 | 2 | 1 | 6 | 1 | **17** | 8.9% |
| 6 | 0 | 1 | 1 | 0 | 0 | 0 | 1 | **3** | 1.6% |
| 7 | 1 | 0 | 0 | 0 | 0 | 0 | 0 | **1** | 0.5% |
| **Avg MV** | **3.23** | **3.28** | **3.30** | **2.91** | **2.96** | **3.34** | **3.26** | **3.19** | **100.0%** |

> **Real Balance Finding -- MV 1 Underpopulation:** Across all 191 non-land `DesignPack` cards, only **2 cards** sit at MV 1 (`HSS`: 1, `PNC`: 1, all other sets: 0). The 8 Commander precons currently rely on format staples (*Sol Ring*, *Swords to Plowshares*, *Path to Exile*, *Lightning Bolt*, *Dark Ritual*, *Brainstorm*) for Turn-1 interaction and velocity. Wave 2 expansion authoring should add **2-4 set-native MV-1 spells/creatures per set** (bringing MV 1 to ~8-12% of non-land cards).

### 3.2 Target Mana Curve & 100-Card Commander Precon Pillar Ratios

| Deck Pillar | 100-Card Precon Target | Limited 40-Card Target | Notes & HSR Mapping |
| --- | ---: | ---: | --- |
| Lands | 36 - 38 | 16 - 17 | Dual conditional lands (`EFX` 016-021), Command Tower, basics |
| Ramp / Mana Rocks / Treasures | 10 - 12 | 2 - 4 | *Astral Warp Compass*, Treasure engines (*Aventurine*, *Firefly*), mana dorks |
| Targeted Removal / Board Interaction | 10 - 12 (incl. 2-3 sweepers) | 4 - 6 | *Cavalry Breakpoint Strike*, *Superbreak Detonation*, *Scripted Collapse*, *Lunar Net Intrusion* |
| Card Draw / Selection / Surveil | 10 - 12 | 3 - 5 | *Spirit Whisper Directive*, *Memory Zone Prism*, *Simulated Universe Reroll*, scry/surveil ETBs |
| Synergy Core / Wincons / Sagas / PWs | 26 - 30 | 10 - 13 | Path resonance engines, DFC Commanders, Light Cone Equipment, 3-chapter Sagas |
| **Target Avg Non-Land MV** | **2.80 - 3.35** | **2.75 - 3.25** | Current 7-set pool sits right in band at **3.19** |

### 3.3 Rarity Distribution (7-Set Pool)

| Rarity | Count | Share | Target Limited/Commander Note |
| --- | ---: | ---: | --- |
| Common | 41 | 18.63% | Lower than full draft sets because packs prioritize Commander/showcase slots |
| Uncommon | 51 | 23.18% | Signpost dual-color engines & utility spells |
| Rare | 72 | 32.72% | Dual lands, Sagas, Commands, build-around artifacts |
| Mythic | 56 | 25.45% | Headline Legendary Commanders, DFCs, Planeswalkers, Light Cones |

---

## 4. DFC, Saga & Planeswalker Power Rails

All signature mechanics compile through official MTG Comprehensive Rules (`assets/rules/MagicCompRules-20261106.txt`) and are audited automatically by `ef_design_workbench::check_power_budget`:

### 4.1 Creature Stat-Load Budget Formula

`effective_stat_load = power + toughness + keyword_bonus`

`max_expected_stat_load = (mana_value * 2) + rarity_allowance`

- `rarity_allowance`: Common `+3`, Uncommon `+4`, Rare `+5`, Mythic `+6`.
- `keyword_bonus`: `+1` each for `flying`, `haste`, `deathtouch`, `lifelink`, `vigilance`, `trample`, `hexproof`; `+2` each for `double strike`, `indestructible`.
- Exceeding `max_expected` emits `Warning`; exceeding `max_expected + 2` emits blocking `Error`.
- **Current 7-Set Result:** **0 warnings, 0 errors** across all 220 blueprints.

### 4.2 Transforming Double-Faced Commanders (CR 712)

- **Commander Eligibility (CR 712.8a / CR 903.3):** Only front faces (`001a`-`004a`) carry `CommanderLegality::Single`. Back faces (`001b`-`004b`) MUST remain `CommanderLegality::NotEligible`.
- **Mana Value Parity (CR 712.8e):** Back faces mirror the front face's `mana_cost` so mana-value queries remain invariant on the battlefield.
- **Transformation Gate Rail:** Every DFC Commander requires an explicit resource or board-state gate before transforming:
  - `Stelle, Galactic Trailblazer // Harmony Resonant` (`1GW`): passive end-step check (4+ permanent types).
  - `Firefly, Dreamscape Stowaway // SAM, Scorched Earth Armor` (`RWB`): activated `{R}{W}{B}` sorcery/attackers ignition.
  - `Dan Heng, Quiet Archivist // Imbibitor Lunae, Azure Sovereign` (`1GU`): 2 tide counters from drawing a second card per turn.
  - `March 7th, Six-Phased Scout // Swordmaster Prodigy` (`1WU`): activated `{2}{W}{U}` draw + transform.
- **Back-Face Power Cap:** Back face gains at most `+2/+2` total P/T swing and up to 2 upgraded keywords over the front face; zero unconditional one-card infinite loops.

### 4.3 Lore Sagas (CR 714)

- **Uniform Structure:** All 4 `EFX` Sagas (`008`-`011`) cost MV 4 (2 generic + 2 colored), carry **3 chapters** (`I`, `II`, `III`), and are `CommanderLegality::NotEligible`.
- **Chapter Pacing Rail:**
  - Chapter `I`: Immediate board stabilization or setup (stun/tap, mill + recursion, drain + Treasure, basic land ramp).
  - Chapter `II`: Mid-turn tempo swing (team shields, +1/+1 counters + life, looting, team haste/+1/+0).
  - Chapter `III`: Memorable arc climax (4/4 Construct, two 1/1 Deathtouch Saprolings, MV <= 3 reanimation, impulse draw 2).
- **Display Rule:** Chapter prefixes use pure ASCII `I - `, `II - `, `III - ` (zero em-dashes).

### 4.4 Planeswalker Commanders (CR 306 / CR 903.3)

- **Explicit Text Gate:** A Planeswalker blueprint may carry `CommanderLegality::Single` **only** if `rules_text` explicitly contains `"can be your commander"` (enforced in `cross_set_balance_qa.rs`).
  - `EFX` `005` *Welt Yang, Sovereign of Black Holes* (`2UB`, loyalty 4, `-7` emblem): PASS.
  - `EFX` `006` *Kafka, Thread of Elio's Script* (`1UBR`, loyalty 4, `-7` emblem): PASS.
  - `EFX` `007` *Aventurine, All or Nothing* (`1WB`, loyalty 4, `-6` emblem): PASS.
  - *Planar expansion note:* `aec-006` *Stelle, Carrier of the Stellaron* (`2BR`) omits `"can be your commander"`, so `is_commander_eligible()` accurately returns `false` under CR 903.3.
- **Loyalty Rails:** Starting loyalty **4** at MV 3-4; `+1` generates incremental value (not direct hard removal); `-2` trades loyalty for tempo/card flow; ultimate (`-6` to `-7`) requires at least 2-3 uninterrupted upkeep ticks and awards a game-ending emblem rather than instant deck loss.

---

## 5. Limited Draft Archetype Signposts

Designed for seamless 2-color and 3-color Limited pod drafting across all 7 sets (plus Penacony's 250-card 4-player Commander draft blueprint documented in `docs/game/HSR_PLANAR_SETS.md`):

| Pair / Shard | Primary Path(s) | Archetype Identity | Signature Signposts Across 7 Sets |
| --- | --- | --- | --- |
| `WU` (Azorius) | Preservation / Remembrance | Shields, Stun & Blink Tempo | *Gepard*, *Fu Xuan*, *Aglaea*, *March 7th* (`EFX` 004a), *The Fall of Eternal Belobog*, *Trailblaze Command* |
| `UB` (Dimir) | Nihility / Erudition | Surveil, Control & Stun Lock | *Welt Yang* (`COS`/`EFX`), *Elio's Destiny Weaver*, *Spirit Whisper Directive*, *Scripted Collapse* |
| `BR` (Rakdos) | Destruction / Nihility | Self-Risk Aggro & Burn Drain | *Stelle* (`HSS`), *Seele* (`BLB`), *Mydei* (`AMP`), *Blade* (`EFX`), *Superbreak Detonation*, *Boom! Finale* |
| `RG` (Gruul) | Elation / Destruction | Ramp, Haste & Impulse | *The Flame-Chase Prophecy*, *Scorched Horizon Charger* + ramp rocks |
| `GW` (Selesnya) | Harmony / Abundance | Go-Wide Counters & Permanent Types | *Stelle, Galactic Trailblazer* (`EFX` 001a), *Astral Express Boarding*, *Dawncloud Terraces* |
| `WB` (Orzhov) | Preservation / Harmony | Treasure, Drain & Aristocrats | *Aventurine* (`EFX` 007), *The Watchmaker's Legacy*, *Ashborn Remembrance*, *Penacony Grand Crossroads* |
| `UR` (Izzet) | Erudition / Nihility | Spellslinger, Impulse & Theft | *Tribbie* (`AMP`), *Silver Wolf* (`EFX` 037), *Simulated Universe Reroll*, *String of Fate Unwound* |
| `BG` (Golgari) | Abundance | Graveyard Recursion & Saprolings | *The Ambrosial Arbor Awakening* (`EFX` 009), *Yaoshi* (`AEC`) |
| `RW` (Boros) | Destruction / Hunt | Superbreak Go-Fast & Equipment | *Arlan* (`HSS`), *Clara & Svarog* (`BLB`), *Firefly* (`PNC`), *Himeko* (`COS`), *Superbreak Igniter*, *Molten Complete Combustion* |
| `GU` (Simic) | Hunt / Abundance | Draw-Two Tempo & Transform | *Dan Heng, Quiet Archivist* (`EFX` 003a), *Scalegorge Tidepool* |
| `WBR` (Mardu) | Destruction / Preservation | **EFX Precon 1:** Superbreak Burn | *Firefly // SAM*, *Aventurine*, *Whereabouts Should Dreams Rest* |
| `UBR` (Grixis) | Nihility / Erudition | **EFX Precon 2:** Stellaron Control | *Kafka*, *Welt Yang*, *Silver Wolf*, *Patience Is All You Need*, *Stellaron Hunters' Ultimatum* |
| `WUG` / `WUR` / `GUR` / `WUBRG` | Cross-Path Convergence | **Headline Tri/5-Color Commanders** | *Bronya* (`WUR`), *Jing Yuan* (`WUR`), *Imbibitor Lunae* (`GUR`), *Herta* (`UBR`), *Acheron* (`UBR`), *Phainon* (`WUBRG`), *Pom-Pom* (`WUBRG`) |

### `EFX` Synergy-Tag Coverage (Verified via `efx_synergy_counts()`)

Key engine tags indexed deterministically across all 48 `EFX` blueprints: `triggered` (17), `activated` (16), `path:destruction` (12), `path:nihility` (12), `draw` (10), `dfc` (9), `etb` (7), `mana` (7), `dual_land` (6), `land` (6), `path:harmony` (6), `path:preservation` (6), `superbreak` (6), `burn` (5), `modal` (4), `removal` (4), `saga` (4), `scry` (4), `shield` (4), `static` (4), `surveil` (4), `transform` (4), `treasure` (4), `planeswalker` (3), `emblem` (3), `ramp` (3), `token` (3), `aggro` (3), `drain` (3), `lifegain` (3), `equipment` (2), `goad` (2), `dot` (2), `stun` (2), `spellslinger` (2), `impulse` (2), `protection` (1).

---

## 6. Spoiler Firewall & Pure-ASCII Hygiene Rules

### 6.1 Strict Spoiler Firewall (Books 1 - 4B)

- **Zero Late-Arc Name Leak:** The v4.x name is strictly prohibited from every reader-facing field (`pack.header`, `name`, `rules_text`, `flavor_text`, `art_prompt`, `summon_vfx_cue_id`, `precon`, `encounter`, `relic`) whenever `max_allowed_book < 5`.
- **Automated Verification:**
  - `ef_design_workbench::lint_design_pack_text` scans all 7 sets using assembled clean-room and late-arc needles (zero raw forbidden tokens in test source). Negative test injects a forbidden token and verifies `LintSeverity::Error`.
  - `ef_hsr_planar_expansion::validate_expansion_against_base` scans all 60 cards with a hashed 7-byte sliding-window filter (FNV-1a).
- **Chapter/Book Gating (`min_spoiler_book` / `spoiler_book_gate`):** Every card carries a valid book index in `1..=4` (e.g., Belobog/Express starters at `1`, Xianzhou/IL at `2`, Penacony/SAM/Aventurine at `3`, Amphoreus/Flame-Chase at `4`). `filter_cards_for_book` scales strictly monotonically across Books 1 -> 4.

### 6.2 Pure-ASCII Display & Oracle Text Invariant

To guarantee **zero Unicode tofu glyphs** across Bevy default fonts, WASM canvas, terminal snapshots, and exported MTGA/Moxfield decklists:

- **Enforced 100% Pure ASCII (`is_ascii()`):**
  - `ef-hsr-set-dfc-sagas` (`EFX`): **CLEAN** (all card names, rules text, flavor text, art prompts, VFX cues, precons, encounters, relics, and metadata/showcase JSON verified pure ASCII; all Unicode em-dashes and en-dashes replaced with `-` / `--`).
  - `ef-hsr-planar-expansion` (`BLB`, `XZA`, `AMC`, `AEC`): **CLEAN** (all 60 cards, error messages, metadata, and balance JSON verified pure ASCII).
- **Follow-Up Hygiene Audit (Unowned Crates -- Outside G95.3 Scope):**
  - `crates/ef-hsr-set-herta-belobog/src/belobog.rs`: 37 lines with non-ASCII punctuation (em-dashes).
  - `crates/ef-hsr-set-herta-belobog/src/herta_station.rs`: 26 lines with non-ASCII punctuation.
  - `crates/ef-hsr-set-amphoreus-cosmos/src/amphoreus.rs`: 5 lines with non-ASCII punctuation.
  - `crates/ef-hsr-set-amphoreus-cosmos/src/cosmos.rs`: 3 lines with non-ASCII punctuation.
  - `crates/ef-hsr-set-luofu-penacony/src/penacony.rs`: 1 line (doc comment).
  - `crates/ef-hsr-set-luofu-penacony/src/xianzhou_luofu.rs`: 1 line (doc comment).

---

## 7. Cross-Crate Validation & Deterministic QA Gates

Run from the workspace root inside the Nix shell (with `CARGO_BUILD_JOBS=2` and `-j 2` RAM guard):

```sh
nix develop /home/luluco/code/hsr_by_brando -c env CARGO_BUILD_JOBS=2 \
  cargo fmt -p ef-hsr-set-dfc-sagas -p ef-hsr-planar-expansion --check

nix develop /home/luluco/code/hsr_by_brando -c env CARGO_BUILD_JOBS=2 \
  cargo clippy --offline -j 2 -p ef-hsr-set-dfc-sagas -p ef-hsr-planar-expansion --all-targets -- -D warnings

nix develop /home/luluco/code/hsr_by_brando -c env CARGO_BUILD_JOBS=2 \
  cargo test --offline -j 2 -p ef-hsr-set-dfc-sagas -p ef-hsr-planar-expansion

nix develop /home/luluco/code/hsr_by_brando -c env CARGO_BUILD_JOBS=2 \
  cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-hsr-set-dfc-sagas -p ef-hsr-planar-expansion
```

### Verified Guarantees

- **Zero duplicate IDs, collector slots, or card names** across all 220 `DesignPack` blueprints and all 416 combined base + expansion records.
- **All 8 Commander precons** validate legal under `FormatId::Commander` and export identically in MTGA and Moxfield formats.
- **Zero power-budget anomalies** and **zero color-pie warnings** across all 7 sets individually and merged.
- **100% pure-ASCII** display, oracle, flavor, metadata, and JSON outputs on `EFX` and `ef-hsr-planar-expansion`.
- **100% Spoiler Firewall clean** with negative injection tests confirming automated rejection.
- **Byte-deterministic** FNV-1a balance digests, metadata indices, and `serde_json` round-trips across both native and `wasm32-unknown-unknown` targets.
