# Endgame Roguelike Modes: Divergent Universe & Currency Wars

Clean-room specification for the replayable endgame modes of **Elysian Fields**: a *Slay the Spire*–inspired **3-Plane branching Domain DAG** uniting **Simulated & Divergent Universe** (`ef-roguelike-core`) and **Currency Wars** (`ef-currency-wars`) directly on top of the deterministic MTG + Commander kernel (`ef-mtg-rules`). Both modes support **solo runs** and **2–4 player co-op raids** while preserving strict headless purity (zero `bevy_render`, `wgpu`, audio-backend, or OS dependencies).

---

## 1. Unified Endgame Loop

Every endgame run executes as a layered pipeline over the authoritative rules engine rather than a separate mini-game ruleset. Deck drafting, Blessings, Dual-Path Equations, Curios, Golden Blood's Boons, Currency Wars units, and synthesized equipment all feed deterministic modifiers into real `ef-mtg-rules` encounters—preserving Weakness Break, Ultimate Energy, APNAP priority, LIFO stack resolution, and Boss Phase Sagas (see [`HSR_PLANAR_SETS.md`](./HSR_PLANAR_SETS.md)).

```mermaid
flowchart LR
    subgraph Run["3-Plane Branching Domain DAG (ef-roguelike-core)"]
        P1["Plane 1\n(Opening Arc)"] --> B1["Plane 1 Boss"]
        B1 --> P2["Plane 2\n(Escalation)"]
        P2 --> B2["Plane 2 Boss"]
        B2 --> P3["Plane 3\n(Apex Convergence)"]
        P3 --> B3["Plane 3 Boss\n(Extract RunSaveFile)"]
    end

    subgraph Economy["Currency Wars Layer (ef-currency-wars)"]
        ECON["Gold Income, Streaks\n& Capped Interest"]
        SHOP["Lockable Rotating Shop\n& XP Leveling (3..=10)"]
        ROSTER["1★→2★→3★ Star-Merge,\nBonds (2/4/6) & Gear"]
    end

    subgraph Kernel["Authoritative Rules Kernel (ef-mtg-rules)"]
        DUEL["MTG + Commander Duel,\nTelegraphed Enemy Intents\n& Archenemy Boss Phases"]
    end

    Run -->|"Active Blessings, Equations,\nCurios & Day/Night Boons"| DUEL
    Economy -->|"Deployed Squad, Traits\n& Synthesized Equipment"| DUEL
    DUEL -->|"Victory/Defeat, Gold,\nCard Draft & Removal"| Run
    DUEL -->|"Round Outcome &\nStreak Update"| ECON
    ECON --> SHOP --> ROSTER
```

### 1.1 The 3-Plane Branching Domain DAG

Each expedition generates a deterministic `PlaneMap` across three planes (`PlaneIndex(1..=3)`) seeded by `RunRng` (a serializable SplitMix64 generator). Every plane contains multiple rows of branching `DomainNode` entries connected by forward-only directed edges converging on a single **`Boss`** node per plane. Invalid edge jumps fail closed with a typed `RoguelikeError`.

| `DomainKind` | Encounter / Event Purpose | Run-Deck & Economy Impact |
| --- | --- | --- |
| `Combat` | Standard skirmish against planar enemy pods with telegraphed intents | Awards draftable cards, `1*`/`2*` Blessings, and base round gold |
| `Elite` | High-pressure Weakness Break fight against armored champions | Guarantees higher-tier Blessings, Curio picks, or equipment components |
| `Occurrence` | Narrative choice room shaped by the active plane's arc | Grants Weighted Curios, Golden Blood's Boons, card transforms, or risky bargains |
| `Reward` | Zero-combat bounty node with curated choices | Rapid Blessing enhancement, card addition, or component cache |
| `Transaction` | Planar merchant outpost | Spends accumulated gold on Blessings, Curios, card removal, or shop refreshes |
| `Escapade` | Lighthearted gamble, trial, or challenge room | Trades HP or Negative Curio risk for high-value synergy rewards |
| `Respite` | Safe recovery camp before major fights | Restores `SquadHp`, enhances an existing Blessing, or trims bloated cards from the run deck |
| `Boss` | Plane-ending multi-phase confrontation (`Phase 1` → `Phase 2` → `Phase 3`) | Unlocks the next plane; clearing Plane 3 enables `RunSaveFile` extraction |

