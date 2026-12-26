# Divergent Universe Equations, Currency Wars Market & Trashy Raccoon 1v3 PvPvE

This specification documents the **G49** architecture uniting three pure-Rust, `#![forbid(unsafe_code)]`, deterministic, `serde`-serializable, and `wasm32-unknown-unknown`-clean gameplay crates that compile independently in parallel with zero new external dependencies:

1. **Divergent Universe Equation Engine** ([`ef-divergent-universe-equations`](../../crates/ef-divergent-universe-equations/src/lib.rs)) — Slay-the-Spire × HSR Divergent Universe run-deck state machine featuring the 12-Path Equation synergy evaluator, Curio catalog with break penalties, weighted branching Occurrences, SplitMix64 replay digesting, and Ascension `A0`–`A20` scaling.
2. **Currency Wars Economy & Blind Auction Market** ([`ef-currency-wars-market`](../../crates/ef-currency-wars-market/src/lib.rs)) — Zero-float shop, synthesis, `1★ -> 2★ -> 3★` Star-Merge roster, faction Bond breakpoints, shared unit pool, interest/streak income engine, and 4-player blind auction market backed by a strictly conserved integer `GoldLedger`.
3. **Trashy Raccoon 1v3 Betrayal Director** ([`ef-raccoon-betrayal-director`](../../crates/ef-raccoon-betrayal-director/src/lib.rs)) — Real-time Co-Op vs 1v3 betrayal director layering hidden defection contracts, fog-of-war per-seat suspicion redaction with automated zero-leak auditing, mid-boss Heel-Turn audio shift cues (`CoOpRaid -> HeelTurnBetrayal -> FinalHeist`), emergency vote-kick/reveal mechanics, strictly conserved integer loot/bounty extraction payouts, and a deterministic 200-raid fairness soak.

Related specifications:

- [ROGUELIKE_ENDGAME_AND_PVPVE.md](ROGUELIKE_ENDGAME_AND_PVPVE.md)
- [ENDGAME_ROGUELIKE.md](ENDGAME_ROGUELIKE.md)
- [AUDIO_VFX_CHOREOGRAPHY.md](AUDIO_VFX_CHOREOGRAPHY.md)
- [HSRMD_STAGE3D_AUDIOBOOK_AND_GENRE_BRIDGE.md](HSRMD_STAGE3D_AUDIOBOOK_AND_GENRE_BRIDGE.md)
- [FORMAL_VERIFICATION_STANDARDS.md](FORMAL_VERIFICATION_STANDARDS.md)

---

## 1. End-to-End G49 Architecture

```mermaid
flowchart LR
    subgraph G49_1["G49.1: ef-divergent-universe-equations"]
        PATHS["12-Path Resonance\n& SpoilerTier"]
        EQ["Equation Evaluator\n& Blessing Enhancements"]
        CUR["Curios & Weighted\nOccurrences"]
        ASC["Ascension A0-A20\nScaling & BossPhaseMode"]
        RUN["DivergentRunState\n(SplitMix64 + ReplayDigest)"]
    end

    subgraph G49_2["G49.2: ef-currency-wars-market"]
        LEDGER["GoldLedger\n(Zero-Float Integer\nConservation + FNV-1a)"]
        ECON["Interest, Streaks,\nXP & Level Odds"]
        SHOP["SharedUnitPool\n& 1★→2★→3★ Star-Merge"]
        BONDS["Faction Bonds &\nComponent Synthesis"]
        AUCT["4p BlindAuction\n(TieBreakRule & Burn Split)"]
    end

    subgraph G49_3["G49.3: ef-raccoon-betrayal-director"]
        DIR["RaccoonBetrayalDirector\n(1v3 Orchestrator)"]
        CTR["Hidden Defection\nContracts"]
        FOG["Fog-of-War Redaction\n& Zero-Leak Auditor"]
        BGM["AudioShiftCue Arc\nCoOpRaid → HeelTurnBetrayal\n→ FinalHeist"]
        VOTE["Emergency Vote-Kick\n& Reveal Quorum"]
        SETTLE["DirectorPayoutLedger\n(Gold & Shard Conservation)"]
        SOAK["200-Raid Fairness Soak\n(FNV-1a Digest)"]
    end

    PATHS --> EQ --> RUN
    CUR --> RUN
    ASC --> RUN
    LEDGER --> ECON --> SHOP --> BONDS
    LEDGER --> AUCT
    CTR --> DIR
    FOG --> DIR
    BGM --> DIR
    VOTE --> DIR
    DIR --> SETTLE
    DIR --> SOAK
```

