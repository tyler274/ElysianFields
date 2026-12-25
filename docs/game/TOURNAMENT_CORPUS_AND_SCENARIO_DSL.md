# Tournament Corpus, Declarative Scenario DSL, Bot AI & 14-Format Suite Specification

Authoritative clean-room engineering specification for **Elysian Fields'** declarative card-scenario DSL (`ef-mtg-scenario-dsl`), **40 executable Tournament & Judge Scenarios (`TS-01`–`TS-40`)**, **CR `104.4b` mandatory-loop guard and zone conservation verifier**, **multiplayer threat-assessment Bot AI (`ef-mtg-bot-ai`)**, **14-format multiplayer tournament engine & 280-game validation corpus (`ef-mtg-tournament`)**, **`ef-cli` / `ef-engine-mcp` tools `#30`–`#33` (`33` total)**, and the **`20/20` `ci verify` gate matrix** (`[G18.1]`).

Companion specifications: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md) · [`DIFFERENTIAL_TESTING_FRAMEWORK.md`](./DIFFERENTIAL_TESTING_FRAMEWORK.md) · [`CAMPAIGN_AND_PRODUCTION_OPS.md`](./CAMPAIGN_AND_PRODUCTION_OPS.md) · [`HSR_PLANAR_SETS.md`](./HSR_PLANAR_SETS.md) · [`PREPRODUCTION_ROADMAP.md`](./PREPRODUCTION_ROADMAP.md).

---

## 0. Architectural Scope & Clean-Room Authority

- **Clean-room rules authority.** Every scenario assertion, loop-termination rule, replacement ordering decision, elimination cleanup step, and multiplayer format constraint derives exclusively from the checked-in official **Comprehensive Rules** (`assets/rules/MagicCompRules-20261106.txt`, effective November 6, 2026), indexed offline by `ef-mtg-cr`.
- **Headless pure-Rust boundary.** `ef-mtg-scenario-dsl`, `ef-mtg-bot-ai`, and `ef-mtg-tournament` are pure-Rust crates (`edition = "2024"`, `[lints] workspace = true`) depending only on `serde`, `serde_json`, `thiserror`, and sibling headless domain crates (`ef-mtg-cr`, `ef-mtg-rules`, `ef-mtg-cards`, `ef-mtg-politics`, `ef-mtg-oracle`, `ef-mtg-subgames`, `ef-mtg-corpus`, `ef-hsr-sets`). Zero `bevy_render`, `wgpu`, windowing, audio, or runtime network dependencies are permitted.
- **Crate inventory delta (`[G18.1]`).** Adds **3 headless pure-Rust crates** (`ef-mtg-scenario-dsl`, `ef-mtg-bot-ai`, `ef-mtg-tournament`) on top of the 39-crate baseline documented in [`ARCHITECTURE.md`](./ARCHITECTURE.md) §2.2 and [`CAMPAIGN_AND_PRODUCTION_OPS.md`](./CAMPAIGN_AND_PRODUCTION_OPS.md) §6, bringing the game subsystem to **42 crates** (**35 headless pure-Rust** + **7 ECS presentation/app**).
- **Deterministic digests.** All scenario reports, loop fingerprints, threat rankings, Swiss brackets, and 280-game corpus summaries emit repeatable 64-bit **FNV-1a** digests (offset basis `0xcbf2_9ce4_8422_2325`, prime `0x0000_0100_0000_01b3`), matching `ef-qa-soak` and `ef-mtg-corpus`.
- **CR numbering alignment note.** Citations align verbatim with `MagicCompRules-20261106.txt`. In particular, effects that switch a creature's power and toughness (e.g., *Wandering Fumarole*) apply in **Layer 7d (`CR 613.4d`)**, historically referred to as "Layer 7e" prior to the CR 613.4 renumbering. Both labels are called out explicitly on the relevant scenario entry.

```mermaid
flowchart TB
    subgraph Core["Existing Headless Foundation"]
        CR["ef-mtg-cr\nOfficial CR Index\n(MagicCompRules-20261106.txt)"]
        RULES["ef-mtg-rules\nDeterministic Kernel\n(CR 500-514 / 603 / 613 / 704.5 / 903)"]
        POL["ef-mtg-politics\nGoad, Monarch, Initiative,\nVoting, Deals & Redaction"]
        SUB["ef-mtg-subgames\nCR 730 Subgames, CR 613.8 Deps,\nCR 614/616 DAG & CR 601.2f/734.1"]
        ORACLE["ef-mtg-oracle\n23 Layouts & OracleIr"]
        CORPUS["ef-mtg-corpus\n20 Judge Scenarios &\n120-Game Baseline Corpus"]
        HSR["ef-hsr-sets\nPEN / PE2 / XLU / AMP\n(316 Full-Descriptor Cards)"]
    end

    subgraph G18["Wave G18.1 Pure-Rust Tournament & Verification Crates"]
        DSL["ef-mtg-scenario-dsl\nScenarioBuilder, Loop Guard (CR 104.4b),\nZone Conservation & TS-01..TS-40"]
        BOT["ef-mtg-bot-ai\nPer-Seat Threat Scorer,\n10 Archetypes & Response Policy"]
        TOURN["ef-mtg-tournament\n14 Formats, Bo3 Swiss / OMW%\n& 280-Game Validation Corpus"]
    end

    subgraph Tooling["Unified CLI, MCP & CI Gate Surface"]
        CLI["ef-cli\nOffline CLI & 20/20 CI Gates"]
        MCP["ef-engine-mcp\nStdio JSON-RPC 2.0\n(33 Typed Tools: #1-#33)"]
    end

    CR --> DSL
    RULES --> DSL
    POL --> DSL
    SUB --> DSL
    ORACLE --> DSL
    CORPUS --> DSL
    RULES --> BOT
    POL --> BOT
    HSR --> BOT
    DSL --> TOURN
    BOT --> TOURN
    CORPUS --> TOURN
    POL --> TOURN
    HSR --> TOURN
    DSL --> CLI
    BOT --> CLI
    TOURN --> CLI
    DSL --> MCP
    BOT --> MCP
    TOURN --> MCP
    CLI -. "shared gate contract\n(#18-#20 -> 20/20)" .- MCP
```

---

## 1. Declarative Card-Scenario DSL (`ef-mtg-scenario-dsl`)

`ef-mtg-scenario-dsl` provides a strictly typed, zero-reflection, serde-serializable builder API for expressing complex Magic: The Gathering rules interactions as repeatable offline tests. It extends the 20 baseline Judge Scenarios (`JS-01`–`JS-20`) in [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md) §3.2 with **40 executable Tournament & Judge Scenarios (`TS-01`–`TS-40`)**.

### 1.1 Core Domain Types

