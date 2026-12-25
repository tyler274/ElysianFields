# Roguelike Endgame & PvPvE Architecture Specification

Clean-room architecture uniting the six headless crates powering **Elysian Fields** replayable endgame expeditions, Currency Wars economy raids, **The Trashy Raccoon** 1v3 betrayal PvPvE mode, and persistent meta-progression.

All six crates are pure Rust, `#![forbid(unsafe_code)]`, deterministic, `serde`-serializable, and `wasm32-unknown-unknown`-clean with zero rendering, audio-backend, or OS dependencies.

---

## 1. Crate Topology & Responsibilities

| Crate | Layer | Core Responsibility |
| --- | --- | --- |
| `ef-roguelike-core` | Domain Foundation | 3-plane branching DAG map (`PlaneMap`), 10 HSR Paths, Blessings, Dual-Path Equations, Weighted/Negative Curios, Day/Night Golden Blood Boons, Threshold Protocol (`0..=8`), `RunRng` (SplitMix64), solo & 2–4p co-op party state, `RunSaveFile`. |
| `ef-roguelike-run-engine` | Run Orchestrator | Branching Divergent Universe run loop, expedition card drafts/removals, live Curio & Equation resolution hooked into `ef-match-controller` / `ef-mtg-rules`, and seeded Daily run generation. |
| `ef-currency-wars` | Economy & Squad Layer | Gold income, win/loss streaks, capped interest, lockable rotating shop, XP leveling (`3..=10`), `1★→2★→3★` star-merge, bond breakpoints (`2/4/6`), synthesized equipment, and co-op Archenemy raid ledger. |
| `ef-roguelike-pvpve` | Betrayal Rules Kernel | Strict `PureCoOpOnly` fail-closed lobby gate, covert rummaging / loot skimming / negative curio planting, suspicion meter (`UNMASK_SUSPICION_THRESHOLD = 100`), accusation bounty/penalty math, overt betrayal stances, and seat-based fog-of-war redaction. |
| `ef-pvpve-betrayal-engine` | Live PvPvE Coordinator | Authoritative 2–4p Co-Op and Trashy Raccoon 1v3 betrayal raid coordinator uniting `ef-commander-lobby`, `ef-currency-wars`, `ef-mtg-rules`, and `ef-roguelike-pvpve` snapshots. |
| `ef-meta-progression` | Persistent Endgame Profile | Competitive ranked ladder with integer Elo/Glicko-inspired rating updates, demotion shields & Mythic %, Roguelike Ascension (`A0..=A20`), cosmetic shard ledger & `WildcardLedger` rewards, and FNV-1a tamper-evident versioned saves (`v1 -> v2`). |

---

## 2. Unified Run Progression & Trashy Raccoon 1v3 Flip

```mermaid
flowchart LR
    subgraph Run["Run Progression (ef-roguelike-core + ef-roguelike-run-engine)"]
        SEED["Seed / Daily Run\n& Ascension A0..A20"] --> P1["Plane 1 DAG\n(Combat / Elite / Event)"]
        P1 --> B1["Plane 1 Boss"]
        B1 --> P2["Plane 2 DAG\n(Draft / Curios / Shop)"]
        P2 --> B2["Plane 2 Boss"]
        B2 --> P3["Plane 3 DAG\n(Equations / Respite)"]
        P3 --> B3["Plane 3 Apex Boss"]
    end

    subgraph Econ["Currency Wars Layer (ef-currency-wars)"]
        SHOP["Gold, Streaks, Shop\n& XP Leveling"] --> SQUAD["Star-Merge, Bonds\n& Synthesized Gear"]
    end

    subgraph Flip["Trashy Raccoon 1v3 Flip (ef-roguelike-pvpve + ef-pvpve-betrayal-engine)"]
        COOP["2-4p Co-Op Lobby\n(PureCoOpOnly default)"] -->|"Opt-in BetrayalRule"| COVERT["Covert Actions\n(Skim / Rummage / Curse)"]
        COVERT -->|"Suspicion >= 100\nor Overt Betray"| REVEAL["1v3 Flip!\n(Raccoon vs 3 Allies)"]
        REVEAL -->|"Dumpster Extraction"| RWIN["Raccoon Victory"]
        REVEAL -->|"Boss + Raccoon Cleared"| AWIN["Allies Victory"]
    end

    subgraph Meta["Persistent Meta (ef-meta-progression)"]
        LADDER["Ranked Ladder\n& Mythic %"]
        ASC["Ascension Unlock\n(A0..A20)"]
        REWARD["Shards, Cosmetics\n& WildcardLedger"]
        SAVE["SaveEnvelope v2\n(FNV-1a Verified)"]
    end

    SHOP --> P1
    SQUAD --> B1
    SQUAD --> B2
    SQUAD --> B3
    B3 -->|"Run Cleared"| ASC
    RWIN --> REWARD
    AWIN --> REWARD
    B3 --> LADDER
    ASC --> REWARD --> SAVE
    LADDER --> SAVE
```