---

## 2. G49.1 — Divergent Universe Equation Engine (`ef-divergent-universe-equations`)

[`crates/ef-divergent-universe-equations`](../../crates/ef-divergent-universe-equations/src/lib.rs) implements the standalone Slay-the-Spire × HSR Divergent Universe progression kernel.

### 2.1 Core Submodules & Contracts

| Module | Primary Exports | Responsibility |
| --- | --- | --- |
| `paths` | `PathId`, `PathResonanceStatus`, `ResonanceStage`, `SpoilerTier` | Models the 12 HSR Paths, resonance stages (`3/6/9`), and spoiler gating tiers (`EarlyBook`/`MidBook`/`Full`). |
| `equations` | `Blessing`, `BlessingEnhancement`, `DivergentEquation`, `EquationTier`, `evaluate_all_equations`, `evaluate_path_resonances` | Counts path synergies across drafted blessings and unlocks 3-tier Dual-Path Equation activations (`2/1`, `4/2`, `6/3`). |
| `curios` | `Curio`, `CurioAggregate`, `CurioBreakPenalty`, `CurioPolarity`, `aggregate_curio_modifiers`, `trigger_curio_use` | Tracks positive/negative Curios, break penalties, and deterministic aggregate modifiers. |
| `occurrences` | `ChoiceCost`, `OccurrenceChoice`, `OccurrenceEvent`, `OutcomeTableEntry`, `select_weighted_outcome` | Weighted branching Occurrence events with explicit resource costs and outcome tables. |
| `ascension` | `AscensionLevel`, `AscensionModifiers`, `BossPhaseMode`, `MIN_ASCENSION`, `MAX_ASCENSION` | Monotonic Ascension `A0`–`A20` difficulty scaling and Threshold Protocol equivalence. |
| `engine` | `DivergentRunState`, `EffectiveRunModifiers`, `ReplayCommand`, `RunEvent`, `RunSnapshot`, `RunStatus` | Deterministic run state machine supporting command replay, snapshots, and modifier projection. |
| `rng` | `SplitMix64`, `ReplayDigest`, `mix64` | Seeded PRNG and digesting ensuring native/Wasm replay determinism. |
| `interop` | `ef-roguelike-core` conversions | Typed conversions to/from `ef-roguelike-core` (`HsrPath`, `EquationStatus`, `ThresholdProtocol`, `Curio`). |
| `showcase` | `DivergentUniverseShowcase`, `run_divergent_universe_showcase`, `run_divergent_universe_showcase_json` | Deterministic showcase report and JSON export API. |

---

## 3. G49.2 — Currency Wars Economy & Blind Auction Market (`ef-currency-wars-market`)

[`crates/ef-currency-wars-market`](../../crates/ef-currency-wars-market/src/lib.rs) implements the zero-float integer economy, squad-building shop, and 4-player blind auction market.

### 3.1 Core Submodules & Conservation Guarantees

| Module | Primary Exports | Responsibility |
| --- | --- | --- |
| `ledger` | `GoldLedger`, `ConservationSnapshot`, `LedgerEntry`, `LedgerTxKind`, `SeatId`, `Fnv1aHasher`, `MarketRng` | Authoritative integer gold ledger asserting `sum(wallets) + bank + burned + escrow == total_minted` (widened `u128`) with FNV-1a history digests. |
| `economy` | `PlayerEconomy`, `IncomeBreakdown`, `InterestTier`, `RoundOutcome`, `StreakState`, `interest_for_gold`, `level_odds` | Base round income, win/loss streak bonuses, capped interest tiers, shop roll cost, XP leveling (`MIN_LEVEL`–`MAX_LEVEL`), and cost-tier odds tables. |
| `roster` | `SharedUnitPool`, `PlayerBoard`, `RosterUnit`, `ShopOffer`, `StarRank`, `MergeEvent`, `BondStatus`, `SynthesizedItem`, `synthesize_components` | Shared pool depletion/return, `1★ -> 2★ -> 3★` automatic Star-Merge consolidation, faction Bond breakpoint evaluation, and component synthesis. |
| `auction` | `BlindAuction`, `AuctionLot`, `AuctionLotOutcome`, `AuctionSettlement`, `TieBreakRule`, `split_burn_amount` | 4-player blind escrow auctions (`POD_SEAT_COUNT`), deterministic tie-breaking, and integer burn/redistribution splitting. |
| `market` | `CurrencyWarsMarket`, `MarketConfig`, `RefreshOutcome`, `SeatState` | High-level multi-seat market coordinator orchestrating shop refreshes, purchases, merges, and auctions. |
| `report` | `CurrencyWarsMarketReport`, `run_currency_wars_market_showcase`, `run_currency_wars_market_showcase_json` | Deterministic showcase report and JSON export API. |