Node visitation uses an exhaustive `VisitState` enum (`Unvisited`, `Current`, `Cleared`) rather than boolean flags. Forward reachability from row `0` to each plane's `Boss` node is guaranteed at generation time.

### 1.2 Telegraphed Intents & Persistent Run-Deck Shaping

- **Telegraphed Enemy & Boss Intents:** Before priority passes in combat, enemies and planar bosses expose deterministic next-action intent descriptors (single-target strike, sweeping AoE, Toughness recovery, summon reinforcement, or Phase transform threshold). Players plan blockers, Break timing, Instant-speed responses, and Ultimate Energy windows against visible intent rather than guessing blindly.
- **Persistent Run-Deck Drafting:** Clearing nodes lets players **draft** new cards into their expedition deck, **enhance** existing cards or Blessings, or **remove** starter cards at `Transaction`, `Occurrence`, and `Respite` nodes. Run-deck mutations remain scoped to the expedition so competitive and standard Commander decks stay untouched.
- **Deterministic Snapshot Parity:** Both `RoguelikeRunState` and Currency Wars boards serialize cleanly through `serde_json` (`to_snapshot_json` / `from_snapshot_json`), allowing mid-run suspend/resume, reconnect recovery, and deterministic replay verification.

---

## 2. Simulated & Divergent Universe Layer (`ef-roguelike-core`)

`ef-roguelike-core` owns deterministic run seeding, the 3-plane DAG, Path Blessings, Dual-Path Equations, Curios, Golden Blood's Boons, Threshold Protocol difficulty scaling, co-op party voting, and save-file extraction.

### 2.1 The 10 HSR Paths

Endgame expeditions expand the core nine-Path taxonomy from [`HSR_PLANAR_SETS.md`](./HSR_PLANAR_SETS.md) with **`Propagation`** to support swarm/basic-attack token archetypes:

| `HsrPath` | Endgame Archetype Focus |
| --- | --- |
| `Destruction` | Low-HP berserk scaling, splash damage, self-risk payoff |
| `Preservation` | Shield counters, Ward walls, damage redirection, quake retaliation |
| `Hunt` | Turn-order velocity, single-target execution, crit cascades |
| `Abundance` | Max-HP inflation, sustained healing loops, dewdrop conversion |
| `Nihility` | Damage-over-time stacking, Weakness Break amplification, attrition |
| `Elation` | Follow-up chains, random payoff bursts, stack-copy chaos |
| `Harmony` | Break-effect buffs, untap/action advance, team-wide aura stacking |
| `Erudition` | AoE blasts, Ultimate Energy refund loops, brain-in-a-vat bursts |
| `Remembrance` | Freeze/Stasis lockdown, dissociation damage, memory echoes |
| `Propagation` | Basic-attack amplification, spore multiplication, wide token swarms |

### 2.2 Blessings & Dual-Path Equations

- **Blessing Tiers & Enhancements:** Each `Blessing` carries a `BlessingTier` (`OneStar`, `TwoStar`, `ThreeStar`), an `HsrPath`, and a `BlessingEnhancement` (`Base` or `Enhanced`, typically upgraded at `Respite` or `Reward` nodes).
- **Automatic Dual-Path Equations:** A `DivergentEquation` pairs a `primary_path` (`primary_required`) with a `secondary_path` (`secondary_required`) across four tiers (`OneStar`, `TwoStar`, `ThreeStar`, `Boundary`). Whenever a player or co-op squad acquires or upgrades Blessings, the engine automatically evaluates every equation through one shared path-counting routine (`evaluate_equations` / `evaluate_equations_from_counts`):