| Type | Kind | Contract & Key Variants / Fields |
| --- | --- | --- |
| `ScenarioCategory` | Exhaustive `enum` | `StackPriority`, `LayersAndDeps`, `ReplacementChains`, `LoopsAndDraws`, `CommanderRules`, `MultiplayerElimination` (zero `#[serde(other)]` fallback) |
| `ScenarioBuilder` | Fluent builder `struct` | Configures `id`, `title`, `category`, `cr_citations`, `format`, `seed`, `seats`, zone placements, timestamps, designations (`Monarch`, `Initiative`, `Day`/`Night`), ordered `ScenarioStep` sequence, and final `ScenarioAssertion` list |
| `ScenarioStep` | Exhaustive `enum` | `CastSpell { actor, object, mode, alt_cost, targets }`, `ActivateAbility { actor, source, ability_idx, targets }`, `ActivateManaAbility { actor, source }`, `PassPriority { actor }`, `PassPriorityUntilEmpty`, `AdvanceStep { target_step }`, `DeclareAttackers { actor, assignments }`, `DeclareBlockers { actor, assignments }`, `AssignCombatDamage { attacker, allocations }`, `ChooseReplacementOrder { chooser, ordered_ids }`, `SearchLibrarySelect { actor, chosen_ids }`, `EliminatePlayer { player, reason }`, `SetLoopMaxIterations { limit }`, `InjectCheckpointAndRollback` |
| `ScenarioAssertion` | Exhaustive `enum` | `ZoneContains { zone, card_ids }`, `ObjectStats { object, power, toughness, types, subtypes, abilities }`, `PlayerLife { player, expected }`, `PlayerEliminated { player, expected }`, `CommanderTax { player, commander, expected_casts }`, `CommanderDamage { victim, commander, expected }`, `OutcomeKind(ScenarioOutcome)`, `ReplacementAppliedOnce { effect_ids }`, `RollbackPreserved { revealed_or_drawn_count }`, `ConservationVerified`, `EliminationCleanupClean { departed }`, `ErrorKind(ExpectedError)` |
| `ScenarioOutcome` | Exhaustive `enum` | `Ongoing`, `Winner(PlayerId)`, `MandatoryLoopDraw { cycle_hash, cycle_len, trigger_sig }`, `InterruptibleLoopHalted { interrupt_windows }`, `SubgameError(String)`, `ActionRolledBack { cr_citation }` |
| `ScenarioReport` | Serializable `struct` | `id`, `category`, `passed`, `steps_executed`, `loop_events`, `conservation_ok`, `cr_citations`, `failures`, `report_hash: u64` |

### 1.2 Fluent `ScenarioBuilder` API Example

```rust
use ef_mtg_scenario_dsl::{
    ScenarioBuilder, ScenarioCategory, ScenarioOutcome, ScenarioStep, ZoneRef,
};
use ef_mtg_rules::{PlayerId, Step};

let scenario = ScenarioBuilder::new("TS-22", "Niv-Mizzet + Curiosity mandatory loop draw")
    .category(ScenarioCategory::LoopsAndDraws)
    .cr_citations(["104.4b", "603.3", "121.1"])
    .seed(0x0000_0000_0000_1044)
    .players(2)
    .starting_life(20)
    .empty_library_draw_bypass(false)
    .place_on_battlefield(PlayerId(0), "niv_mizzet_parun", /* timestamp */ 1)
    .attach_aura(PlayerId(0), "curiosity", "niv_mizzet_parun", /* timestamp */ 2)
    .set_library_size(PlayerId(0), 60)
    .set_mandatory_draw_damage_flag(true) // test variant: mandatory "deals 1 damage" + mandatory draw
    .step(ScenarioStep::CastSpell {
        actor: PlayerId(0),
        object: "opt_probe".into(),
        mode: None,
        alt_cost: None,
        targets: vec![],
    })
    .step(ScenarioStep::PassPriorityUntilEmpty)
    .assert_outcome(ScenarioOutcome::MandatoryLoopDraw {
        cycle_len: 2,
        ..Default::default()
    })
    .assert_conservation_verified()
    .build()?;
```

*Determinism guarantee:* `ScenarioBuilder::build()` rejects duplicate scenario IDs, missing CR citations, unknown `PlayerId` references, non-unique object placement across zones, and empty assertion lists before execution begins.

### 1.3 Complete 40 Executable Tournament & Judge Scenarios (`TS-01`–`TS-40`)

Every scenario runs offline as an executable Rust test fixture with zero external dependencies and zero network calls. Category distribution: `StackPriority` (`7`), `LayersAndDeps` (`7`), `ReplacementChains` (`7`), `LoopsAndDraws` (`6`), `CommanderRules` (`7`), `MultiplayerElimination` (`6`) — **`40` total**.

#### Category A — `StackPriority` (`TS-01`–`TS-07`)

| ID | Scenario | CR Citation | Key Setup & Action | Expected Assertion |
| --- | --- | --- | --- | --- |
| `TS-01` | *Gifts Ungiven* fail-to-find (2 of 4) | `CR 701.23b` | Cast *Gifts Ungiven* with 4+ distinct legal cards in library; select only `2` cards | Legal search; opponent puts both chosen cards into graveyard, `0` into hand; library shuffled |
| `TS-02` | *Gifts Ungiven* fail-to-find (0 cards) | `CR 701.23b` | Cast *Gifts Ungiven*; player intentionally chooses `0` cards from non-empty library | Legal search; `0` cards moved; library shuffled; `0` graveyard triggers |
| `TS-03` | *Selvala, Explorer Returned* + *Panglacial Wurm* irreversible rollback | `CR 734.1`, `CR 605.3a`, `CR 601.2h` | Begin casting *Panglacial Wurm* from library; activate *Selvala* as mana ability; Parley reveals/draws cards but yields insufficient mana | Spell returns to exact library position; cast aborted with `0` cast triggers; Parley reveals/draws are **not** reversed |
| `TS-04` | Split-second lock vs. special action / mana ability | `CR 702.61a`, `CR 116.2b`, `CR 605.3b` | *Krosan Grip* on stack; opponent attempts instant spell, activated non-mana ability, morph turn-up, and land tap | Spell & activated ability rejected; morph turn-up and land mana ability succeed without touching stack |
| `TS-05` | APNAP simultaneous triggered abilities ordering | `CR 603.3b` | Active player and non-active player each trigger mandatory ETB abilities on same event | Active player's trigger placed below non-active player's; non-active player's trigger resolves **first** |
| `TS-06` | *Spellskite* illegal redirection target retention | `CR 115.7a`, `CR 608.2b` | Activate *Spellskite* targeting an Aura spell whose enchant clause forbids creatures/artifacts | Ability resolves legally, fails to change target, Aura remains aimed at original target |
| `TS-07` | Deathtouch + Trample lethal assignment (`1` damage) | `CR 704.5h`, `CR 702.2c`, `CR 702.19b` | `5/5` attacker with *Deathtouch* + *Trample* blocked by `0/8` creature | Assigns `1` lethal damage to blocker and `4` trample damage to defending player; blocker destroyed by SBA `704.5h` |

#### Category B — `LayersAndDeps` (`TS-08`–`TS-14`)

