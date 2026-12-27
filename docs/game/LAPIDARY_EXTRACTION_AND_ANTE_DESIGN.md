# Lapidary Extraction, Optical Card Ascendancy, and Opt-In Unanimous Ante Design

`crates/ef-lapidary-extraction` implements the pure-Rust,
`#![forbid(unsafe_code)]`, `wasm32`-clean domain kernel governing the complete
resource, crafting, wagering, and collection-safety loop in Elysian Fields. It
depends strictly on `serde`, `serde_json`, and `thiserror`.

Related subsystems:

- [`crates/bevy-gemcut-core`](../../crates/bevy-gemcut-core/src/lib.rs) --
  faceted CAD parser, half-space polyhedron solver, Fraunhofer-calibrated
  spectral raytracer emitting unit-interval optical metrics (`iso`, `cos`,
  `fire`, `scintillation`, `windowing`).
- `bevy-wesl-gemstone` (planned sibling shader crate) -- renders per-card
  `shimmer_tier` (`0..=5`) gem refraction, dispersion fire, and sparkle halos
  from the forged card's optical profile and grade badge.
- [`DIVERGENT_UNIVERSE_AND_RACCOON_PVPVE.md`](DIVERGENT_UNIVERSE_AND_RACCOON_PVPVE.md)
  -- extraction raid pacing, betrayal stingers, and conserved integer loot
  settlement.
- [`DECKLIST_VISIBILITY_AND_INFO_FAIRNESS.md`](DECKLIST_VISIBILITY_AND_INFO_FAIRNESS.md)
  -- competitive parity principles mirrored by the Tournament-Normalized vs
  Forged-Variant split.

---

## 1. End-to-End Loop Architecture

```mermaid
flowchart LR
    BATTLE["Battle / Raid\n(Solo, Co-Op, PvPvE)"] --> SATCHEL["Extraction Satchel\n(Unsecured Rough Lots)"]
    SATCHEL -->|"Optional transfer\n(<= 4 slots)"| POCKET["Safe Pocket\n(Survives Wipe)"]
    SATCHEL -->|"Raid Wipe / Raccoon Betrayal"| DROP["Dropped Rough Lots\n(Lootable by Raiders)"]
    SATCHEL -->|"Safe Extraction Zone"| STASH["Secured Stash"]
    POCKET -->|"Safe Extraction Zone"| STASH
    STASH --> BENCH["Lapidary Bench\n(bevy-gemcut-core Optics)"]
    GRIM["Permanent Lapidary Grimoire\n(Append-Only Designs)"] --> BENCH
    BENCH --> FORGED["Forged Variant Card\n(AscendancyGrade + Shimmer)"]
    FORGED --> SPLIT{"Format Mode"}
    SPLIT -->|"Tournament-Normalized"| NORM["Zero Stat/Ability Bonus\nCosmetic Shimmer Preserved"]
    SPLIT -->|"Forged-Variant Allowed\n(Roguelike / PvPvE / Rule-0)"| ACTIVE["Full Ascendancy Bonus\n+ Power/Toughness/Slots"]
```

### Core Separation Principle

| Asset Class | Storage Structure | At Risk on Wipe/Betrayal? | Eligible for Opt-In Ante? |
| --- | --- | --- | --- |
| Learned Facet Designs | `LapidaryGrimoire` (append-only) | **Never** (no remove API) | **Never** |
| Soulbound Starter Decks | `PlayerVault::starter_decks` + `CardProvenance::SoulboundStarter` | **Never** | **Never** |
| Safe-Pocket Rough Minerals | `ExtractionSatchel::safe_pocket` (default 2, max 4 slots) | **Never** | Only after extraction |
| Secured Stash Rough Minerals | `ExtractionSatchel::secured_stash` | **Never** | Yes (explicit opt-in) |
| Unsecured Raid Rough Minerals | `ExtractionSatchel::raid_satchel` | **Yes** (dropped on wipe) | No (not extracted) |
| Earned Tradable Cards | `CardProvenance::EarnedTradable` | No | Yes (if floor stays `>= 1`) |
| Gem-Forged Variant Cards | `CardProvenance::ForgedVariant` | No | Yes (if floor stays `>= 1`) |

---

## 2. Permanent Lapidary Grimoire vs Extractable Rough Minerals

1. **Permanent Learned Design Grimoire (`LapidaryGrimoire`)**:
   - Stores `BTreeMap<LearnedDesignId, LearnedDesignRecord>` behind a private
     field.
   - Exposes `learn`, `contains`, `get`, `len`, `is_empty`, `ids`, `records`,
     and `is_superset_of`.
   - Exposes **zero** remove, clear, drain, take, or overwrite methods.
   - Re-learning an existing `LearnedDesignId` returns `false` and preserves the
     original record intact.
   - Forging consumes only the physical secured mineral lot; the learned design
     remains permanently reusable across unlimited future cuts.