```mermaid
stateDiagram-v2
    [*] --> Dormant
    Dormant --> Active: Both Path counts meet required thresholds
    Active --> Expanded: Enhanced or surplus Path Blessings threshold met
```

| `EquationStatus` | Trigger Condition | Effect Profile |
| --- | --- | --- |
| `Dormant` | Missing either `primary_required` or `secondary_required` Blessings | Progress tracked visually; zero active combat bonus |
| `Active` | Both Path counts meet their required thresholds | Dual-path synergy unlocks immediately for encounters |
| `Expanded` | Active requirements met plus enhanced/surplus Path investment | Amplified keystone modifier carrying deep into Plane 3 |

### 2.3 Weighted & Negative Curios

`CurioKind` distinguishes three explicit artifact categories:

- **`Standard`:** General-purpose relics modifying combat tempo, draw odds, HP recovery, or economy income.
- **`Weighted { target_path: HsrPath }`:** Path-biased synergy artifacts that tilt future Blessing draft offers toward `target_path` so players can steer builds deliberately toward a target Dual-Path Equation.
- **`Negative`:** Handicap artifacts—either accepted for high-risk `Occurrence`/`Escapade` bargains or forcibly injected by elevated **Threshold Protocol** levels—imposing constraints such as reduced healing, higher shop costs, or tougher elites.

### 2.4 Golden Blood's Boons (`Day` / `Night` Cycle)

Expeditions track a rotating `DayNightPhase` (`Day` ↔ `Night`). Each `GoldenBloodBoon` defines both a **`day_bonus`** and a **`night_bonus`** alongside its `active_phase`. Advancing the cycle (`advance_cycle()`) toggles every active boon cleanly between phases, encouraging players to time aggressive pushes, defensive stalls, or Boss Phase triggers to align with the favorable half of the cycle.

### 2.5 Threshold Protocol (`0..=8`)

Veteran players climb the validated **`ThresholdProtocol(u8)`** ladder (`0..=8`; values above `8` fail closed with a typed error). Each tier returns deterministic `ProtocolModifiers`:

| Field | Gameplay Effect |
| --- | --- |
| `enemy_hp_bps` | Basis-point multiplier scaling enemy and boss maximum HP above baseline (`10_000` bps = `1.0x`) |
| `enemy_toughness_bonus` | Additional `Toughness` counters added to elites and bosses, rewarding Break-focused builds |
| `forced_negative_curios` | Number of `CurioKind::Negative` handicaps dealt at run start |
| `starting_gold_delta` | Signed adjustment to initial expedition gold (tightening early-plane economy at higher tiers) |

### 2.6 Save File Extraction (`RunSaveFile`)

Clearing Plane 3 allows players to invoke `extract_save_file(&self)` on `RoguelikeRunState`, exporting an immutable **`RunSaveFile`** snapshot containing:

- `seed`, `protocol`, and `mode` (`Solo` or `CoOp`)
- Collected `blessings`, `curios`, and `boons`
- Resolved `equations_status`
- `squad_hp_remaining`

Extracted `RunSaveFile` artifacts plug directly into **Boss Rush** challenges and **Co-Op Planar Raids**, letting players pit perfected builds against multi-phase Archenemy encounters without re-grinding all three planes.

---

## 3. Currency Wars Layer (`ef-currency-wars`)

`ef-currency-wars` layers an auto-battler-inspired economic, roster-building, and equipment-synthesis loop directly alongside the card-duel run loop. Every economy roll, unit merge, and raid transfer is deterministic and driven by `CurrencyRng` (SplitMix64).

### 3.1 Gold Economy, Streaks & Capped Interest

`EconomyWallet` tracks `gold`, `interest_cap` (base **`5`**), `xp`, `level` (`3..=10`), `streak`, `shop_locked`, `free_rolls`, and `bench_extra_slots`. At the end of each combat round, `settle_round_income(outcome)` returns a transparent `IncomeBreakdown`:

| Component | Rule |
| --- | --- |
| **Base Round Income (`base`)** | Flat `5` gold per settled round |
| **Capped Interest (`interest`)** | `+1` gold per `10` gold banked (`min(gold / 10, interest_cap)`); base cap `5` (`50g`), raised when `CompoundDividend` is active |
| **Streak Bonus (`streak_bonus`)** | Escalating `0 / 1 / 2 / 3` gold ladder along consecutive `WinStreak(u32)` or `LossStreak(u32)` chains; resets to `Neutral` on streak break |

### 3.2 Lockable Rotating Shop & XP Leveling

- **Shop Locking (`ShopLockState::{Unlocked, Locked}`):** Locking the shop freezes all unpurchased `ShopOffer` slots (`OfferState::Available` vs `Sold`) across the next round boundary—critical when holding gold to hit an interest breakpoint while saving a third copy needed for a Star-Merge.
- **Free Rolls:** Effects such as `FreeMarketRefresh` stock `free_rolls`, consumed before spending gold on shop refreshes.
- **XP Leveling (`buy_xp`):** Spending `4` gold grants `+4` XP across levels **`3..=10`**. Each level expands `max_deployed()` roster capacity and shifts `level_odds(level) -> [u8; 5]` (always summing strictly to `100`) smoothly from low-cost `1g`–`2g` early units toward high-cost `4g`–`5g` carries.

### 3.3 Positioning, 3-of-a-Kind Star-Merge & Tiered Bonds

- **Three Explicit Zones (`UnitPosition`):**
  - **`OnField`** — Active front-line units contributing full combat presence and trait count.
  - **`OffField`** — Rear-line support units still contributing trait count toward active Bonds.
  - **`Bench`** — Reserve units waiting for Star-Merge copies or tactical swaps; **ignored** when evaluating Bonds.
- **Automatic Star-Merge (`1★ → 2★ → 3★`):** Buying or owning three identical units of the same `StarRank` (`One` → `Two` → `Three`) merges them automatically into the next rank. Equipped `SynthesizedEquipment` transfers onto the upgraded unit up to `MAX_EQUIPMENT_SLOTS = 3`; any overflow items return safely to stash so gear is never silently destroyed.
- **Tiered Faction Bonds (`2 / 4 / 6`):** `evaluate_bonds(&[RosterUnit])` counts **unique deployed `unit_id`s** across `OnField` + `OffField` (duplicate copies of the same unit never inflate a Bond count) and classifies each `BondTrait` (`AstralExpress`, `StellaronHunters`, `Ipc`, `XianzhouAlliance`, `FamilyOfPenacony`, `ChrysosHeirs`, `MaskedFools`, `GeniusSociety`) into `BondBreakpoint::{Inactive, Bronze, Silver, Gold}`.

### 3.4 Symmetric 2-Component Equipment Synthesis

Units equip up to **`MAX_EQUIPMENT_SLOTS = 3`** synthesized items; attempting to equip a fourth fails closed with `CurrencyError::EquipmentSlotsFull`. Every item combines exactly two base `EquipmentComponent`s (`StarlightCore`, `AmberPlate`, `HuntFeather`, `VoidPrism`, `ElationDie`, `HarmonicTuningFork`) through a **strictly symmetric, order-independent** recipe table:

`synthesize(a, b) == synthesize(b, a)` holds across all **36** ordered component pairs (21 distinct recipes), eliminating memorization traps around drag-and-drop slot order.

### 3.5 Investment Strategies & Persistent Squad HP

At strategic checkpoints, players select **`InvestmentStrategy`** modifiers that reshape economic tempo across the run:

| Strategy Variant | Core Economic Effect |
| --- | --- |
| `CompoundDividend { bonus_interest_cap }` | Raises `interest_cap` above the base `5`, unlocking `60g+` interest breakpoints |
| `FreeMarketRefresh { free_rolls_per_plane }` | Grants stocked free shop refreshes at the start of each plane |
| `ExpandedBench { extra_slots }` | Expands bench capacity to hold more speculative Star-Merge pairs |
| `CoOpSyndicate { transfer_bonus_gold }` | Adds bonus gold on cross-seat co-op transfers to reward coordinated carry funneling |