| ID | Scenario | CR Citation | Key Setup & Action | Expected Assertion |
| --- | --- | --- | --- | --- |
| `TS-08` | *Humility* + *Opalescence* (*Opalescence* earlier, *Humility* later) | `CR 613.8b`, `CR 613.4b`, `CR 613.1f` | *Opalescence* timestamp `1`, *Humility* timestamp `2`; evaluate *Humility* and another enchantment | *Humility* is a `1/1` creature with zero abilities; other non-Aura enchantments are `1/1` creatures with zero abilities |
| `TS-09` | *Humility* + *Opalescence* (*Humility* earlier, *Opalescence* later) | `CR 613.8b`, `CR 613.4b`, `CR 613.1f` | *Humility* timestamp `1`, *Opalescence* timestamp `2`; evaluate *Humility* | *Humility* is a `4/4` creature (MV `4`) with zero abilities; dependency breaks cleanly by Layer 7b timestamp |
| `TS-10` | *Wandering Fumarole* Layer 7d (`legacy 7e`) swap-last | `CR 613.4c`, `CR 613.4d` | Animate *Wandering Fumarole* as `1/4`, grant `+2/+0` in Layer 7c, then resolve P/T swap | Layer 7c yields `3/4`; Layer 7d (**legacy Layer 7e** swap-last) yields **`4/3`** regardless of `+2/+0` timestamp |
| `TS-11` | *Wandering Fumarole* double-swap + post-swap anthem | `CR 613.4c`, `CR 613.4d` | Resolve swap, then another swap, then cast `+0/+3` anthem | Two swaps cancel to identity (`1/4` + `0/+3` = `1/7`), then single swap on `1/7` yields `7/1` |
| `TS-12` | *Blood Moon* + *Urborg* + *Dryad of the Ilysian Grove* | `CR 613.8a`–`c` | Nonbasic land under *Blood Moon* (ts `1`), *Urborg* (ts `2`), *Dryad* (ts `3`) | *Dryad* is a creature so unaffected by *Blood Moon*; nonbasic land becomes Mountain (from *Blood Moon*) **and** gains all basic types (from *Dryad*) |
| `TS-13` | *Dress Down* + *Magus of the Moon* (Layer 4 vs Layer 6) | `CR 613.1d`, `CR 613.1f` | *Dress Down* removes abilities in Layer 6; *Magus of the Moon* applies in Layer 4 | Because Layer 4 executes **before** Layer 6, nonbasic lands remain Mountains even though *Magus* has no abilities in Layer 6 |
| `TS-14` | Layer 1 copy of animated creature land + counters | `CR 707.2`, `CR 613.1a` | Clone an animated `1/4` *Wandering Fumarole* carrying two `+1/+1` counters | Copy enters as an un-animated land with `0` counters (Layer 1 excludes Layer 4/7 animation and counters) |

#### Category C — `ReplacementChains` (`TS-15`–`TS-21`)

| ID | Scenario | CR Citation | Key Setup & Action | Expected Assertion |
| --- | --- | --- | --- | --- |
| `TS-15` | *Alms Collector* + *Smothering Tithe* (multi-draw) | `CR 614.5`, `CR 616.1e`, `CR 121.2` | Opponent would draw `2` cards while player controls *Alms Collector* and *Smothering Tithe* | *Alms Collector* replaces 2-draw with `1` draw for each player; *Smothering Tithe* triggers **once** (only 1 card actually drawn by opponent) |
| `TS-16` | *Alms Collector* + *Wheel* effect (3 opponents) | `CR 614.5`, `CR 121.2` | Cast *Windfall* forcing opponents to draw `4` cards each; *Alms Collector* active | Each opponent draws `1` instead of `4`; *Alms Collector* controller draws `1` per affected opponent (single card-draw events checked once each) |
| `TS-17` | *Dauthi Voidwalker* + *Leyline of the Void* (opponent card) | `CR 616.1e`, `CR 614.5` | Opponent's creature dies while controller has both *Dauthi Voidwalker* and *Leyline of the Void* | Affected card's controller chooses order: *Dauthi* first exiles **with void counter** (`Leyline` inapplicable); *Leyline* first exiles **without void counter** |
| `TS-18` | *Rest in Peace* + *Dauthi Voidwalker* (void-counter timing) | `CR 616.1e` | Both active; affected player chooses *Rest in Peace* before *Dauthi* | Card exiled by *Rest in Peace* with **zero** void counters; *Dauthi* cannot cast it later |
| `TS-19` | *Doubling Season* + *Vorinclex, Monstrous Raider* + planeswalker ETB | `CR 616.1e`, `CR 614.5` | Opponent's planeswalker enters with `4` loyalty; both players have active modifiers | Affected player applies *Vorinclex* (`floor(4 / 2) = 2`), then if self controls *Doubling Season* applies `2 * 2 = 4`; each replacement ID fires once |
| `TS-20` | *Replacement* vs. *Prevention* (non-preventable damage) | `CR 615.12`, `CR 614.1` | Cast "damage can't be prevented this turn"; swing with *Questing Beast* into *Protection from Green* | Damage is dealt normally (`CR 615.12` overrides prevention shield); non-damage protection effects (blocking/targeting) remain active |
| `TS-21` | *Parallel Lives* + *Anointed Procession* + *Academy Manufactor* | `CR 616.1e`, `CR 614.5` | Create `1` Treasure token; test both DAG application orders | *Manufactor* first -> `1` each -> `4` Clue, `4` Food, `4` Treasure; multiplier first -> `4` Treasures -> `4` each (commutative here, all 3 IDs visited once) |

#### Category D — `LoopsAndDraws` (`TS-22`–`TS-27`)

| ID | Scenario | CR Citation | Key Setup & Action | Expected Assertion |
| --- | --- | --- | --- | --- |
| `TS-22` | *Niv-Mizzet* + *Curiosity* mandatory variant (no outs) | `CR 104.4b` | Mandatory draw-triggers-damage + mandatory damage-triggers-draw; neither player has legal instant response | Loop guard detects repeated `(phase_tag, stack_hash, zone_hash, trigger_signature)` -> **`MandatoryLoopDraw`** cleanly |
| `TS-23` | *Niv-Mizzet* + *Curiosity* optional / priority interrupt | `CR 104.4b`, `CR 117.3` | Standard *Curiosity* ("you **may** draw a card") and opponent holding *Removal* spell | Loop guard classifies as **`InterruptibleLoopHalted`** (never a false CR `104.4b` draw); player may decline draw or opponent may cast removal |
| `TS-24` | *Marauding Raptor* + *Polyraptor* (no sacrifice outlet) | `CR 104.4b` | Both mandatory ETB triggers fire on loop with zero legal stops | Cycle fingerprinted deterministically -> **`MandatoryLoopDraw`** before hitting CPU/stack overflow |
| `TS-25` | *Worldgorger Dragon* + *Animate Dead* (no alternate target) | `CR 104.4b` | Only creature in all graveyards is *Worldgorger Dragon*; mandatory exile/return cycle | Cycle hash matches after `2` iterations -> **`MandatoryLoopDraw`**; all non-token `ObjectId`s conserved |
| `TS-26` | *Life and Limb* + *Sporemound* (mandatory Saproling loop) | `CR 104.4b`, `CR 613.1d` | Land-Saproling enters, triggers mandatory token creation -> enters as Forest Saproling -> triggers again | Detected by `(phase_tag, stack_hash, zone_hash, trigger_signature)` (normalized token cardinality class) -> **`MandatoryLoopDraw`** |
| `TS-27` | *Twinflame* / *Dualcaster Mage* optional copy cap | `CR 104.4b`, `CR 733` | Optional target choice loop with legal stop target on battlefield | Never triggers draw; halts cleanly at `SetLoopMaxIterations` returning `InterruptibleLoopHalted` |