Zero floating-point arithmetic is used across economy, interest, odds, Star-Merge, and auction calculations, eliminating platform drift between x86_64 and `wasm32-unknown-unknown`.

---

## 4. G49.3 — Trashy Raccoon 1v3 Betrayal Director (`ef-raccoon-betrayal-director`)

[`crates/ef-raccoon-betrayal-director`](../../crates/ef-raccoon-betrayal-director/src/lib.rs) reuses [`ef-roguelike-pvpve`](../../crates/ef-roguelike-pvpve/src/lib.rs), [`ef-pvpve-betrayal-engine`](../../crates/ef-pvpve-betrayal-engine/src/lib.rs), and [`ef-mtg-rules`](../../crates/ef-mtg-rules/src/lib.rs) without depending on G49.1 or G49.2 so all three crates compile independently in parallel.

### 4.1 Core Mechanics

| Module | Primary Exports | Responsibility |
| --- | --- | --- |
| `contracts` | `DefectionContract`, `DefectionContractKind`, `ContractProgress`, `ContractTriggerEvent` | Deterministic hidden defection contracts (`VaultSkimTarget`, `BossSabotage`, `SuspicionShadow`, `ExtractionStash`) unlocking heist bonus points clamped to `35..=60%`. |
| `audio` | `MusicPhase`, `AudioShiftCue`, `CUE_COOP_RAID_STEM`, `CUE_HEEL_TURN_SHIFT`, `CUE_FINAL_HEIST_SHIFT` | Monotonic music/audio state machine transitioning `CoOpRaid -> HeelTurnBetrayal -> FinalHeist`, pairing the Heel-Turn shift with `ef_roguelike_pvpve::BETRAYAL_STINGER_CUE`. |
| `redaction` | `DirectorRedactedView`, `DirectorSeatView`, `RedactionViolation`, `audit_view_zero_leak` | Per-seat fog-of-war view projection embedding `ef_roguelike_pvpve::redact_pvpve_for_seat` plus an automated JSON-and-field zero-leak auditor verifying zero pre-reveal leaks. |
| `director` | `RaccoonBetrayalDirector`, `DirectorPhase`, `VoteOutcome`, `VoteResolution` | Orchestrates pre-raid arming, covert skimming, suspicion auto-unmask (`>= 100`), mid-boss Heel-Turn threshold (`<= 55%` scaled boss HP), emergency vote-kick/reveal quorum, and combat resolution. |
| `settlement` | `DirectorOutcome`, `DirectorPayoutLedger`, `DirectorSeatPayout`, `settle_director_ledger` | Reconciles `CoOpVictory`, `TraitorHeistVictory`, and `DoubleLossBossWipe` against `ef_pvpve_betrayal_engine::settle_raid` with strict gold and shard integer conservation. |
| `soak` | `run_fairness_soak`, `SoakSummaryReport`, `RaidSoakRecord`, `SOAK_RAID_COUNT`, `DEFAULT_SOAK_SEED` | Runs a deterministic 200-raid fairness soak auditing every pre-reveal turn for zero redaction leaks and every mutation for exact integer conservation. |
| `report` | `RaccoonBetrayalShowcaseReport`, `run_raccoon_betrayal_director_showcase`, `run_raccoon_betrayal_director_showcase_json` | Deterministic showcase report and JSON export API for downstream `[G49.4]` wiring. |

### 4.2 Fog-of-War & Redaction Invariants