Persistent **`SquadHp`** spans all three planes: winning rounds preserves health and builds win streaks, while losing deducts HP scaled by surviving enemy count and current plane depth (`squad_hp_penalty_on_defeat(surviving_enemies, plane)`).

---

## 4. Co-Op Endgame (`2–4` Players)

Both `ef-roguelike-core` and `ef-currency-wars` natively support **2–4 player** cooperative expeditions modeled on **Two-Headed Giant / Archenemy Planar Boss Raids** (`ExpeditionMode::CoOp { seats, leader }`). `CoOpRaidLedger` enforces `1..=4` valid seats and rejects `0` or `> 4` with `CurrencyError::InvalidSeatCount`.

### 4.1 Planar Boss Scaling

`scale_archenemy_boss(boss_name, base_hp, base_toughness)` produces an `ArchenemyBossPlan` scaling encounter durability proportionally across `1..=4` seats:

- Scales `max_hp` and `toughness` counters upward with `seat_count` so a full 4-player squad still faces meaningful Weakness Break windows.
- Publishes explicit `phase_2_hp_threshold` and `phase_3_hp_threshold` transitions so the entire pod coordinates defensive wards, Ultimate Energy bursts, and Break turns before a Phase shift hits.

### 4.2 Shared `SquadHp` & Co-Op Map Voting

- **Shared `SquadHp`:** Teammates defend a unified health pool (`apply_damage`, `heal`, `is_defeated`). Losing a round affects the whole expedition, turning defensive Preservation/Abundance plays into genuine team-saving moments.
- **Map Node Voting (`MapVoteTally`):** At each branching junction of the 3-plane DAG, seats submit votes (`PlayerId -> NodeId`). Resolution is strictly deterministic:
  1. **Strict majority** wins immediately.
  2. On a tie or plurality split, the **`leader`** seat's vote breaks the tie.
  3. If the leader has not voted, resolution falls back deterministically to the **lowest `NodeId`** among tied top candidates.

### 4.3 Bounded Cross-Seat Gold Transfers & Component Gifting

Each `CoOpSeatState` tracks its own `EconomyWallet`, `CurrencyBoard`, `component_stash`, and `gold_sent_this_plane`:

- **`transfer_gold(from, to, amount, plane_cap)`:** Allows teammates to send loans or carry-funding gold up to a **bounded per-plane cap** (`plane_cap`), preventing degenerate single-turn funnels while enabling coordinated interest breakpoints or emergency XP pushes. If `CoOpSyndicate` is active, bonus gold is minted alongside the transfer.
- **`gift_component(from, to, component)`:** Moves an `EquipmentComponent` directly from sender stash to receiver stash so the squad can complete key symmetric recipes on the teammate holding the primary `3★` carry.

### 4.4 Pooled Path Blessings & Co-Op Bonds

Co-op teamwork uses the **exact same** evaluators as solo play—zero duplicated synergy logic:

- **Pooled Path Equations:** `pooled_path_counts` aggregates Blessings across all teammates' inventories and passes the combined map into `evaluate_equations_from_counts`, enabling the squad to unlock `Active` and `Expanded` Dual-Path Equations collaboratively.
- **Co-Op Bonds:** `evaluate_coop_bonds` pools unique deployed `unit_id`s across every seat's `OnField` + `OffField` zones (still ignoring `Bench`) and runs the shared `evaluate_bonds` evaluator, letting partners split trait responsibilities to reach **Gold-tier (`6`)** Bonds together.

---

## 5. New-Player Hand-Holding & Onboarding Integration

Endgame modes reuse the live-switchable 4-tier **`GuidanceLevel`** policy (`HandHeld`, `ContextualHints`, `CoachOnDemand`, `Experienced`) defined in [`TUTORIAL_AND_ONBOARDING.md`](./TUTORIAL_AND_ONBOARDING.md). Players can dial guidance up or down mid-run without restarting a plane or altering the deterministic command log.