#### Category E — `CommanderRules` (`TS-28`–`TS-34`)

| ID | Scenario | CR Citation | Key Setup & Action | Expected Assertion |
| --- | --- | --- | --- | --- |
| `TS-28` | Partner commanders independent tax tracking | `CR 702.124a`, `CR 903.8` | Cast Partner A twice (`+4` tax) and Partner B zero times; cast Partner B from command zone | Partner B pays **`{0}` tax**, Partner A's next cast pays **`{4}` tax** (per-commander counters isolated) |
| `TS-29` | Choose a Background independent tax & identity | `CR 702.124a`, `CR 903.4`, `CR 903.8` | Commander + Background enchantment; cast Background once, return both to command zone | Combined color identity equals union; commander pays `{2}` only for its own prior casts; Background pays `{2}` independently |
| `TS-30` | Partner independent 21-commander-damage threshold | `CR 903.10a`, `CR 702.124a` | Partner A deals `15` combat damage; Partner B deals `14` combat damage (`29` combined) to Seat 1 | Seat 1 **survives** (`15 < 21` and `14 < 21`); next `6` from Partner A triggers SBA `903.10a` lethal loss |
| `TS-31` | Commander stolen + *Control Magic* 21-damage kill | `CR 903.10a` | Seat 1 steals Seat 0's commander and hits Seat 0 for `21` combat damage | Seat 0 **loses** to their own commander's combat damage (`CR 903.10a` tracks per commander object, not controller) |
| `TS-32` | Commander dies under *Rest in Peace* -> command zone SBA | `CR 903.9a` | Commander sent to graveyard while *Rest in Peace* is active | Exiled by *Rest in Peace* first; immediately after, `CR 903.9a` SBA lets owner move commander to command zone (`0` "dies" triggers) |
| `TS-33` | Commander bounced to hand / tucked to library | `CR 903.9b` | Opponent casts *Chaos Warp* targeting commander | Owner uses `CR 903.9b` replacement directly to command zone without shuffling commander into library |
| `TS-34` | *Oathbreaker* Signature Spell gating + `+2` tax | Format rule, `CR 903.8` | Signature Spell attempted without planeswalker on battlefield, then with planeswalker on battlefield twice | First attempt rejected; subsequent casts pay base cost + `{0}`, then `+ {2}`; tax does not share with planeswalker |

#### Category F — `MultiplayerElimination` (`TS-35`–`TS-40`)

| ID | Scenario | CR Citation | Key Setup & Action | Expected Assertion |
| --- | --- | --- | --- | --- |
| `TS-35` | CR `800.4a` full mid-game elimination cleanup | `CR 800.4a` | Seat 1 owns permanents, controls stolen creature from Seat 2, has spell + copy on stack, and holds priority when eliminated | Seat 1's owned objects leave game; control of Seat 2's creature reverts; stack copy ceases to exist; priority passes to Seat 2 |
| `TS-36` | CR `800.4a` reanimated / *Bribery* creature exiled | `CR 800.4a` | Seat 1 puts Seat 2's card onto battlefield under Seat 1's control (*Bribery*), then Seat 2 leaves the game | Card owned by Seat 2 leaves the game immediately; Seat 1 keeps zero phantom `ObjectId`s; conservation passes |
| `TS-37` | CR `800.4c` stolen-then-departed default controller exile | `CR 800.4c` | Seat 0 owns creature; Seat 1 gains default control (*Reanimate* from Seat 0); Seat 2 gains temporary control (*Threaten*); Seat 1 leaves, then turn ends | While *Threaten* lasts, Seat 2 keeps it; when *Threaten* ends, Seat 1 (default controller) is gone -> creature is **exiled** by `800.4c` |
| `TS-38` | Eliminated *Monarch* / *Initiative* crown handoff | `CR 726.4`, `CR 727.4` | Seat 2 holds both *Monarch* and *Initiative*; Seat 0 is active player; Seat 2 loses mid-combat | Active player (Seat 0) immediately becomes *Monarch* and takes *Initiative*; if Seat 0 is the one leaving, Seat 1 inherits |
| `TS-39` | CR `800.4b` blocked token creation for eliminated seat | `CR 800.4b` | Resolving spell instructs an already-eliminated player to create a token and gain control of a permanent | Zero tokens created; control-change does nothing; target permanent stays in current zone |
| `TS-40` | *Goad* obligation release on player elimination | `CR 701.15`, `CR 800.4a` | Seat 0's creature is goaded by Seat 2; Seat 2 is eliminated before combat | Goad restriction owned by Seat 2 ceases; Seat 0 may freely attack remaining seats or hold back |

---

## 2. Mandatory-Loop & Zone Conservation Verifier

### 2.1 CR `104.4b` Cycle Fingerprinting & Draw Guard

```mermaid
flowchart LR
    STEP["Resolve Step / Trigger\n(ef-mtg-rules)"] --> FP["Compute CycleFingerprint\nFNV-1a(phase_tag, stack_hash,\nzone_hash, trigger_signature)"]
    FP --> SEEN{"Fingerprint already\nin history ring?"}
    SEEN -- "No" --> REC["Record fingerprint &\ncheck max_iterations"]
    SEEN -- "Yes" --> OPT{"Any player has legal\noptional choice or\nnon-pass priority action?"}
    OPT -- "No (all mandatory,\nzero interrupts)" --> DRAW["Halt: MandatoryLoopDraw\n(CR 104.4b — exact cycle_hash\n& cycle_len emitted)"]
    OPT -- "Yes (optional trigger\nor instant response)" --> INT["Halt: InterruptibleLoopHalted\n(offer interrupt window;\nNEVER declare false draw)"]
    REC -- "< limit" --> STEP
    REC -- ">= limit" --> INT
```

Every `LoopGuard` check computes a deterministic 4-tuple **`CycleFingerprint`**:

```rust
pub struct CycleFingerprint {
    pub phase_tag: u8,         // CR 500-514 Phase/Step discriminant
    pub stack_hash: u64,       // FNV-1a over ordered LIFO stack item signatures (card_def, modes, targets)
    pub zone_hash: u64,        // FNV-1a over sorted per-zone object multisets & life/counter deltas
    pub trigger_signature: u64 // FNV-1a over pending/resolved CR 603 trigger source + ability IDs
}
```

- **Handling monotonically growing token loops (*Life and Limb* + *Sporemound*, `TS-26`):** `zone_hash` normalizes identical newly-created token clones by `(def_id, controller, tapped, counters)` multiplicity sign (`>= 1` vs `== 0`) in a secondary `normalized_zone_hash` strictly for mandatory-loop detection when no player holds a legal stop, guaranteeing termination even when token count grows `+1` per cycle.
- **Zero false draws:** Before emitting `ScenarioOutcome::MandatoryLoopDraw`, the guard queries legal optional choices (e.g., `"you may draw"`, alternate targets) and non-pass priority actions across **all** surviving seats. If **any** seat can legally alter the cycle, the loop is classified as `InterruptibleLoopHalted` per `CR 104.4b` ("Loops that contain an optional action don't result in a draw").

### 2.2 Single-Zone `ObjectId` Conservation Verifier

`verify_zone_conservation(state: &GameState, frames: &[SubgameFrame]) -> Result<(), Vec<ConservationViolation>>` enforces four hard invariants after every step and at scenario exit:

1. **Uniqueness (single-zone rule):** Every live non-token card `ObjectId` appears in **exactly one** `ZoneKind` (`Library`, `Hand`, `Battlefield`, `Graveyard`, `Stack`, `Exile`, `Command`) across all active players and subgame frames.
2. **Closed multiset:** The union of card `ObjectId`s across all live zones **plus** the explicit `left_game_registry` (populated only by `CR 800.4a` player elimination) equals the exact initial deck multiset.
3. **Token lifetime (`CR 704.5d` / `CR 702.26d`):** Non-phased-out tokens never persist outside `Battlefield`; phased-out tokens retain their `ObjectId` inside `Battlefield` with `PhaseStatus::PhasedOut`.
4. **No dangling attachments / targets:** No living Aura/Equipment `attached_to` or active stack target references an eliminated player's vanished `ObjectId` outside legal fizzle resolution (`CR 608.2b`).

### 2.3 CR `800.4a`–`c` Elimination Cleanup Verifier

When a seat leaves the game (life `<= 0`, `>= 10` poison / `15` in 2HG, `>= 21` commander damage, empty-library draw, or concession), `verify_elimination_cleanup(before, after, departed_player)` checks:

- All objects **owned** by `departed_player` moved into `left_game_registry` (`0` remain in any live zone).
- All continuous control-changing effects granting `departed_player` control of another player's object have terminated.
- Non-card stack objects controlled by `departed_player` (copies/triggered/activated abilities) ceased to exist.
- Remaining objects still controlled by `departed_player` (e.g., *Bribery*-style battlefield arrivals) were **exiled** immediately.
- If `departed_player` held priority, priority passed cleanly to the next surviving player in turn order.
- If `departed_player` held `Monarch` (`CR 726.4`) or `Initiative` (`CR 727.4`), the designation transferred immediately to the active player (or next surviving seat if active player departed).
- Default-controller departure flags were registered so future expiration of temporary control effects triggers **`CR 800.4c`** exile cleanly.

### 2.4 Formal Verification Touchpoints

| Tool | Pure-Rust Target | Proven Invariant |
| --- | --- | --- |
| **`Kani`** | `CycleFingerprint` FNV-1a mixer, `Swiss` basis-point `OMW%` integer math, threat score saturating arithmetic | Zero overflow, zero panic, `OMW%` clamped `[3300, 10000]` bps (`0.33`–`1.00`) |
| **`Verus`** | `verify_zone_conservation` transition lemma, `LoopGuard` ring-buffer bound | Inductive single-zone `ObjectId` uniqueness across zone moves & `CR 800.4a` elimination |
| **`Miri`** | `ef-mtg-scenario-dsl`, `ef-mtg-bot-ai`, `ef-mtg-tournament` serde snapshot round-trips | Zero UB, strict provenance, zero leaked allocations across 280-game corpus |

---

## 3. Multiplayer Threat-Assessment Bot AI (`ef-mtg-bot-ai`)

`ef-mtg-bot-ai` replaces simplistic "attack highest life" heuristics with a deterministic, explainable, seat-aware threat evaluator used across Commander pods, cEDH stress runs, HSR planar drafts, and all 14 tournament formats.

### 3.1 Deterministic Per-Seat Threat Scoring

For each legal opponent `target` (respecting `RangeOfInfluence` per `CR 801` and team alliances in `2HG`/`Emperor`/`Archenemy`), `evaluate_seat_threat(state, observer, target, profile)` computes a saturating integer `ThreatScore` (`i32`, clamped `[0, 10_000]`):

```text
raw_threat =
    w_life      * life_factor(target.life, format.starting_life)
  + w_cmd_dmg   * commander_damage_proximity(observer, target)   // spikes sharply >= 14 / 21
  + w_board     * board_power_and_evasion(target)
  + w_mana      * open_mana_interaction_score(target)
  + w_combo     * combo_readiness_score(target)                  // tutors, graveyard mass, partial loop pieces
  + w_crowns    * (monarch_bonus(target) + initiative_bonus(target))
  + w_goad      * goad_obligation_modifier(observer, target)
```

| Signal Factor | Inputs Inspected | Strategic Behavior |
| --- | --- | --- |
| **Life Total** | Current life vs. starting life (`20` / `30` / `40`) & poison counters | Pressures healthy leaders; finishes vulnerable threats only when lethal (`+bonus`) |
| **Commander Damage** | Incoming damage per commander toward `21` (`CR 903.10a`) | Elevates Voltron commanders approaching `>= 14` lethal threshold |
| **Board Power** | Total attacking power, flying/unblockable evasion, haste threats, tokens | Prioritizes clearing or racing dominant battlefield engines |
| **Open Mana** | Untapped lands/rocks + color coverage | Discounts reckless swings into open interaction; values bait spells in cEDH |
| **Combo Readiness** | Cards in hand, graveyard density, tutor casts, active lock/engine pieces | Targets turbo combo and storm seats *before* their life total drops |
| **Monarch / Initiative** | Active `CR 726` / `CR 727` designations | Applies capture bonus to steal card draw / Undercity venture tempo |
| **Goad Obligations** | Active `CR 701.15` goad tags from `ef-mtg-politics` | Hard-filters illegal attack targets first; steers forced combat to highest valid threat |

*Deterministic tie-breaking:* `(threat_score DESC, seat_ring_distance ASC, player_id ASC)`. Zero RNG drift; every ranking includes a machine-readable `ThreatBreakdown` explaining all 7 weighted terms.

### 3.2 Ten Archetype Profiles (`BotArchetype`)