Prior to public reveal (`!is_revealed && !phase.is_terminal()`), `audit_view_zero_leak` enforces that every non-traitor seat's `DirectorRedactedView` (and its serialized JSON bytes) satisfies:

1. `revealed_traitor == None`
2. `private_contract == None` and `private_objective_notes.is_empty()`
3. `is_revealed_traitor == false` on every seat entry
4. `exact_suspicion == None` and `self_role_known == None` for every seat other than `viewer` (only coarse `SuspicionTier` buckets are public)
5. Zero `RedactedAllegianceView::SelfCovertRaccoon` entries in the nested `pvpve_projection`
6. Serialized JSON excludes `secret_contract_id`, `"self_covert_raccoon"`, and the secret betrayal token (which is prohibited from **every** viewer's view even post-reveal).

### 4.3 Mid-Boss Heel-Turn & Emergency Vote Mechanics

- **Monotonic Music Shift:** `CoOpRaid` (`bgm-coop-raid-base`, `4_500 bps`) transitions to `HeelTurnBetrayal` (`aha-heel-turn-betrayal-shift` paired with `aha-trashcan-betrayal-stinger`, `8_200 bps`) when boss HP reaches `<= 55%` of scaled max HP, suspicion reaches `100`, or a majority emergency vote exposes the covert traitor. `enter_final_heist()` then advances to `FinalHeist` (`bgm-final-heist-climax`, `10_000 bps`).
- **Emergency Vote Quorum:** Strict majority of living eligible ballots (`yes_votes >= eligible / 2 + 1`). Self-targets, duplicate ballots, and empty ballots fail closed.
  - **True Reveal (covert traitor):** Seizes up to `TRUE_VOTE_BOUNTY_SEIZE_GOLD` (`25`, capped at traitor balance) directly to caller, triggers Heel-Turn reveal, and applies non-lethal containment damage.
  - **Containment Vote (revealed traitor):** Deals `EMERGENCY_VOTE_CONTAINMENT_DAMAGE` (`10`) and transfers up to half the bounty seize cap directly from traitor to caller.
  - **False Vote-Kick (innocent loyalist):** Transfers `FALSE_VOTE_PENALTY_GOLD` (`15`, capped at available voter balances) from caller/yes-voters directly to the wronged target as restitution and increases `chaos_meter` by `FALSE_ACCUSATION_CHAOS_DELTA` (`10`).

### 4.4 Conservation Equations

Across all raid phases and terminal outcomes, total gold and astral shards remain strictly conserved:

- `distributed_gold + boss_retained_gold == initial_gold_pool`
- `distributed_shards + boss_retained_shards == initial_shards_pool`
- On `CoOpVictory` and `TraitorHeistVictory`, `boss_retained_gold == 0` and `boss_retained_shards == 0`.
- On `DoubleLossBossWipe`, remaining vault, bounty escrow, and shards stay locked in `boss_retained_gold` / `boss_retained_shards` while every seat retains only its post-transfer personal gold.

### 4.5 Deterministic 200-Raid Fairness Soak

`run_fairness_soak(DEFAULT_SOAK_SEED, SOAK_RAID_COUNT)` simulates `200` full 4-seat raids deterministically, producing fixed-point integer metrics (`coop_win_rate_bps`, `traitor_win_rate_bps`, `double_loss_rate_bps`, `average_reveal_turn_x100`), `contracts_triggered`, `heel_turns_emitted`, `votes_called`, and an FNV-1a replay digest. Both `conservation_violations` and `redaction_violations` are strictly asserted equal to `0`.

---

## 5. Showcase API Contracts (`[G49.4]` Wiring)

All three G49 crates expose parallel typed and JSON showcase entrypoints for downstream shell/CLI/report aggregation:

| Crate | Typed Entrypoint | JSON Entrypoint |
| --- | --- | --- |
| `ef-divergent-universe-equations` | `run_divergent_universe_showcase()` | `run_divergent_universe_showcase_json()` |
| `ef-currency-wars-market` | `run_currency_wars_market_showcase()` | `run_currency_wars_market_showcase_json()` |
| `ef-raccoon-betrayal-director` | `run_raccoon_betrayal_director_showcase()` | `run_raccoon_betrayal_director_showcase_json()` |