| Endgame Assist Cue | `HandHeld` | `ContextualHints` | `CoachOnDemand` | `Experienced` |
| --- | --- | --- | --- | --- |
| **Dual-Path Equation Progress** | Always shows progress bar, missing Path counts & next `Active`/`Expanded` milestone | Appears on Blessing draft screens and hover | On click / coach prompt | Compact pip badges only |
| **Interest Breakpoint Reminders** | Highlights `10g`/`20g`/`30g`/`40g`/`50g` (and boosted `CompoundDividend` caps) with "keep vs spend" callout | Pulses gently when `1–3g` below next breakpoint | On hover over gold counter | Numeric counter only |
| **Star-Merge Pair Badges** | Prominent `2/3` glow on matching shop/bench units + `1★→2★→3★` preview pulse | Subtle corner pip on `2/3` pairs in shop | On hover over matching unit | Standard portrait art |
| **Equipment Synthesis Preview Arrows** | Dragging or hovering any component displays live symmetric recipe arrows for every valid pair + `3/3` slot warning | Shows arrow for hovered target pair only | On demand recipe sheet | Compact icon badge |
| **Co-Op Vote & Pooled Synergy Hints** | Highlights teammate vote counts, leader tie-break badge, and pooled Bond/Equation upgrades before confirming | Appears when a transfer or pick crosses a breakpoint | On demand raid panel | Raw counts & seat icons |
| **Telegraphed Boss Intent Cards** | Plain-language breakdown linking incoming intent to recommended Weakness Break / Shield response | Compact intent icon + tooltip on hover | On hover | Icon & damage number |

> **Permanent Player Agency:** Mastery streaks never lock out or auto-downgrade **`HandHeld`**. Newcomers learning Dual-Path Equations, interest thresholds, Star-Merge timing, or symmetric synthesis may keep warm, explicit signposting permanently across solo runs, Threshold Protocol climbs, and 4-player Co-Op Raids.

> **Fairness Note on Rewind:** Consistent with [`TUTORIAL_AND_ONBOARDING.md`](./TUTORIAL_AND_ONBOARDING.md), `CheckpointStack` safe rewind is scoped to **single-player story**, **tutorial lessons**, and **opt-in solo practice** encounters. Multi-seat Co-Op Raids advance forward deterministically without mid-turn rewind once teammate actions, votes, or hidden rolls are committed.

---

## 6. Clean-Room & Headless Architecture Alignment

- **Zero GPU / OS Coupling:** Both `ef-roguelike-core` and `ef-currency-wars` depend solely on `ef-mtg-rules`, `serde`, `serde_json`, and `thiserror` (`edition = "2024"`, workspace lints enabled). They compile identically on host, authoritative server, and `wasm32`.
- **Single Source of Synergy Truth:** Solo and co-op modes share `evaluate_equations_from_counts` and `evaluate_bonds`, preventing rule drift between 1-player runs and 4-player Archenemy pods.
- **Related Specifications:** [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`HSR_PLANAR_SETS.md`](./HSR_PLANAR_SETS.md) · [`INSCRYPTION_META_DESIGN.md`](./INSCRYPTION_META_DESIGN.md) · [`TUTORIAL_AND_ONBOARDING.md`](./TUTORIAL_AND_ONBOARDING.md)

---

## 7. Experimental PvPvE Mode: The Trashy Raccoon Betrayal

Implemented in the headless **`ef-roguelike-pvpve`** crate, *The Trashy Raccoon* layers optional social-deduction defection onto 2–4 player co-op raids without altering the baseline cooperative contract.

### 7.1 Strict Lobby Opt-In (`PureCoOpOnly` Default)