| # | `BotArchetype` Variant | Primary Plan | Dominant Threat Weights | Instant-Speed Hold Posture |
| --- | --- | --- | --- | --- |
| 1 | `CedhTurboAdNaus` | Fast mana + burst card draw win | `combo`, `open_mana` | High hold on stack war / counter protection |
| 2 | `CedhRuleOfLawStax` | Tax pieces + spell-per-turn lock | `combo`, `board`, `open_mana` | Saves removal strictly for combo outlets |
| 3 | `CedhMidrangeValue` | Incremental engines + interaction | `combo`, `crowns`, `open_mana` | Balanced end-step value & stack discipline |
| 4 | `VoltronCommanderDamage` | Single lethal commander (`21` dmg) | `cmd_dmg`, `life`, `board` | Protects commander from edict/spot removal |
| 5 | `AristocratsTokens` | Wide tokens + drain/sacrifice loops | `board`, `life`, `crowns` | Sacrifices chump blockers in response to damage |
| 6 | `SpellslingerStorm` | High spell velocity + ritual bursts | `open_mana`, `combo`, `life` | Maximizes opponent end-step cantrips |
| 7 | `GraveyardReanimator` | Self-mill + cheat high-MV threats | `combo`, `board`, `life` | Holds instant reanimation vs. grave hate |
| 8 | `GroupHugPolitics` | Symmetrical ramp/draw + kingmaking | `crowns`, `goad`, `life` | Avoids early aggression; punishes runaway leader |
| 9 | `HsrPenaconyAlliedDraft` | Allied-pair Commander + Harmony synergies (`ef-hsr-sets`) | `crowns`, `board`, `cmd_dmg` | Aligns combat around Weakness Break windows |
| 10 | `HsrPlanarBossSaga` | Escalating Boss Phase Sagas & Ultimate Energy | `board`, `life`, `cmd_dmg` | Telegraphs phase transitions; sweeps wide boards |

### 3.3 Combat, Blocker & Instant-Speed Response Policy

1. **Attack declaration:** Filters legal opponents through `Goad` mandates (`CR 701.15`) and `RangeOfInfluence` (`CR 801`). Allocates lethal-on-board packs against the top-ranked seat, or sends evasive `1+` power creatures to steal `Monarch`/`Initiative` when capture value exceeds marginal damage.
2. **Blocker assignment:** Evaluates candidate blocks strictly using deterministic profit scoring:
   - Priority 1: Prevent lethal life loss or `21`-commander-damage loss (`CR 903.10a`).
   - Priority 2: Value trade (`blocker_value < attacker_value`), accounting for *Deathtouch* (`CR 702.2c`) and *First Strike*.
   - Priority 3: Avoid chump-blocking trample+deathtouch attackers (`CR 702.19b` leaks `power - 1`).
3. **Instant-speed response windows:** Categorizes every priority window into `ComboInterrupt`, `LethalPrevention`, `LoopBreak`, `StackThreat`, `EndStepValue`, or `Pass`. Bots never waste countermagic on low-impact spells when a higher-threat seat holds open mana or combo readiness above threshold.

---

## 4. 14-Format Multiplayer & Tournament Corpus (`ef-mtg-tournament`)

### 4.1 Complete 14-Format Specification Matrix

| # | Format Slug | `TournamentFormat` Enum | CR Authority | Seats / Teams | Deck Size / Rule | Starting Life | Special Rules & Win Condition |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | `2p` | `Constructed2P` | `CR 100`–`104` | `2` individuals | `60` min (4-of) | `20` | Standard Bo3 duel; `10` poison lethal |
| 2 | `3p` | `FreeForAll3P` | `CR 806` | `3` individuals | `60` min (4-of) | `20` | Free-for-all last player standing |
| 3 | `4p` | `FreeForAll4P` | `CR 806`, `CR 903` | `4` individuals | `100` singleton | `40` | Commander tax, `21` cmd dmg, politics |
| 4 | `5p-Star` | `Star5P` | `CR 808` (variant) | `5` ring seats | `60` or `100` | `20` / `40` | Win when both **opposite** (enemy) seats are eliminated |
| 5 | `6p-Emperor` | `Emperor6P` | `CR 809`, `CR 801` | `2` teams of `3` | `60` min | `20` | `R=1` Generals, `R=2` Emperors, `CR 804` Deploy |
| 6 | `6p-GrandMelee` | `GrandMelee6P` | `CR 807`, `CR 801` | `6` ring seats | `60` min | `20` | `R=1` limited range; simultaneous turn markers |
| 7 | `cEDH` | `CompetitiveEdh` | `CR 806`, `CR 903` | `4` individuals | `100` singleton | `40` | Competitive archetype pool (`#1`–`#3`), zero soft-play |
| 8 | `PauperEDH` | `PauperEdh` | `CR 903` variant | `4` individuals | `100` (uncommon cmdr, commons) | `30` | `16` commander damage lethal; commons-only 99 |
| 9 | `DuelCommander` | `DuelCommander` | `CR 903` 1v1 variant | `2` individuals | `100` singleton | `20` | Strict 1v1 Commander life total & banlist flag |
| 10 | `Brawl` | `Brawl` | `CR 903` variant | `2`–`4` individuals | `60` singleton | `25` (`1v1`) / `30` (`MP`) | Creature or Planeswalker commander; no `21` cmd dmg |
| 11 | `2HG` | `TwoHeadedGiant` | `CR 810` | `2` teams of `2` | `60` min | `30` (shared) | Shared turn steps, `15` shared poison (`CR 810.8d`) |
| 12 | `Archenemy` | `Archenemy` | `CR 904` | `1` vs `3` allies | `60` + `20` Schemes | `40` / `20` | Scheme deck in command zone; team turn for allies |
| 13 | `Planechase` | `Planechase` | `CR 901` | `4` individuals | `60`/`100` + Planar deck | `20` / `40` | Escalating planar die `{0}`, `{1}`, `{2}` reset per turn |
| 14 | `Oathbreaker` | `Oathbreaker` | Casual multiplayer | `4` individuals | `60` singleton | `20` | Planeswalker commander + gated Signature Spell (`+2` tax) |

### 4.2 Bo3 Swiss Pairing & Fixed-Point `OMW%` Tiebreakers

`run_swiss_tournament(cfg: &SwissTournamentConfig)` executes deterministic Best-of-Three (Bo3) Swiss brackets with zero floating-point variance:

1. **Pairing algorithm:**
   - Round 1 pairs participants shuffled via derived SplitMix64 seed.
   - Rounds `2..=R` sort players by `(match_points DESC, omw_bps DESC, gw_bps DESC, ogw_bps DESC, player_id ASC)`, pair greedily within point brackets avoiding prior rematches, and backtrack deterministically if a bracket leaves an unavoidable rematch.
   - Odd entrant counts assign a `Bye` (`3` match points, `2-0` game win) to the lowest-ranked player without a prior bye.