2. **Extractable Rough Minerals (`ExtractionSatchel`)**:
   - Separates physical rough stock into three containers:
     - `raid_satchel`: unsecured loot currently at risk during an active raid.
     - `safe_pocket`: small protected pocket (default `MAX_DEFAULT_SAFE_POCKET = 2`,
       hard-capped at `MAX_SAFE_POCKET_CAPACITY = 4`) that survives raid wipes
       and betrayals so players can safeguard a prized rough crystal.
     - `secured_stash`: safely extracted minerals eligible for cutting at the
       Lapidary Bench.
   - `extract()` moves both `raid_satchel` and `safe_pocket` into
     `secured_stash`.
   - `wipe_and_drop()` empties and returns **only** `raid_satchel`.

---

## 3. PvPvE Extraction and Betrayal Rules

- `ExtractionZoneKind` models `Solo`, `CoOp`, and `PvPvE` encounters.
- `RaidLossReason` captures `Defeat`, `EnvironmentalWipe`, `RaccoonBetrayal`,
  and `ExtractionTimeout`.
- When a raccoon betrayal or raid wipe triggers `PlayerVault::handle_raid_wipe`:
  1. Only unsecured `raid_satchel` rough mineral lots are dropped into
     `WipeOutcome::dropped_minerals`.
  2. `safe_pocket` lots remain inside the player's satchel.
  3. `secured_stash` lots remain untouched.
  4. `LapidaryGrimoire` count is unchanged.
  5. Every `CardProvenance::SoulboundStarter` card remains owned and
     `legal_starter_deck_count >= 1`.

---

## 4. Fixed-Point Optical-Score-to-Card-Ascendancy Formula

To guarantee zero floating-point drift between x86_64 native servers and
`wasm32-unknown-unknown` clients, `ascendancy.rs` computes card ascendancy
strictly in integer basis points (`BPS_SCALE = 10_000` = `100.00%`).

`OpticalMetricsBps::from_unit_f64` converts unit-interval `[0.0, 1.0]` spectral
raytracer outputs from `bevy-gemcut-core` (mapping non-finite inputs safely to
`0` and clamping before rounding).

### 4.1 Inputs and Default Weights

| Term | Input Domain | Base BPS Conversion | Default Weight (BPS) |
| --- | --- | --- | --- |
| Material Tier | `Common`..`Relic` | `2000, 4000, 6000, 8000, 10000` | `1500` |
| Carat Weight | `carat_centi` (`100` = `1.00 ct`) | Piecewise linear saturating (`0..=10000`) | `1000` |
| ISO Brightness | `iso_bps` (`0..=10000`) | Direct clamped BPS | `2500` |
| COS Brightness | `cos_bps` (`0..=10000`) | Direct clamped BPS | `2000` |
| Dispersion Fire | `fire_bps` (`0..=10000`) | Direct clamped BPS | `1500` |
| Scintillation | `scintillation_bps` (`0..=10000`) | Direct clamped BPS | `1500` |
| Windowing Penalty | `windowing_penalty_bps` (`0..=10000`) | Subtracted, floored at `0` | `3500` |

Positive weights sum to exactly `10_000` BPS. Using widened `u64` integer math:

```text
raw_positive_bps = clamp(sum(term_i * weight_i) / 10_000, 0, 10_000)
windowing_deduction_bps = clamp(windowing_penalty_bps * 3_500 / 10_000, 0, 10_000)
final_bps = saturating_sub(raw_positive_bps, windowing_deduction_bps)
```

### 4.2 Piecewise Carat Bonus Curve

- `0..=100` (`0.00..=1.00 ct`): `carat_centi * 30` (`0..=3000` BPS)
- `101..=300` (`1.01..=3.00 ct`): `3000 + (carat_centi - 100) * 20` (`3020..=7000` BPS)
- `301..=600` (`3.01..=6.00 ct`): `7000 + (carat_centi - 300) * 10` (`7010..=10000` BPS)
- `> 600` (`> 6.00 ct`): capped at `10000` BPS

### 4.3 Ascendancy Grade Thresholds and Bonuses

| Final Score Band (BPS) | `AscendancyGrade` | Power | Toughness | Ability Slots | Shader `shimmer_tier` |
| --- | --- | --- | --- | --- | --- |
| `0..=1999` | `Raw` | `+0` | `+0` | `0` | `0` |
| `2000..=3999` | `Cut` | `+0` | `+1` | `0` | `1` |
| `4000..=5999` | `Faceted` | `+1` | `+1` | `0` | `2` |
| `6000..=7799` | `Radiant` | `+1` | `+1` | `1` | `3` |
| `7800..=9199` | `Prismatic` | `+2` | `+2` | `1` | `4` |
| `9200..=10000` | `Flawless` | `+2` | `+2` | `2` | `5` |

### 4.4 Tournament-Normalized vs Forged-Variant Split