- **`BetrayalLobbyRule::PureCoOpOnly` (Default):** Fails closed with `PvPvEError::BetrayalDisabled` on every betrayal command—pure co-op squads can never be ambushed by an unannounced traitor.
- **`BetrayalLobbyRule::PvPvEBetrayalEnabled { extraction_stash_target, max_syndicate_size }`:** Explicitly enables covert sabotage, overt betrayal, accusations, Trash Syndicates, and Dumpster Escape Pod extraction for consenting pods.

### 7.2 Covert-to-Overt Lifecycle & Auto-Unmasking

| Stage | State | Allowed Actions & Consequences |
| --- | --- | --- |
| **Loyalist** | `Allegiance::Loyalist` | Defends `loyalist_squad_hp` and `shared_loot_gold`; may accuse suspects or declare overt betrayal |
| **Covert Raccoon** | `Allegiance::CovertRaccoon` | Rummages domain trash cans (`RummageTrashcan`), skims `shared_loot_gold` (`SkimSharedLoot`), and slips negative curios (`SlipNegativeCurio`); every illicit move raises hidden `suspicion` |
| **Auto-Unmask (`100+`)** | `Allegiance::OvertRaccoon { mode: SoloHeist, .. }` | Reaching `suspicion >= 100` automatically unmasks the thief, detaches them from the Loyalist pool, assigns `personal_hp` and `bounty_gold`, and fires `"aha-trashcan-betrayal-stinger"` |
| **Overt Betrayal** | `OvertRaccoon` / `RaccoonSyndicate` | Voluntarily breaks ranks (`SoloHeist`, `BossOpportunist`, or `FormTrashSyndicate`), fires `"aha-trashcan-betrayal-stinger"`, and opens lawful PvP targeting against Loyalists and rival raccoons |

### 7.3 Trash Syndicates & Dumpster Extraction Win Condition

- **Trash Syndicate Alliances:** An overt raccoon in `FormTrashSyndicate` stance can invite partners (`AcceptSyndicate`) up to `max_syndicate_size`. Syndicate allies cannot PvP-target one another (friendly fire blocked) and pool their `stash_value` toward extraction.
- **Formal Accusations (`AccuseSeat`):** Catching a `CovertRaccoon` unmasks them immediately, fires `"aha-trashcan-betrayal-stinger"`, and awards Loyalist bounty gold. Falsely accusing an innocent `Loyalist` pays table compensation gold and raises `chaos_meter`.
- **Dumpster Escape Pod (`AttemptDumpsterExtraction`):** Any `OvertRaccoon` or `RaccoonSyndicate` meeting `extraction_stash_target` claims an immediate `PvPvEOutcome::RaccoonHeistVictory { winners }` before Loyalists finish the boss (`LoyalistVictory`) or wipe (`BossWipeDefeat`).

### 7.4 Fog-of-War Suspicion Redaction

`redact_pvpve_for_seat(state, viewer)` enforces strict seat-based visibility:

- **Loyalists** observe only `RedactedAllegianceView::LoyalistOrUnproven { suspicion_tier }` (`Calm` `0..=24`, `Shifty` `25..=59`, `RattlingCans` `60..=99`, `CaughtRedHanded` `100+`)—never the `CovertRaccoon` variant, exact `suspicion`, `stolen_gold`, or `contraband_curios`.
- **Covert raccoons** see `SelfCovertRaccoon` strictly for their own seat.
- **Victims** see only `own_planted_curios` slipped onto their own seat.

### 7.5 Onboarding & Fairness Safeguards

- The mode is strictly opt-in behind `PvPvEBetrayalEnabled`; newcomers using **`HandHeld`** or **`ContextualHints`** in standard co-op remain completely shielded from betrayal mechanics.
- In opted-in betrayal pods, `HandHeld` clarifies coarse `SuspicionTier` meanings, false-accusation compensation rules, and PvP targeting boundaries before confirming an action—without ever leaking hidden covert roles.
- Consistent with co-op raids, PvPvE pods run forward deterministically with full `serde_json` snapshot parity and no mid-turn rewind once hidden rolls or accusations commit.