2. **Match points:** `Win = 3`, `Draw = 1`, `Loss = 0` (CR `104.4b` mandatory loop draws contribute cleanly to game draws without advancing match score incorrectly).
3. **Integer basis-point tiebreakers (`[3300, 10_000]` bps = `0.33`–`1.00`):**
   - **`MW%` (Match Win %):** `clamp(match_points * 10_000 / (3 * matches_played), 3_300, 10_000)` (`Bye` excluded from opponents' `OMW%` denominator).
   - **`OMW%` (Opponent Match Win %):** integer mean of floored `MW%` across all real opponents played.
   - **`GW%` (Game Win %):** `clamp(game_points * 10_000 / (3 * games_played), 3_300, 10_000)`.
   - **`OGW%` (Opponent Game Win %):** integer mean of floored `GW%` across all real opponents played.

### 4.3 Deterministic 280-Game Validation Corpus

The validation corpus executes **`14` formats × `20` games = `280` deterministic offline games** under a fixed SplitMix64 seed root (`DEFAULT_TOURNAMENT_CORPUS_SEED`):

| Slice | Games | Archetype Mix | Hard Invariants Asserted Every Game |
| --- | --- | --- | --- |
| All 14 `TournamentFormat` variants (`20` games each) | **`280`** | Balanced rotation across all `10` `BotArchetype` profiles (cEDH uses `#1`–`#3`; Penacony/Boss drafts exercise `#9`–`#10`) | Zero panics, single-zone `ObjectId` conservation, CR `800.4a`–`c` elimination cleanup, CR `104.4b` clean loop draw detection, bounded turn limit, pinned 16-hex FNV-1a **`tournament_corpus_hash`** |

*Digest stability:* Every game sorted by `(format_index, game_index)` feeds `(format_tag, game_index, derived_seed, turn_count, winner_mask, draw_reason, final_life_totals, eliminations_cleaned, conservation_violations)` into 64-bit FNV-1a. Any unintended AI drift, rules bug, or conservation leak flips `tournament_corpus_hash` immediately.

---

## 5. 33-Tool CLI/MCP Contract (`#30`–`#33`) & `20/20` CI Gates (`#18`–`#20`)

Wave `[G18.1]` appends **4 new typed tools (`#30`–`#33`)** to the `29`-tool surface documented in [`CAMPAIGN_AND_PRODUCTION_OPS.md`](./CAMPAIGN_AND_PRODUCTION_OPS.md) §6, and appends **3 new fail-closed CI gates (`#18`–`#20`)** to expand `ef-cli ci verify --json` and MCP tool `#8 verify_ci_gate` from **`17/17` → `20/20`**.

### 5.1 Prior Tool Ranges Reference (`#1`–`#29`)

| Range | Domain | Companion Specification |
| --- | --- | --- |
| `#1`–`#8` | CR lookup, state inspection/stepping, layers, subgames, 120-game corpus, perf, CI gate | [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md) |
| `#9`–`#12` | Asset pipeline validation, Scene Studio inspection/edits, ScriptGraph | [`ASSET_TOOLING_AND_BEVY_STUDIO.md`](./ASSET_TOOLING_AND_BEVY_STUDIO.md) |
| `#13`–`#14` | `inspect_hsr_set`, `generate_card_assets` (`PEN` 246-card baseline) | [`CARD_ASSET_PRODUCTION.md`](./CARD_ASSET_PRODUCTION.md) |
| `#15`–`#17` | `import_mtg_set`, `plan_swarm_rule_worklist`, `audit_lfs_assets` | [`MTG_IMPORTER_AND_LFS_ASSETS.md`](./MTG_IMPORTER_AND_LFS_ASSETS.md) |
| `#18`–`#20` | `select_render_tier`, `retarget_humanoid_clip`, `apply_gizmo_edit` | [`ARCHITECTURE.md`](./ARCHITECTURE.md) |
| `#21`–`#24` | `run_render_diff_suite`, `run_gameplay_diff_suite`, `run_gui_diff_suite`, `compare_render_frames` | [`DIFFERENTIAL_TESTING_FRAMEWORK.md`](./DIFFERENTIAL_TESTING_FRAMEWORK.md) |
| `#25`–`#29` | `inspect_campaign_state`, `bake_production_assets`, `run_bulk_mtg_campaign`, `plan_lfs_publish`, `ratchet_gpu_goldens` | [`CAMPAIGN_AND_PRODUCTION_OPS.md`](./CAMPAIGN_AND_PRODUCTION_OPS.md) |

### 5.2 New Typed Tools (`#30`–`#33`) & JSON-RPC 2.0 Schemas

| # | MCP Tool Name | Primary Crate | `ef-cli` Subcommand | Path-Safety / Guard |
| --- | --- | --- | --- | --- |
| **30** | **`run_tournament_scenarios`** | `ef-mtg-scenario-dsl` | `ef-cli tourney scenarios [--category <cat>] [--id <TS-XX>] [--json]` | Rejects unknown category/ID; enforces CR `104.4b` loop guard & conservation check |
| **31** | **`run_multiplayer_corpus`** | `ef-mtg-tournament` | `ef-cli tourney corpus [--games-per-format <n>] [--format <slug>] [--seed <u64>] [--json]` | Rejects zero/excessive game counts; verifies pinned `tournament_corpus_hash` |
| **32** | **`evaluate_table_threats`** | `ef-mtg-bot-ai` | `ef-cli tourney threats --snapshot <path> --observer <seat> --archetype <name> [--json]` | Rejects path traversal (`..`, leading `/`, `\`); validates seat & archetype enum |
| **33** | **`run_swiss_tournament`** | `ef-mtg-tournament` | `ef-cli tourney swiss --format <slug> --players <n> --rounds <r> [--seed <u64>] [--json]` | Rejects `< 2` players or `0` rounds; enforces fixed-point `OMW%` `[3300, 10000]` bps |

```json
// 30. run_tournament_scenarios
// input:
{
  "category": null,
  "scenario_id": null,
  "strict_conservation": true
}
// output:
{
  "passed": true,
  "scenarios_run": 40,
  "scenarios_passed": 40,
  "mandatory_loop_draws_verified": 4,
  "interruptible_loops_verified": 2,
  "conservation_violations": 0,
  "failed_ids": [],
  "suite_hash": "a1b2c3d4e5f67890"
}

// 31. run_multiplayer_corpus
// input:
{
  "games_per_format": 20,
  "formats": "all_14",
  "seed": 28014,
  "expected_hash": "0123456789abcdef"
}
// output:
{
  "passed": true,
  "formats_run": 14,
  "total_games": 280,
  "loop_draws_clean": 3,
  "elimination_cleanups_verified": 412,
  "conservation_violations": 0,
  "tournament_corpus_hash": "0123456789abcdef",
  "elapsed_ms": 680.5
}

// 32. evaluate_table_threats
// input:
{
  "snapshot_json": "{...}",
  "observer_seat": 0,
  "archetype": "cedh_midrange_value"
}
// output:
{
  "observer_seat": 0,
  "archetype": "cedh_midrange_value",
  "rankings": [
    {
      "target_seat": 2,
      "threat_score": 7420,
      "breakdown": {
        "life": 600,
        "commander_damage": 1400,
        "board_power": 1150,
        "open_mana": 970,
        "combo_readiness": 2300,
        "crowns": 1000,
        "goad_modifier": 0
      },
      "recommended_action": "attack_or_hold_interaction"
    }
  ],
  "ranking_hash": "fedcba9876543210"
}

// 33. run_swiss_tournament
// input:
{
  "format": "2p",
  "player_count": 8,
  "rounds": 3,
  "seed": 20261106
}
// output:
{
  "passed": true,
  "format": "2p",
  "rounds_completed": 3,
  "best_of": 3,
  "rematch_count": 0,
  "standings": [
    {
      "rank": 1,
      "player_id": 3,
      "match_points": 9,
      "omw_bps": 6666,
      "gw_bps": 8571,
      "ogw_bps": 6190
    }
  ],
  "bracket_hash": "1122aabb3344ccdd"
}
```

### 5.3 Complete `ci verify` **20/20** Gate Matrix

| # | Gate Name | Backing Crate(s) | Pass Condition |
| --- | --- | --- | --- |
| 1 | `cr_mirror_integrity` | `ef-mtg-cr` | SHA-256 matches `MagicCompRules-20261106.txt`; key rules indexed |
| 2 | `oracle_showcase_coverage` | `ef-mtg-oracle` | `26/26` wild showcase cards compiled, avg coverage `>= 80.0%` |
| 3 | `judge_scenarios` | `ef-mtg-corpus` | `20/20` baseline Judge Scenarios pass |
| 4 | `deterministic_corpus` | `ef-mtg-corpus` | `120` multiplayer games, `0` violations, pinned `corpus_hash` match |
| 5 | `asset_pipeline_manifest` | `ef-asset-pipeline` | Commercial sample manifest valid (`0` issues) |
| 6 | `scene_studio_validation` | `ef-scene-studio` | Sample `EfSceneDoc` valid (`0` issues, pinned digest) |
| 7 | `penacony_set_and_assets` | `ef-hsr-sets`, `ef-card-assets` | `246` PEN cards / `247` faces, `240/240` drafted, `4` legal decks, Mythic bundle valid |
| 8 | `importer_and_lfs_gate` | `ef-mtg-importer` | 4-format import, 3-tier synth, worklist/codegen hashes, `100 KiB` LFS binary guard active |
| 9 | `pathtrace_and_hosiery_ray_gate` | `ef-render-pathtrace` | Desktop RT & mobile tier selection, BVH hit, hosiery `energy_sum <= 1.0 + 1e-5`, budget pass |
| 10 | `rig_retarget_and_gizmo_gate` | `ef-rig-anim`, `ef-scene-studio` | `19`-bone retarget (`max_quat_norm_err < 1e-4`), `8` capsules, snapped gizmo + Undo digest restoration |
| 11 | `render_diff_gate` | `ef-diff-render` | All 4 canonical scenes pass cross-tier parity, `0` HDR NaN/Inf, energy-conserving |
| 12 | `gameplay_diff_gate` | `ef-diff-gameplay` | All 5 independent oracles pass + SplitMix64 differential fuzz, `0` `Severity::Error` divergences |
| 13 | `gui_interaction_diff_gate` | `ef-diff-gui` | All 4 headless Bevy `0.20.1` + `AccessKit` scenarios pass, `guidance_matrix_distinct == true`, `0` a11y violations |
| 14 | `campaign_meta_gate` | `ef-campaign-meta` | 6 worlds / 23 volumes / 51 acts / 5 aspects; clinic `DormantDecoupled`; Spoiler Firewall & save tamper check pass |
| 15 | `production_baker_gate` | `ef-asset-baker` | Key-art + 19-bone VRM `.glb` + 8 capsules + Voicebox `.wav` commercial fail-closed gate & repeatable `bake_hash` |
| 16 | `bulk_mtg_ratchet_gate` | `ef-mtg-bulk` | 100-card archetype corpus & ratchet pass; disjoint `SwarmWorklist`; repeatable `campaign_hash` |
| 17 | `lfs_and_gpu_golden_gate` | `ef-lfs-publisher`, `ef-gpu-golden` | Pre-copy LFS guard, zero-duplicate delta, argv-only plan, GPU golden ratchet + heatmap + LFS audit pass |
| **18** | **`tournament_scenarios_40_gate`** | **`ef-mtg-scenario-dsl`** | **`40/40`** scenarios (`TS-01`–`TS-40`) pass; mandatory CR `104.4b` loops draw cleanly; interruptible loops never false-draw; `0` conservation violations; pinned `suite_hash` |
| **19** | **`multiplayer_bot_threat_gate`** | **`ef-mtg-bot-ai`** | All **`10` `BotArchetype`** profiles produce deterministic threat rankings across canonical board snapshots; Goad obligations honored; combat/blocker & instant-speed policies pass |
| **20** | **`multi_format_tournament_corpus_gate`** | **`ef-mtg-tournament`** | All **`14` formats × `20` games (`280` total)** complete with `0` panics, `0` conservation errors, clean CR `800.4a`–`c` cleanup, repeatable `tournament_corpus_hash`, and Bo3 Swiss `OMW%` tiebreaker check |

### 5.4 Performance Budgets & Offline Verification Commands

| Workload | Target Budget | Hard CI Cap | Determinism Rule |
| --- | --- | --- | --- |
| **`TS-01`–`TS-40` Scenario Suite** (`ef-mtg-scenario-dsl`) | `<= 60 ms` | `150 ms` | Exact `suite_hash` lock, `0` conservation violations |
| **Threat Evaluation (`10` Archetypes × `4` Seats)** (`ef-mtg-bot-ai`) | `<= 5 ms` | `20 ms` | Pure integer scoring, bit-exact `ranking_hash` |
| **280-Game 14-Format Corpus** (`ef-mtg-tournament`) | `<= 900 ms` | `2,500 ms` | Pinned 16-hex FNV-1a `tournament_corpus_hash` |
| **8-Player, 3-Round Bo3 Swiss Bracket** (`ef-mtg-tournament`) | `<= 120 ms` | `400 ms` | Zero rematches, integer bps `OMW%` / `GW%` / `OGW%` |

```sh
# Format, lint, and test all 3 new headless crates strictly offline
cargo fmt -p ef-mtg-scenario-dsl -p ef-mtg-bot-ai -p ef-mtg-tournament -- --check
cargo clippy -p ef-mtg-scenario-dsl -p ef-mtg-bot-ai -p ef-mtg-tournament --all-targets --offline -- -D warnings
cargo test -p ef-mtg-scenario-dsl -p ef-mtg-bot-ai -p ef-mtg-tournament --offline

# Full 20/20 CI verification gate once wired into ef-engine-mcp
cargo run --offline -p ef-engine-mcp --bin ef-cli -- ci verify --json
```