`normalize_for_format(card: &ForgedVariantCard, format_allows_forged: bool)`
cleanly separates visual prestige from competitive balance:

- **`TournamentNormalized` (`format_allows_forged == false`)**: zeroes
  `power_bonus`, `toughness_bonus`, and `ability_slots` while keeping
  `cosmetic_grade_preserved = true`, `grade`, and `shimmer_tier` intact so
  players can display gem-cut cards without competitive stat distortion.
- **`ForgedVariantAllowed` (`format_allows_forged == true`)**: enables the full
  stat and ability-slot bonuses for Roguelike, PvPvE, and Rule-0 Forged
  Commander sessions.

---

## 5. Opt-In Unanimous Ante and Political Wagers

Ante wagering in `ante.rs` is **opt-in and disabled by default**
(`AntePolicy::default().enabled == false`).

### 5.1 Enforcement Modes (`WagerEnforcement`)

1. **`PlayerNegotiated`**: Peer-to-peer treaty or wager between at least two
   consenting player seats (`broker_fee_bps = 0`).
2. **`NpcEnforced { broker_id, fee_bps }`**: Faction or merchant broker escrows
   the wager across at least two consenting seats, recording the clamped broker
   fee BPS in the final `SettlementLedger`.
3. **`EnvironmentalEnforced { hazard_id, toll_label }`**: Spatial anomaly or
   hazard toll agreed to by one or more consenting seats. Settling via
   `settle_environmental_toll()` forfeits staked non-soulbound items to
   `to_seat: None`.

### 5.2 Fail-Closed Escrow Guarantees

`AnteEscrow::lock` validates every condition atomically before transitioning
into `EscrowState::Locked`:

1. Policy `enabled == true` and enforcement kind is allowed.
2. Minimum participating seat count satisfied (`>= 2` for player/NPC, `>= 1`
   for environmental).
3. **Unanimous opt-in consent**: every participating seat must have
   `opted_in == true`. This invariant is unconditional and cannot be turned off
   by policy flags.
4. Every participating seat has verified `legal_starter_deck_count >= 1`.
5. Per-seat card count respects `policy.max_wager_cards_per_seat`.
6. Zero `CardProvenance::SoulboundStarter` cards in any stake.
7. Zero duplicate card instance IDs or mineral lot IDs across stakes.
8. Total staked items `>= 1`.

Settlement (`settle_to_winner`, `settle_environmental_toll`, `refund_all`) is
single-shot and atomic: calling any terminal transition twice returns
`AnteError::AlreadySettled`.

---

## 6. Unlosable Soulbound Starter Deck Floor

- Every `PlayerVault` is constructed through
  `PlayerVault::new_with_starter_deck`, stamping every starter card with
  `CardProvenance::SoulboundStarter`.
- Even if an empty starter card slice is passed, the constructor automatically
  provisions a canonical fallback anchor starter card so
  `legal_starter_deck_count() >= 1` holds from tick zero.
- `CardProvenance::SoulboundStarter.allows_action(action)` returns `false` for
  all six transfer actions: `AnteWager`, `Trade`, `Theft`, `BetrayalDrop`,
  `RaidWipeDrop`, and `Sacrifice`.
- `PlayerVault::remove_transferable_card` and `AnteEscrow::lock` both enforce
  soulbound immunity and floor preservation independently (defense in depth).

---

## 7. Formal Verification Harnesses (`#[cfg(kani)]`)

`src/formal_proofs.rs` defines **five bounded zero-escape `#[cfg(kani)]`
harnesses** backed by explicit integer range clamping and bitmasking (zero
escape primitives):

1. `verify_grimoire_design_permanence_on_wipe` -- design sets grow
   monotonically and retain every learned design across wipe events.
2. `verify_soulbound_starter_immunity` -- soulbound starter provenance rejects
   every transfer, wager, trade, theft, drop, betrayal, and sacrifice action.
3. `verify_collection_floor_never_empty` -- legal starter deck count stays
   strictly `>= 1` across arbitrary loss requests.
4. `verify_optical_ascendancy_bounded_and_monotonic` -- production
   `compute_ascendancy_score` stays within `[0, 10_000]` BPS, non-decreasing in
   ISO/COS/Fire/Scintillation, and non-increasing in Windowing penalty.
5. `verify_unanimous_ante_consent_required` -- escrow gate fails closed when
   disabled, zero seats participate, or any wagering seat withholds consent.

---

## 8. Verification Commands

Run with `CARGO_BUILD_JOBS=2` and `-j 2`:

```bash
cargo fmt -p ef-lapidary-extraction -- --check
cargo clippy --offline -j 2 -p ef-lapidary-extraction --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-lapidary-extraction
cargo test --offline -j 2 -p ef-lapidary-extraction
python3 scripts/check_wall.py
python3 scripts/check_proof_ratchet.py --json
```