---

## 3. Run & Economy Integration Contract

1. **Deterministic Seeding:** Every run, Daily challenge, shop roll, and loot table derives from a single serializable seed (`RunRng` / `CurrencyRng`) so replays and reconnect recovery reproduce identical outcomes across desktop and `wasm32-unknown-unknown`.
2. **Ascension Scaling (`A0..=A20`):** Before Plane 1 generation, `ef-meta-progression::AscensionModifiers::for_level(level)` injects cumulative difficulty multipliers:
   - `enemy_hp_pct` (`100%` baseline at `A0`, scaling monotonically past `160%` at `A20`)
   - `elite_frequency_pct` (`100%` baseline, higher Elite density in Planes 1–3)
   - `shop_cost_pct` (`100%` baseline, scaling Transaction outpost and refresh pressure)
   - `curio_curse_risk` (risk percentage unlocked at `A5`, escalating to `40%` at `A20`)
   - `extra_boss_phase` (apex boss extra phase transition unlocked at `A15+`)
3. **Progression Isolation:** Drafted expedition cards, Blessings, Dual-Path Equations, Curios, and synthesized Currency Wars gear stay scoped to the active run. Only permanent rewards (ranked MMR/pips, unlocked Ascension tier, cosmetic shards, and `WildcardLedger` grants) persist into `MetaProfile`.

---

## 4. Trashy Raccoon 1v3 PvPvE Safety & Fog-of-War

- **Fail-Closed Opt-In:** Lobbies default to `BetrayalLobbyRule::PureCoOpOnly`. Covert betrayal actions are rejected at the rules boundary unless every seat opted into betrayal before launch.
- **Hidden State Redaction:** `ef-roguelike-pvpve::redact_pvpve_for_seat` guarantees no ally client receives another seat's hidden allegiance, covert action log, or personal extraction stash prior to unmasking (`UNMASK_SUSPICION_THRESHOLD = 100`) or overt betrayal.
- **False Accusation Balance:** Wrongful accusations pay compensation and inject chaos rather than allowing spam-checking every seat each turn.
- **1v3 End States:** After the flip, the exposed Raccoon fights with a personal HP pool and Dumpster Extraction objective while the remaining three seats contest both the Archenemy boss and the rogue teammate inside the same authoritative `ef-mtg-rules` duel state.

---

## 5. Ranked Ladder & Persistence Guarantees (`ef-meta-progression`)

### 5.1 Integer Elo/Glicko-Inspired Rating Engine
- Pure `i64`/`i32` arithmetic with symmetric piecewise-linear `expected_win_bps(diff)` (`E(d) + E(-d) == 10_000`) ensures zero floating-point drift between native and WebAssembly builds.
- Dynamic K-factor scales from `22` (settled `rd = 50`) to `64` (provisional `rd = 350`).
- Tier progression covers `Bronze`, `Silver`, `Gold`, `Platinum`, `Diamond` (divisions `4 → 1`, `5` pips each), and `Mythic` (`mythic_percent` `1..=100`, plus cohort-relative calculation).
- Tier-floor demotion shields prevent dropping out of `(tier, division 4, 0 pips)` or out of `Mythic` while MMR continues to track true matchmaking strength.

### 5.2 Cosmetics, Wildcards & Save Envelope
- `MetaProfile` owns cosmetic shards, `ef_mtg_deckbuilder::WildcardLedger`, `LadderRating`, `max_ascension`, unlocked `CosmeticItem` entries across all five slots (`CardStyle3d`, `Sleeve`, `Playmat`, `EmotePack`, `AvatarFrame`), and `ActiveLoadout`.
- `unlock_cosmetic` is strictly atomic: unknown IDs, already-unlocked items, and insufficient shard balances fail cleanly with zero state mutation.
- `SaveEnvelope { schema_version, payload_json, digest }` binds both `schema_version` and `payload_json` with a 64-bit FNV-1a digest. `decode_and_verify_meta_save` fails closed on any byte tampering and transparently migrates verified `v1` saves to `v2` via `migrate_v1_to_v2` without losing shards, wildcards, match counts, Ascension unlocks, or legacy cosmetic IDs.
