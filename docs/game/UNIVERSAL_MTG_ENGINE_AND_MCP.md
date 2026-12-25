# Universal MTG Engine, Subgames, Corpus & MCP Specification

Authoritative engineering specification for universal card layout coverage (`ef-mtg-oracle`), hard-edge rules resolution (`ef-mtg-subgames`), extended multiplayer formats and deterministic simulation corpus (`ef-mtg-corpus`), developer CLI and stdio JSON-RPC 2.0 MCP server (`ef-cli` / `ef-engine-mcp`), and formal verification and performance budgets inside the Elysian Realm workspace.

Companion specifications: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`PREPRODUCTION_ROADMAP.md`](./PREPRODUCTION_ROADMAP.md) · [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md).

---

## 0. Architectural Scope & Clean-Room Authority

- **Clean-room rules authority.** All rules behavior derives exclusively from the checked-in official **Comprehensive Rules** (`assets/rules/MagicCompRules-20261106.txt`, effective November 6, 2026), indexed offline by `ef-mtg-cr`.
- **Headless pure-Rust boundary.** `ef-mtg-oracle`, `ef-mtg-subgames`, `ef-mtg-corpus`, `ef-cli`, and `ef-engine-mcp` are pure-Rust crates (`edition = "2024"`, `[lints] workspace = true`) using `serde`, `serde_json`, `thiserror`, and sibling headless domain crates (`ef-mtg-cr`, `ef-mtg-rules`, `ef-mtg-cards`, `ef-mtg-politics`). Zero `bevy_render`, `wgpu`, windowing, audio, or runtime network dependencies are permitted.
- **CR numbering alignment.** Citations in this document use the authoritative November 6, 2026 Comprehensive Rules numbering from `assets/rules/MagicCompRules-20261106.txt`. Where crate documentation or earlier design notes use older section numbers, the mapping is noted explicitly in the **CR 2026-11-06 Mapping** table below:

| Mechanic | `MagicCompRules-20261106.txt` Section | Alternate Short Reference |
| --- | --- | --- |
| The Initiative | `CR 727` | `CR 725` |
| Rad Counters | `CR 729` | — |
| Subgames (*Shahrazad*) | `CR 730` | `CR 727` |
| Merging with Permanents (*Mutate*) | `CR 731` + `CR 702.140` | `CR 729` |
| Day and Night (*Daybound* / *Nightbound*) | `CR 732` + `CR 702.145` | `CR 730` |
| Handling Illegal Actions (rollback) | `CR 734.1` | `CR 729` |
| Archenemy / Planechase | `CR 904` / `CR 901` | `CR 800–810` extension |

- **Current-state crate topology.**

```mermaid
flowchart TB
    CR["ef-mtg-cr\nOfficial CR Index\n(MagicCompRules-20261106.txt)"]
    RULES["ef-mtg-rules\nDeterministic Kernel\n& CR 613 / 603 / 614 / 704.5"]
    CARDS["ef-mtg-cards\nCardBlueprint AST &\nMTGJSON v5 Subset Importer"]
    POL["ef-mtg-politics\nGoad, Monarch, Initiative,\nVoting, Deals & Redaction"]
    ORACLE["ef-mtg-oracle\n23 Layouts, CR 708/702.26/\n731/732/707, OracleIr & 26 Showcase"]
    SUB["ef-mtg-subgames\nCR 730 Subgames, CR 613.8 Deps,\nCR 614/616 DAG & CR 601.2f/605"]
    CORPUS["ef-mtg-corpus\nCR 800-810 / 901 / 904 / Oathbreaker,\n20 Judge Scenarios & 120-Game Corpus"]
    CLI["ef-cli\nOffline Developer CLI\n& CI Gate Runner"]
    MCP["ef-engine-mcp\nStdio JSON-RPC 2.0 Server\n(8 Typed Tools)"]

    CR --> RULES
    CR --> CARDS
    RULES --> CARDS
    RULES --> POL
    CR --> ORACLE
    RULES --> ORACLE
    CARDS --> ORACLE
    CR --> SUB
    RULES --> SUB
    CARDS --> SUB
    ORACLE --> CORPUS
    SUB --> CORPUS
    POL --> CORPUS
    ORACLE --> CLI
    SUB --> CLI
    CORPUS --> CLI
    ORACLE --> MCP
    SUB --> MCP
    CORPUS --> MCP
    CLI -. "shared gate contract" .- MCP
```

---

## 1. Universal Card Coverage Architecture (`ef-mtg-oracle`)

`ef-mtg-oracle` extends `ef-mtg-cards` (`CardBlueprint`, `CardTypeLine`, `EffectNode`, `ImportDiagnostic`) with a lossless representation of every official Magic card layout, non-standard permanent/object state, Layer 1 copy overlay, and typed `OracleIr` compiler targeting offline MTGJSON `AtomicCards` snapshots.

### 1.1 All 23 Official Card Layouts

Every card parsed by `ef-mtg-oracle` carries an exhaustive `CardLayout` enum variant with zero wildcard fallback arms (`#[serde(other)]` prohibited).

| # | Layout Variant | CR Authority | Face / Part Topology | Stack vs. Non-Stack Characteristics | `OracleIr` Representation |
| --- | --- | --- | --- | --- | --- |
| 1 | `Normal` | `CR 200`–`207` | Single front face, standard back | Identical in all zones | `FaceIr` (singleton) |
| 2 | `Split` | `CR 709` (`702.102`, `702.127`) | Two halves on one face; includes shared-type-line Room cards (`CR 709.5`) | Non-stack: combined (`709.4`); stack: chosen half only (`709.3b`) unless fused (`709.4d`); Room tracks per-half unlock designations (`709.5c`) | `SplitIr { left, right, shared_type_line, fuse, aftermath }` |
| 3 | `Flip` | `CR 710` | Upright normal + inverted alternate half | Alternate characteristics apply only while on battlefield and flipped (`710.1b`, one-way `710.4`) | `FlipIr { normal, flipped }` |
| 4 | `Transform` | `CR 712` | Front face + back face (transforming DFC) | Non-stack / entering: front face only unless transformed by effect or *Daybound* (`702.145`); battlefield: active face | `DoubleFacedIr { front, back, mode: Transform }` |
| 5 | `ModalDfc` | `CR 712.4` | Front face + independently playable back face | Non-stack: front face; cast/play: player chooses face before stack (`712.8b`); enters front-face-up by default (`712.11`) | `DoubleFacedIr { front, back, mode: Modal }` |
| 6 | `Meld` | `CR 713` | Pair of front faces combining into one oversized back face | Non-stack: individual front face; melded battlefield object: combined oversized back face; leaving zone splits back into two cards (`713.8d`) | `MeldIr { front, partner_id, melded_back }` |
| 7 | `Leveler` | `CR 711` | Single face with discrete level-band ability frames | Base band always present plus highest matching `(min, max]` level-counter tier | `LevelerIr { base, bands: Vec<LevelBand> }` |
| 8 | `Class` | `CR 717` | Single enchantment face with cumulative level tiers | Permanent holds `class_level >= 1`; gains cumulative abilities from levels `1..=current` | `ClassIr { tiers: Vec<ClassTier> }` |
| 9 | `Case` | `CR 720` | Single enchantment face with base, *To solve*, and *Solved* sections | Gains *Solved* abilities only after acquiring the `Solved` designation | `CaseIr { base, solve_condition, solved_abilities }` |
| 10 | `Saga` | `CR 715` | Single enchantment face with numbered lore chapters | Chapter abilities trigger when lore counters reach `>= chapter`; sacrificed at `final_chapter` once chapter leaves stack | `SagaIr { chapters: Vec<SagaChapter>, read_ahead }` |
| 11 | `Adventure` | `CR 716` (also `Omen`, `CR 721`) | Main permanent face + inset alternate spell frame | Non-stack: main face only (`716.4`); casting Adventure puts inset face on stack and exiles on-adventure for later main-face cast | `InsetSpellIr { primary, inset, kind: Adventure \| Omen }` |
| 12 | `Mutate` | `CR 731`, `CR 702.140` | Creature face with alternative *Mutate* cost & merge hook | Cast via *Mutate* targets non-Human creature with same owner; resolves by merging onto top/bottom of component stack | `MutateIr { face, mutate_cost, mutate_triggers }` |
| 13 | `Prototype` | `CR 719` | Primary artifact creature frame + inset alternate P/T/color/cost | Casting prototyped uses inset characteristics in Layer 1 copiable values (`719.3`) | `PrototypeIr { primary, prototype }` |
| 14 | `Battle` | `CR 310` | Front battle face (often transforming DFC back) with defense counters | Has designated protector; defeating removes last defense counter and triggers cast-transformed (`310.11b`) | `BattleIr { front, back, defense, subtype }` |
| 15 | `Planar` | `CR 309`, `CR 901` | Oversized horizontal plane or phenomenon card | Lives in planar command zone; never enters normal library/hand/battlefield | `PlanarIr { plane_type, passive, chaos_ability, is_phenomenon }` |
| 16 | `Scheme` | `CR 312`, `CR 904` | Oversized Archenemy scheme card (single or ongoing) | Lives in scheme deck / command zone; sets in motion via `CR 904` | `SchemeIr { ongoing, effect, abandon_trigger }` |
| 17 | `Vanguard` | `CR 313`, `CR 902` | Oversized avatar modifier card | Lives in command zone; sets hand-size and starting-life modifiers plus static/activated rules | `VanguardIr { hand_mod, life_mod, abilities }` |
| 18 | `Token` | `CR 111` | Non-card single-face permanent object | Created by effects; ceases to exist as SBA (`CR 704.5d`) outside the battlefield (still exists while phased out per `702.26d`) | `TokenIr { face, disposable: true }` |
| 19 | `DoubleFacedToken` | `CR 111`, `CR 712` | Two-faced non-card permanent object | Follows DFC transform semantics without ever counting as a card | `DoubleFacedIr { front, back, mode: TokenTransform }` |
| 20 | `Emblem` | `CR 114` | Non-card, non-permanent command-zone object | Indestructible, untargetable inherent ability holder in command zone | `EmblemIr { owner, abilities }` |
| 21 | `Augment` | Silver-border / casual extension | Left-aligned partial creature modifier frame | Combines onto a `Host` permanent as an explicit opt-in casual layout variant | `AugmentIr { prefix, stat_deltas, trigger_clause }` |
| 22 | `Host` | Silver-border / casual extension | Right-aligned base creature frame accepting an `Augment` | Stores optional attached augment component inside casual-format mode | `HostIr { face, accepted_augment_slot }` |
| 23 | `ReversibleCard` | Multi-art double-sided print | Two identical-rules front faces (distinct art/orientation) | Uses a single canonical rules definition with selectable display face index | `ReversibleIr { canonical_face, display_faces: 2 }` |

*Companion mechanic frames:* Attraction cards (`CR 718`) and Station cards (`CR 722`) attach as typed metadata sub-records on `FaceIr` rather than duplicating layout variants, keeping the exhaustive `CardLayout` enum locked to the 23 official layouts.

### 1.2 Special Object & Game-Designations State Machines

#### Face-Down States (`CR 708`)

`FaceDownState` encodes why an object is face down and strictly separates authoritative identity from publicly visible copiable characteristics:

- **Variants:** `Morph { turn_up_cost }` (`CR 702.37`), `Megamorph { turn_up_cost }` (places a `+1/+1` counter on turn-up), `Disguise { turn_up_cost }` (`CR 702.168`, grants `Ward {2}`), `Manifest`, `ManifestDread`, `Cloak` (`CR 701.58`, grants `Ward {2}`), and `CustomFaceDown { characteristics, turn_up_action }`.
- **Public copiable values (`CR 708.2`):** Colorless, nameless, typeless except `Creature`, no subtypes/supertypes, mana cost empty (`MV = 0`), base `2/2`, and only those abilities granted by the face-down rule (such as `Ward {2}` for Disguise/Cloak).
- **Hidden-information contract:** Opponent and spectator projections built through `ef-mtg-politics::redact_for_seat` expose only the face-down proxy metadata (`ObjectId`, `ZoneKind`, `FaceDownProxy`), never the underlying `CardDefId`. Turning face up is a special action (`CR 116.2b`) that does not use the stack and reveals the true definition.
- **Battlefield-exit reveal (`CR 708.9`):** Whenever a face-down spell or permanent changes zones (other than remaining face down in exile) or at game end, the engine automatically reveals its true definition in the deterministic event log.

#### Phasing (`CR 702.26`)

`PhaseStatus` models `PhasedIn` vs. `PhasedOut { cause: Direct | Indirect { host: ObjectId }, controller_when_phased_out: PlayerId }`:

- **Untap-step simultaneous swap (`CR 702.26a`):** Before untapping permanents, all `PhasedIn` permanents with phasing controlled by the active player phase out simultaneously with all `PhasedOut` permanents that phased out under that player's control phasing back in.
- **Non-existence semantics (`CR 702.26b`):** Phased-out permanents are excluded from targeting, combat (removed immediately per `CR 506.4`), SBAs, and continuous effects that do not explicitly name phased-out permanents (`CR 702.26e`).
- **No zone or control change (`CR 702.26d`):** Zone-change triggers never fire; tokens continue to exist; counters, stickers, and turn-history markers persist.
- **Indirect phasing (`CR 702.26g`–`h`):** Auras, Equipment, and Fortifications attached to a permanent that phases out phase out indirectly with it. Simultaneous direct and indirect phasing resolves as `Indirect`. Indirectly phased-out attachments phase in only with their host.
- **Duration expiration & owner departure (`CR 702.26f`, `702.26i`, `702.26k`):** "For as long as" continuous effects tracking a phased-out permanent terminate immediately. Directly phased-out attachments re-attach if the host still occupies the same zone, otherwise phase in unattached and yield to SBAs (`CR 704.5m`/`704.5n`). If a player leaves the game, their phased-out permanents leave without triggering zone-change abilities.

#### Day and Night (`CR 732`, `CR 702.145`)

`DayNightState` is a game-level designation enum: `Neither`, `Day`, `Night`:

- **One-way initialization (`CR 732.1`):** Once `Day` or `Night` is entered (via *Daybound*/*Nightbound* or an explicit effect), the game never returns to `Neither`.
- **Untap-step transition (`CR 732.2`):** The engine records `spells_cast_by_previous_active_player: u32` during each turn. During the second part of the next untap step:
  - If `Day` and `spells_cast == 0` -> becomes `Night`.
  - If `Night` and `spells_cast >= 2` -> becomes `Day`.
- **Immediate transform (`CR 702.145c`, `702.145f`):** Front-face *Daybound* permanents transform immediately when `Night` holds; back-face *Nightbound* permanents transform immediately when `Day` holds. This is **not** a state-based action and cannot be responded to.

#### Mutate & Merged Permanents (`CR 731`, `CR 702.140`)

A permanent is backed by a non-empty ordered component stack `MergedComponents(Vec<ObjectComponent>)` where index `0` is topmost:

- **Casting & illegal-target fallback (`CR 702.140a`–`b`):** Casting via *Mutate* requires a target non-Human creature with the same owner as the spell. If the target becomes illegal before resolution, the spell stops being a mutating creature spell and resolves normally onto the battlefield as its own creature permanent.
- **Topmost characteristics + union of abilities (`CR 702.140e`):** On resolution with a legal target, the spell controller places the mutating component at index `0` (top) or `len` (bottom). Name, mana cost, color, types, subtypes, supertypes, and base P/T come strictly from component `0`; all static, activated, and triggered abilities across **all** components merge onto the single permanent.
- **Single-object identity (`CR 731.2`, `CR 731.3`):** A merged permanent has one `ObjectId`, one controller, one tap state, one set of counters, and triggers *mutate* abilities on each merge (`CR 702.140d`). If it leaves the battlefield, all represented cards move to the destination zone individually while retaining no merged state.

#### Copy Overlays (`CR 707`)

`CopyOverlay` operates strictly in **Layer 1 (`Layer::Copy`)** before control, text, type, color, ability, or P/T layers:

- **Copiable value baseline (`CR 707.2`):** Copies printed values plus any existing Layer 1 copy effects, face-down specifications (`CR 708.2`), merged component stack order (`CR 731.2`), Prototype inset stats (`CR 719.3`), and "as enters" / "as turned face up" P/T-setting modifiers.
- **Excluded state:** Counters, stickers, damage, tap/flipped/phased status, and Layer 2–7 effects are **not** copied.
- **Overlay mutations (`CR 707.9`):** Supports "except it's not legendary," "except it's a 1/1 Spirit," and "except it has haste" as structured `CopyModification` deltas stored directly on the Layer 1 overlay so chained copies remain exact and depth-bounded.
- **Split-card & spell copies (`CR 707.12`):** Copying a split card off the stack preserves both halves; copying a spell on the stack copies choices made during casting (modes, targets, `X`, chosen half, and fuse state).

### 1.3 Typed `OracleIr` Compiler

The `OracleIr` compiler lowers normalized card text and layout metadata into a deterministic intermediate representation with explicit diagnostics:

```mermaid
flowchart LR
    RAW["Offline MTGJSON\nAtomicCards Entry"] --> NORM["Clause Normalizer\n(self-name -> SELF,\nreminder text strip)"]
    NORM --> LEX["Structured Lexer\n(costs, triggers, verbs,\nfilters, durations)"]
    LEX --> AST["Typed OracleIr\n(Layout + Abilities +\nReplacement + LayerOps)"]
    AST --> VER["Static Verifier\n(exhaustive enums,\nCR tags, zero panics)"]
    NORM -. "unrecognized clause" .-> DIAG["ImportDiagnostic\n(coverage bucket +\nraw clause retained)"]
```

- **Zero silent drops:** Every card in an offline payload produces an `OracleIrRecord`. Unrecognized clauses are preserved verbatim in `oracle_text` and classified into explicit `DiagnosticKind` buckets (`UnsupportedKeyword`, `ComplexContinuousEffect`, `ModalChoicePending`, `NonNumericCharacteristic`, `UnparsedClause`).
- **Deterministic canonicalization:** Self-references normalize to `EntityRef::SelfObject`; mana symbols reuse `ef_mtg_rules::ManaCost` / `ManaSymbol`; color identity reuses the 5-bit `ColorIdentity` mask.
- **No dynamic string dispatch:** Compiled instructions are exhaustive Rust enums (`IrEffect`, `IrTrigger`, `IrReplacement`, `IrStaticRule`, `IrCostComponent`), never runtime script eval strings.

### 1.4 Offline MTGJSON `AtomicCards` Coverage Ratchet

Offline snapshots live inside checked-in or locally provisioned test fixtures and are loaded strictly via filesystem paths—never fetched over HTTP:

| Coverage Tier | Definition | Ratchet Rule |
| --- | --- | --- |
| **Tier A — Structural** | Layout classified (1 of 23), mana cost, color identity, type line, P/T/loyalty/defense parsed with `0` errors | Monotonic `>= baseline` (target `100%` of offline `AtomicCards` fixture) |
| **Tier B — Keyword & Timing** | All evergreen/deciduous keywords, flash/instant/sorcery timing, and CR `701`/`702` references mapped to `ef-mtg-cr` | Monotonic `>= baseline` (cannot regress on any PR) |
| **Tier C — Full Executable `OracleIr`** | Every rules clause lowered to executable `OracleIr` nodes with `0` `ImportDiagnostic` entries | Monotonic `>= baseline` (tracked per layout and per expansion cohort) |

### 1.5 The 26 Wild Showcase Cards

`ef-mtg-oracle` ships a deterministic showcase suite of **26 official edge-case cards** exercising all major layouts, non-standard states, and rules intersections offline:

| Group | # | Showcase Card | Primary Layout / Mechanics Tested | CR Citation |
| --- | --- | --- | --- | --- |
| **Multi-Face & Split** | 1 | *Fire // Ice* | `Split` (combined non-stack MV, half selection on stack) | `CR 709.3`–`709.4` |
| | 2 | *Wear // Tear* | `Split` + *Fuse* (both halves cast & resolved left-then-right) | `CR 702.102`, `709.4d` |
| | 3 | *Restricted Office // Lecture Hall* | `Split` shared-type-line Room (`left/right half unlocked` designations) | `CR 709.5` |
| | 4 | *Nezumi Graverobber // Nighteyes the Desecrator* | `Flip` (one-way permanent flip, unchanged color/mana cost) | `CR 710` |
| | 5 | *Delver of Secrets // Insectile Aberration* | `Transform` (single-faced transform DFC) | `CR 712` |
| | 6 | *Valki, God of Lies // Tibalt, Cosmic Impostor* | `ModalDfc` (independent face casting, graveyard front-only identity) | `CR 712.4`, `712.11` |
| | 7 | *Bruna, the Fading Light* + *Gisela, the Broken Blade* | `Meld` (two cards fusing into *Brisela, Voice of Nightmares*) | `CR 713` |
| **Counters & Progression** | 8 | *Figure of Destiny* / *Transcendent Master* | `Leveler` (discrete level bands, cumulative highest matching tier) | `CR 711` |
| | 9 | *Urza's Saga* | `Saga` (lore chapters + land ability interaction with *Blood Moon*) | `CR 715`, `CR 305.7` |
| | 10 | *Ranger Class* | `Class` (cumulative unlocked level tiers `1..=3`) | `CR 717` |
| | 11 | *Case of the Locked Hothouse* | `Case` (end-step solve condition + persistent `Solved` designation) | `CR 720` |
| **Inset, Prototype & Battle** | 12 | *Bonecrusher Giant // Stomp* | `Adventure` (inset spell cast, exile on-adventure permission) | `CR 716` |
| | 13 | *Phyrexian Fleshgorger* | `Prototype` (inset Layer 1 copiable P/T, color, and MV) | `CR 719` |
| | 14 | *Invasion of Ikoria // Zilortha, Apex of Ikoria* | `Battle` (Siege defense counters, defeat-to-transform cast) | `CR 310` |
| **Mutate & Day/Night** | 15 | *Gemrazer* | `Mutate` (top/bottom merge, union of abilities, illegal-target fallback) | `CR 731`, `702.140` |
| | 16 | *Tovolar, Dire Overlord // Tovolar, the Midnight Scourge* | *Daybound* / *Nightbound* (`CR 732` untap transition, immediate flip) | `CR 732`, `702.145` |
| **Face-Down & Phasing** | 17 | *Brine Elemental* | `Morph` (`CR 708` 2/2 proxy, special-action turn-up) | `CR 708`, `702.37` |
| | 18 | *Vannifar, Evolved Enigma* | `Cloak` (`CR 708` + `Ward {2}` hidden-info redaction) | `CR 708`, `701.58` |
| | 19 | *Teferi's Protection* | `Phasing` (`CR 702.26` direct/indirect phase-out, no zone-change triggers) | `CR 702.26` |
| **Copy Overlays** | 20 | *Sakashima of a Thousand Faces* | Layer 1 `CopyOverlay` ("except not legendary" + partner interaction) | `CR 707.9` |
| **Subgame, Layers & DAG** | 21 | *Shahrazad* | Recursive `CR 730` subgame stack with depth guard & life halving | `CR 730` |
| | 22 | *Blood Moon* + *Urborg, Tomb of Yawgmoth* | Layer 4 `CR 613.8` dependency (`Blood Moon` overrides `Urborg`) | `CR 613.8a`–`c` |
| | 23 | *Humility* + *Opalescence* | Layer 4/6/7b dependency & timestamp interaction | `CR 613.8b` |
| | 24 | *Doubling Season* + *Hardened Scales* | `CR 614`/`616` replacement DAG ordering + `CR 614.5` termination | `CR 614.5`, `616.1` |
| **Cost Floor & Rollback** | 25 | *Trinisphere* | `CR 601.2f` minimum `{3}` total cost lock-in after reductions/Delve | `CR 601.2f` |
| **Multiplayer Format Cards** | 26 | *Teferi, Temporal Archmage* *(or Planar/Scheme fixture)* | Command-zone oversized/signature/multiplayer format hook | `CR 309`/`312`/`903` |

*(Card #26 exercises command-zone non-deck card integration across Planechase, Archenemy, and Oathbreaker in concert with `ef-mtg-corpus`; exact fixture names are checked into `ef-mtg-oracle`'s deterministic showcase catalog.)*

---

## 2. Hard-Edge Rules Engine (`ef-mtg-subgames`)

`ef-mtg-subgames` implements the four hardest rules subsystems as pure, deterministic state machines layered cleanly over `ef-mtg-rules::GameState`, `ef-mtg-rules::layers`, and `ef-mtg-rules::triggers`.

### 2.1 Recursive Subgame Stack (`CR 730`, *Shahrazad*)

```mermaid
flowchart TB
    ROOT["Frame 0: Main Game\n(GameState + Suspended Stack)"]
    SUB1["Frame 1: Subgame Depth 1\n(Libraries moved, shuffled,\nstarting life reset)"]
    SUB2["Frame 2: Subgame Depth 2\n(<= max_depth guard)"]
    RET["Unwind Frame\n1. Return all cards to parent libraries\n2. Halve losing player(s) life, round up\n3. Resume parent stack resolution"]

    ROOT -- "push_subgame()" --> SUB1
    SUB1 -- "nested Shahrazad" --> SUB2
    SUB2 -- "subgame ends" --> RET
    RET -- "pop & apply outcome" --> SUB1
    SUB1 -- "subgame ends" --> ROOT
```

- **State representation:** `SubgameStack { frames: Vec<SubgameFrame>, max_depth: u8 }` (default `max_depth = 8`, configurable per harness/format).
- **Push invariants (`CR 730.2`):**
  1. Reject immediately with typed `SubgameError::MaxDepthExceeded { current, max_depth }` if `frames.len() >= usize::from(max_depth)`.
  2. Snapshot and freeze the parent `GameState` (suspended stack item remains at top of parent stack).
  3. Create an entirely new zone set (`Library`, `Hand`, `Battlefield`, `Graveyard`, `Stack`, `Exile`, `Command`).
  4. Move **only** each player's main-game `Library` cards into their subgame `Library` and deterministically shuffle with a derived SplitMix64 seed `(parent_seed, depth, frame_seq)`.
  5. Choose starting player deterministically from the frame seed; run full `CR 103` opening setup.
- **Isolation (`CR 730.4`):** Objects in parent frames are strictly outside the subgame. Zone IDs include `frame_id` so cross-frame `ObjectId` references are impossible.
- **Unwind & *Shahrazad* life halving:**
  1. Every card that started in the subgame returns to its owner's parent `Library` (shuffled), restoring exact multiset card conservation.
  2. Each player who did **not** win the subgame loses half their life in the parent game, **rounded up**: `loss = (life.max(0) + 1) / 2` using checked integer math (no floats, no overflow on `i32::MAX`).
  3. Parent game resumes directly after the resolving *Shahrazad* spell.
- **Determinism:** The entire `SubgameStack` round-trips cleanly through `serde_json` at any nesting depth.

### 2.2 Dependency Graph & Cycle Fallback (`CR 613.8`)

Building on `ef-mtg-rules::layers::evaluate_layers`, `ef-mtg-subgames` resolves intra-layer dependencies strictly per `CR 613.8a`–`c`:

1. **Scope (`CR 613.8a`):** Effect `B` *depends on* effect `A` if and only if:
   - `(a)` Both apply in the **same** `Layer` and `PtSublayer`.
   - `(b)` Applying `A` would change the text or existence of `B`, the set of objects `B` applies to, or what `B` does to any affected object.
   - `(c)` Neither effect originates from a characteristic-defining ability (CDA), or both do.
2. **Dynamic re-evaluation loop (`CR 613.8b`–`c`):** Within each `(Layer, PtSublayer)` bucket:
   - Compute the directed dependency relation `depends_on(B, A)` across all **unapplied** effects using a pure read-only simulation probe on the current intermediate characteristics.
   - Select the unapplied effect with in-degree `0` (earliest `(timestamp, id)` on ties).
   - **Cycle fallback (`CR 613.8b`):** If every remaining unapplied effect belongs to or waits on a dependency cycle (zero in-degree-0 nodes), select the cycle member with the earliest `(timestamp, id)` and ignore dependency edges **only** for that loop break.
   - Apply the selected effect, mark it applied, and **re-evaluate** dependencies among the remaining unapplied effects (`CR 613.8c`).
3. **Canonical worked cases:**
   - ***Blood Moon* + *Urborg, Tomb of Yawgmoth* (Layer 4):**
     - Before either applies, *Blood Moon* removes nonbasic land abilities (including *Urborg*'s own static ability). Therefore *Urborg* depends on *Blood Moon*; *Blood Moon* does **not** depend on *Urborg* because *Blood Moon* turns all nonbasic lands into Mountains regardless of whether they are Swamps.
     - Result (regardless of timestamp): *Blood Moon* applies first -> *Urborg* loses its static ability and never applies -> nonbasic lands are Mountains only, **not** Swamps.
   - ***Humility* + *Opalescence* (Layers 4, 6, 7b):**
     - In Layer 4, *Opalescence* turns *Humility* (non-Aura enchantment) into a creature.
     - In Layer 6, *Humility* removes all abilities from creatures (including itself).
     - In Layer 7b, both set base P/T (*Humility* to `1/1`, *Opalescence* to MV `4/4`). Neither depends on the other in Layer 7b, so **timestamp order** decides:
       - *Opalescence* earlier, *Humility* later -> *Humility* is a `1/1` creature with no abilities.
       - *Humility* earlier, *Opalescence* later -> *Humility* is a `4/4` creature with no abilities.

### 2.3 Replacement DAG & Termination (`CR 614` / `CR 616` / `CR 614.5`)

Every replaceable event passes through a typed `ReplacementPipeline` that guarantees exact rule ordering and unconditional termination:

1. **Candidate collection:** Collect all active `ReplacementEffect` entries matching the current `EventCandidate` whose `effect_id` is **not** in `applied_for_event: BTreeSet<ReplacementId>`.
2. **Tiered precedence (`CR 616.1`):**
   - `616.1a` — Self-replacement effects (`CR 614.15`).
   - `616.1b` — Effects modifying under whose control a permanent enters the battlefield.
   - `616.1c` — Effects causing a permanent to enter as a copy of another object.
   - `616.1d` — Effects causing a card to enter the battlefield with its back face up (Transform / Convert).
   - `616.1e` — All remaining applicable replacement/prevention effects.
3. **Choice & APNAP tie-breaking:** Within the highest non-empty precedence tier, the affected object's controller (or owner if none) or affected player selects one replacement to apply. When multiple players must choose simultaneously, choices proceed in APNAP order.
4. **Termination guarantee (`CR 614.5`):** Recording each applied `ReplacementId` inside `applied_for_event` guarantees that no replacement effect may modify the same event (or any replacement-derived descendant of that event) more than once. Because the active effect set `E` is finite, loop iterations are strictly bounded by `|E|`.
5. **Canonical worked cases:**
   - ***Doubling Season* + *Hardened Scales* (putting `x` `+1/+1` counters on a creature you control):**
     - Both sit in `616.1e`; the affected creature's controller chooses order:
       - *Doubling Season* first, *Hardened Scales* second: `2 * x + 1`.
       - *Hardened Scales* first, *Doubling Season* second: `2 * (x + 1) = 2 * x + 2`.
     - For `x = 2`, the engine exposes both legal DAG paths yielding `5` or `6` counters deterministically.
   - ***Doubling Season* + *Parallel Lives* (token creation):** Commutative (`2 * (2 * n) = 4 * n`), both marked visited in `applied_for_event`.
   - ***Rest in Peace* + Commander (`CR 903.9a`–`b`):** *Rest in Peace* applies in `616.1e` to redirect graveyard entry to exile; immediately afterward, the `CR 903.9a` state-based action lets the owner move the commander from exile to the command zone (whereas library/hand entry uses the `CR 903.9b` replacement exception to `CR 614.5`).

### 2.4 Casting Pipeline & Illegal-Cast Rollback (`CR 601.2f`, `CR 605`, `CR 734.1`)

Casting executes as a transactional state transition with an explicit checkpoint snapshot taken **before** announcing the spell:

```mermaid
flowchart LR
    SNAP["Save CastCheckpoint\n(CR 734.1 rollback point)"] --> A["601.2a-e: Move to Stack,\nchoose modes/targets/X,\nbase or alternative cost"]
    A --> F["601.2f: Total Cost\n+ increases + commander tax\n- reductions -> clamp >= {0}\n-> Trinisphere floor {3}\n-> LOCK IN"]
    F --> G["605: Activate Mana Abilities\n(bypass stack, 605.3b/605.4a)"]
    G --> H["601.2h: Pay Total Cost\n(Convoke, Delve, Improvise,\nPhyrexian life, mana pool)"]
    H -- "Ok" --> DONE["Commit Spell on Stack\n& fire Cast triggers (601.2i)"]
    H -- "Err (unpayable / illegal)" --> RB["Rollback CastCheckpoint\n(zero triggers, zero leaked\nmana or zone changes)"]
```

- **Exact `CR 601.2f` order:**
  1. Select base mana cost or alternative cost (e.g., *Mutate*, Overload, Force of Will).
  2. Add all additional costs and cost increases (kicker, *Thalia* tax, `CR 903.8` Commander tax `2 * prior_casts`).
  3. Subtract all cost reductions in player-chosen order; clamp mana component to minimum `{0}`.
  4. Apply total-cost floor effects (*Trinisphere*): if total mana value of the locked cost `< 3`, increase the **generic** component by `3 - mv`. Note that *Trinisphere* runs **after** cost reductions and applies **before** Convoke/Delve/Improvise payment.
  5. Lock in the resulting `LockedTotalCost`.
- **Mana ability bypass (`CR 605`):** Activated (`605.1a`) and triggered (`605.1b`) mana abilities resolve immediately without touching the LIFO stack (`605.3b`, `605.4a`), cannot be targeted or countered, and remain legal mid-cast (`605.3a`).
- **Special payment mechanics:**
  - **Convoke:** Each tapped creature pays `{1}` or one mana of any of its colors toward the locked cost.
  - **Delve:** Each exiled graveyard card pays `{1}` of the **generic** component (cannot reduce *Trinisphere*'s locked `{3}` total; pays part of it).
  - **Improvise:** Each tapped artifact pays `{1}` generic.
  - **Phyrexian symbols (`{C/P}`):** Paid with either one mana of color `C` or `2` life (forbidden if player's life `< 2` or "can't pay life" holds per `CR 614.17b`).
- **Illegal-cast rollback (`CR 734.1`):** Any illegality at target validation, payment, or `601.2f`–`h` triggers atomic restoration of `CastCheckpoint`, returning the card to its origin zone, canceling partial payments, and reversing legal mana abilities used solely for the aborted cast—emitting **zero** triggered abilities or replacement events. Actions that moved cards to/from libraries (other than the stack), shuffled, or revealed hidden cards cannot be reversed and are guarded before checkpoint commit.

---

## 3. Extended Multiplayer Formats (`ef-mtg-corpus`)

`ef-mtg-corpus` builds on `ef-mtg-rules`, `ef-mtg-politics`, `ef-mtg-oracle`, and `ef-mtg-subgames` to simulate multiplayer CR formats, execute 20 canonical Judge Scenarios, and hash a repeatable 120-game corpus.

### 3.1 Supported Format Variants (`CR 800`–`810`, `CR 901`, `CR 904`)

| Variant Enum | CR Authority | Players / Teams | Starting Life | Key Variant Rules Enforced |
| --- | --- | --- | --- | --- |
| `FreeForAllCommander` | `CR 806` + `CR 903` | `4` individuals | `40` | 100-card singleton, color identity, Commander tax, `21` lethal commander damage, politics (`Goad`, `Monarch`, `Initiative`, `Voting`, `Deals`) |
| `TwoHeadedGiant` | `CR 810` | `2` teams of `2` | `30` (shared) | Shared team life total, shared turn steps, simultaneous combat declaration, `15` shared poison lethal threshold (`CR 810.8d`) |
| `Archenemy` | `CR 904` | `1` Archenemy vs `3` allies | `40` / `20` | Scheme deck in command zone; sets one scheme in motion at start of Archenemy's first main phase; allies take shared team turn |
| `Planechase` | `CR 901` | `2`–`6` players | `20` / `40` | Planar deck command zone, planar die (`Blank` / `Chaos` / `Planeswalk`) with escalating sorcery-speed activation cost (`{0}, {1}, {2}, ...`) |
| `Emperor` | `CR 809` + `CR 801` | `2` teams of `3` (Emperor + 2 Generals) | `20` | **Limited Range of Influence (`CR 801`)**: ring-distance predicate `seat_ring_distance(a, b) <= range` (`R=1` for Generals, `R=2` for Emperors); Deploy Creatures option (`CR 804`) |
| `Oathbreaker` | Casual multiplayer | `4` individuals | `20` | 60-card singleton, Planeswalker commander + Instant/Sorcery **Signature Spell** sharing commander color identity; Signature Spell castable only while commander is on battlefield (`+2` escalating tax) |

*Additional seat-topology helpers:* `GrandMelee` (`CR 807`, `10+` players, simultaneous turn markers) and `TeamVsTeam` (`CR 808`, arbitrary `N` teams) reuse the exact same `TurnOrder` and `RangeOfInfluence` seat-ring primitives.

### 3.2 Twenty Executable Judge Scenarios (`JS-01`–`JS-20`)

Each Judge Scenario compiles as a self-contained deterministic test fixture asserting exact post-action game state, layer output, or error result:

| ID | Scenario | CR Citation | Key Setup & Action | Expected Assertion |
| --- | --- | --- | --- | --- |
| `JS-01` | *Blood Moon* + *Urborg* (Urborg newer) | `CR 613.8a`–`b` | Both on battlefield; query land types of nonbasic land | `Mountain` only; **not** `Swamp` |
| `JS-02` | *Humility* + *Opalescence* (Humility newer) | `CR 613.8b` | Both on battlefield; evaluate *Humility* | `1/1` creature with zero abilities |
| `JS-03` | *Humility* + *Opalescence* (Opalescence newer) | `CR 613.8b` | Both on battlefield; evaluate *Humility* | `4/4` creature with zero abilities |
| `JS-04` | *Doubling Season* + *Hardened Scales* (Path A) | `CR 616.1e` | Place `2` `+1/+1` counters; apply Doubling first | `5` counters added; both IDs visited once |
| `JS-05` | *Doubling Season* + *Hardened Scales* (Path B) | `CR 616.1e` | Place `2` `+1/+1` counters; apply Scales first | `6` counters added; both IDs visited once |
| `JS-06` | *Doubling Season* self-invocation guard | `CR 614.5` | Single token creation event with active replacement | Exactly `2x`, terminates in `1` pass |
| `JS-07` | *Shahrazad* single subgame unwind | `CR 730.2`–`4` | Main life `15` vs `11`; P2 wins subgame | P1 loses `8` (round up -> `7`), cards returned |
| `JS-08` | *Shahrazad* depth guard rejection | `CR 730` | Nested *Shahrazad* beyond `max_depth = 3` | Typed `SubgameError::MaxDepthExceeded` |
| `JS-09` | *Trinisphere* + cost reductions + Delve | `CR 601.2f` | Cast `{4}{B}` spell with `-3` reduction & 2 Delve | Locked cost `{3}` (Delve pays `{2}` + `{B}` paid) |
| `JS-10` | Phyrexian cast with insufficient life | `CR 614.17b`, `734.1` | Life `1`, attempt `{R/P}` via life payment | Atomic rollback; card stays in hand, `0` triggers |
| `JS-11` | Mana ability stack bypass during cast | `CR 605.3b` | Tap basic land mid-cast of sorcery | Stack never gains land ability; mana resolves immediately |
| `JS-12` | *Mutate* illegal target fallback | `CR 702.140b` | Target removed in response to mutating spell | Enters battlefield as standalone creature |
| `JS-13` | *Mutate* top/bottom merge | `CR 731.2`, `702.140e` | Resolve *Gemrazer* under a `2/2` token | Token name/stats preserved + gains *Reach*/*Trample* |
| `JS-14` | Indirect phasing of Equipment | `CR 702.26g`–`j` | Phase out equipped creature; untap next turn | Equipment phases out/in with host; `0` attach triggers |
| `JS-15` | Cloak face-down redaction | `CR 708.2` | Opponent inspects cloaked permanent | Redacted `2/2` + `Ward {2}`, `CardDefId` omitted |
| `JS-16` | *Daybound* -> *Nightbound* untap transition | `CR 732.2`, `702.145` | Active player casts `0` spells during `Day` | Next untap becomes `Night`; transforms immediately |
| `JS-17` | Emperor Range of Influence (`R=1`) | `CR 801`, `809` | General casts global "destroy all creatures" | Hits self, adjacent Emperor, opposing General only |
| `JS-18` | Two-Headed Giant poison threshold | `CR 810.8d` | Deal `10` then `5` poison to Team B | Survives at `10`, loses team game at `15` |
| `JS-19` | Planechase escalating planar die | `CR 901.9` | Roll die 3 times in one main phase | Costs `{0}`, `{1}`, `{2}`; resets on next turn |
| `JS-20` | Oathbreaker Signature Spell gating & tax | Format rule | Attempt Signature Spell without commander on field | Rejected; when legal, tax increases `+2` per cast |

### 3.3 Deterministic 120-Game Simulated Corpus

The corpus runner executes **120 deterministic offline games** across all extended formats using a fixed seed root (`DEFAULT_CORPUS_SEED`) and SplitMix64 per-game seed derivation:

| Format | Games | Bot Policy Mix | Invariants Checked Every Game |
| --- | --- | --- | --- |
| `FreeForAllCommander` | `30` | Balanced / Aggro / Control / Political | Zero panics, CR 903 tax & `21` damage, politics & hidden-info redaction |
| `TwoHeadedGiant` | `20` | Paired team heuristics | Shared life/poison (`15`), simultaneous combat, no desync |
| `Archenemy` | `15` | 1 Scheme Boss vs 3 Allies | Scheme deck cycling, ongoing abandon triggers, team turn sync |
| `Planechase` | `15` | Planar-aware die roller | Planar die cost escalation/reset, `Chaos`/`Planeswalk` effects |
| `Emperor` | `15` | Emperor + 2 Generals per side | `CR 801` Range of Influence filtering, `CR 804` creature deployment |
| `Oathbreaker` | `15` | Planeswalker + Signature Spell | Battlefield gating on Signature Spell, escalating `+2` tax |
| Hard-edge stress (`Subgames` + `Layers`) | `10` | Showcase deck subset (`26` wild cards) | Bounded `CR 730` depth, `CR 613.8` termination, `CR 614.5` finiteness |
| **Total** | **`120`** | Deterministic SplitMix64 schedule | **Card-zone conservation, snapshot round-trip, zero leaks** |

- **Repeatable `corpus_hash`:** Computed with 64-bit FNV-1a (offset basis `0xcbf2_9ce4_8422_2325`, prime `0x0000_0100_0000_01b3`, matching `ef-qa-soak::Fnv1a`). For every game sorted by `game_index`, the hasher mixes: `(game_index, format_tag, derived_seed, turn_count, winner_mask, final_life_totals, total_actions, total_subgames_entered, total_sba_loops, total_violations)`. Any rules regression or nondeterminism flips the 16-hex-digit `corpus_hash` immediately.

---

## 4. Developer CLI (`ef-cli`) & Stdio JSON-RPC 2.0 MCP Server (`ef-engine-mcp`)

Both `ef-cli` and `ef-engine-mcp` expose identical typed operations over the headless engine crates. Neither spawns HTTP listeners, reads credentials, or touches the network.

```mermaid
flowchart LR
    DEV["Developer / Script\n(Shell)"] --> CLI["ef-cli\n(human or --json stdout)"]
    CLIENT["Tool Host\n(JSON-RPC 2.0 Client)"] <-- "stdio NDJSON" --> MCP["ef-engine-mcp\n(8 Typed Tools)"]
    CLI --> CORE["Headless Domain Crates\nef-mtg-cr · ef-mtg-rules · ef-mtg-oracle\nef-mtg-subgames · ef-mtg-corpus"]
    MCP --> CORE
```

### 4.1 The 8 Typed Tools Contract

| # | Tool Name | CLI Subcommand | Purpose | Primary Crate |
| --- | --- | --- | --- | --- |
| 1 | `lookup_cr_rule` | `ef-cli cr <query>` | Exact rule lookup (`613.8b`), section listing, or glossary/keyword query against `MagicCompRules-20261106.txt` | `ef-mtg-cr` |
| 2 | `inspect_game_state` | `ef-cli inspect <snapshot> [--seat <id>]` | Validate and inspect a `GameState` or `SubgameStack` snapshot (optionally redacted through `ef-mtg-politics::redact_for_seat`) | `ef-mtg-rules`, `ef-mtg-politics` |
| 3 | `step_simulation` | `ef-cli step <snapshot> <action_json>` | Execute one typed `GameAction` with CR `601.2f`/`605`/`734.1` validation, returning new snapshot, event log, and SBA/trigger trace | `ef-mtg-rules`, `ef-mtg-subgames` |
| 4 | `explain_layers` | `ef-cli layers <snapshot> <object_id>` | Produce full CR `613.1`–`613.8` audit trace: applied effects per layer/sublayer, dependency edges, cycle-fallback breaks, and final characteristics | `ef-mtg-subgames` |
| 5 | `run_subgame_test` | `ef-cli subgame <scenario_or_json> [--max-depth <n>]` | Run a recursive `CR 730` subgame scenario (including nested *Shahrazad* stress and depth-guard check), verifying card conservation & life halving | `ef-mtg-subgames` |
| 6 | `run_corpus_suite` | `ef-cli corpus [--games <n>] [--seed <u64>] [--scenarios-only]` | Execute the 20 Judge Scenarios and deterministic 120-game corpus, emitting `corpus_hash`, per-format stats, and any invariant violations | `ef-mtg-corpus` |
| 7 | `profile_engine_perf` | `ef-cli perf [--baseline <path>]` | Measure oracle compile, layer solve, subgame push/pop, and 120-game corpus latency + allocations; compare differentially against `perf-baseline.json` | `ef-mtg-corpus` |
| 8 | `verify_ci_gate` | `ef-cli verify [--baseline <path>]` | Run full headless gate (26 showcase cards + 20 Judge Scenarios + 120-game corpus + `corpus_hash` lock + `perf-baseline.json` ratchet) with deterministic exit code | `ef-cli` / `ef-mtg-corpus` |

#### Input & Output Schemas (JSON-RPC 2.0 `tools/call`)

```json
// 1. lookup_cr_rule
// input:  { "query": "613.8b", "include_examples": true, "limit": 10 }
// output: { "edition": "2026-11-06", "matches": [{ "number": "613.8b", "text": "...", "examples": [] }] }

// 2. inspect_game_state
// input:  { "snapshot_json": "{...}", "viewer": { "kind": "seat", "player_id": 1 } | { "kind": "authoritative" } }
// output: { "turn": 4, "phase": "precombat_main", "subgame_depth": 0, "zones": { ... }, "card_count_conservation_ok": true }

// 3. step_simulation
// input:  { "snapshot_json": "{...}", "action": { ... }, "dry_run": false }
// output: { "outcome": "applied" | "rolled_back" | "rejected", "cr_citations": ["601.2f"], "events": [...], "snapshot_json": "{...}" }

// 4. explain_layers
// input:  { "snapshot_json": "{...}", "object_id": 42 }
// output: { "object_id": 42, "steps": [{ "layer": "type", "effect_id": 7, "depends_on": [3], "cycle_broken": false }], "final": { ... } }

// 5. run_subgame_test
// input:  { "scenario_id": "JS-07", "max_depth": 8, "seed": 42 }
// output: { "passed": true, "max_depth_reached": 1, "cards_conserved": true, "parent_life_after": [7, 11], "error": null }

// 6. run_corpus_suite
// input:  { "games": 120, "seed": 1337, "include_judge_scenarios": true, "expected_hash": "a1b2c3d4e5f60718" }
// output: { "passed": true, "games_run": 120, "judge_scenarios_passed": 20, "corpus_hash": "a1b2c3d4e5f60718", "violations": [] }

// 7. profile_engine_perf
// input:  { "baseline_path": "perf-baseline.json", "warmup_runs": 2, "measured_runs": 5 }
// output: { "within_budget": true, "corpus_120_ms": 310.4, "judge_20_ms": 14.2, "regressions": [] }

// 8. verify_ci_gate
// input:  { "baseline_path": "perf-baseline.json", "expected_corpus_hash": "a1b2c3d4e5f60718" }
// output: { "exit_code": 0, "status": "pass", "showcase_ok": true, "judge_ok": true, "corpus_ok": true, "perf_ok": true }
```

### 4.2 Stdio JSON-RPC 2.0 Framing & Error Codes

`ef-engine-mcp` speaks newline-delimited JSON-RPC 2.0 over `stdin` / `stdout` (diagnostic logs exclusively on `stderr`):

- **Standard JSON-RPC codes:** `-32700` (parse error), `-32600` (invalid request), `-32601` (unknown tool/method), `-32602` (invalid params — schema mismatch, unknown enum variant, out-of-range `max_depth`), `-32603` (internal engine error).
- **Domain error mapping:** Rules rejections (illegal cast, `MaxDepthExceeded`, `RollbackTriggered`) are returned as **structured tool results** with typed `code` / `cr_citations` rather than transport failures, keeping MCP sessions intact during interactive debugging.
- **No stdout pollution:** Every byte on `stdout` is a valid JSON-RPC 2.0 response frame.

### 4.3 Debugging Workflows

1. **Triage a rules ruling:** Call `lookup_cr_rule` on the cited rule -> load or construct the failing snapshot -> run `explain_layers` on the contested `ObjectId` to inspect dependency edges and any `cycle_broken: true` timestamp fallbacks.
2. **Bisect a `corpus_hash` mismatch:** Run `run_corpus_suite` with `expected_hash` -> identify the lowest `game_index` whose per-game digest diverges -> extract its `(format, seed)` -> step deterministically with `step_simulation` (`dry_run: true` to probe alternate choices without mutating state).
3. **Verify hidden-information redaction:** Call `inspect_game_state` twice on the same face-down/hand snapshot—once with `{ "kind": "authoritative" }` and once per seat—asserting zero leaked `CardDefId` values.
4. **Catch performance regressions locally:** Run `ef-cli verify --baseline perf-baseline.json` before pushing; inspect `regressions[]` for exact offending metric, baseline, and delta percentage.

### 4.4 `perf-baseline.json` Regression Ratchet

Aligned with schema version `1.0` in [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md), the headless engine extends the checked-in baseline with MTG engine ratchet fields:

```json
{
  "schema_version": "1.0",
  "hardware_tier": "ci_linux_x86_64",
  "engine_metrics": {
    "showcase_26_cards_ms": { "baseline": 20.0, "max_allowed": 50.0 },
    "judge_20_scenarios_ms": { "baseline": 25.0, "max_allowed": 50.0 },
    "corpus_120_games_ms": { "baseline": 420.0, "max_allowed": 1000.0 },
    "tier0_soak_1000_games_ms": { "baseline": 1650.0, "max_allowed": 2000.0 },
    "oracle_compile_1000_cards_ms": { "baseline": 120.0, "max_allowed": 250.0 },
    "layer_eval_p95_us": { "baseline": 45.0, "max_allowed": 100.0 },
    "subgame_push_pop_p95_us": { "baseline": 120.0, "max_allowed": 250.0 }
  },
  "corpus_lock": {
    "games": 120,
    "seed": 1337,
    "expected_hash": "<pinned-16-hex-fnv1a>"
  },
  "oracle_ratchet": {
    "min_tier_a_structural_pct": 100.0,
    "min_tier_b_keyword_pct": 95.0,
    "min_tier_c_executable_ir_pct": 60.0
  },
  "max_regression_pct": 10.0,
  "steady_state_hot_loop_allocs": 0
}
```

### 4.5 CI Gate Exit Contract

`ef-cli verify` and `verify_ci_gate` share one deterministic exit-code table matching `docs/ci/budgets.json` fail-closed policy:

| Exit Code | Status | Meaning |
| --- | --- | --- |
| `0` | `pass` | All showcase cards, 20 Judge Scenarios, 120-game corpus, `corpus_hash`, oracle ratchet, and perf budgets passed |
| `1` | `rules_or_invariant_failure` | One or more Judge Scenarios, showcase assertions, or corpus invariants failed |
| `2` | `corpus_hash_mismatch` | Zero panics/violations, but computed FNV-1a `corpus_hash` differs from pinned baseline |
| `3` | `perf_or_ratchet_regression` | Latency exceeded `max_allowed` / `max_regression_pct`, or `OracleIr` coverage regressed below ratchet floor |
| `4` | `input_or_io_error` | Missing/malformed snapshot, invalid baseline JSON, or CLI flag error |

---

## 5. Formal Verification & Performance Targets

High-leverage pure-Rust kernels in `ef-mtg-oracle`, `ef-mtg-subgames`, and `ef-mtg-corpus` map directly to the workspace verification toolkit (matching the discipline defined in [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md)):

### 5.1 Formal Verification Matrix

| Tool | Targeted Subsystems | Proven Invariants |
| --- | --- | --- |
| **`Kani`** (`zero kani::assume`) | Cost/mana math (`CR 601.2f`), *Trinisphere* floor, `CR 903.8` Commander tax, `CR 730` subgame depth & life-halving math, `Fnv1a` hashing | Zero integer overflow, zero panic, `locked_mv >= 3` under active *Trinisphere*, `0 <= life_loss <= life` with exact round-up `(life.max(0) + 1) / 2`, `depth <= max_depth` always enforced, deterministic error return on unpayable costs |
| **`Verus`** | Card-zone conservation across moves/merges/subgames, `CR 613.8` dependency scheduler, `CR 614.5` replacement loop | **Inductive multiset conservation:** for every `GameState` transition (zone move, *Mutate* merge/unmerge, `push_subgame`/`pop_subgame`), `forall card_id: count_across_all_frames(card_id)` is invariant (tokens excluded on zone departure per `CR 704.5d`); **Termination:** `CR 613.8` strictly decreases unapplied count each step; `CR 614.5` visited set strictly grows toward finite `|E|` |
| **`Miri`** (`-Zmiri-tree-borrows -Zmiri-strict-provenance`, leak detection ON) | Pure-Rust graph/state structures in `ef-mtg-oracle`, `ef-mtg-subgames`, `ef-mtg-corpus`, and `serde_json` snapshot round-trips | Zero undefined behavior, strict provenance compliance, zero aliasing violations, and **zero leaked allocations** across nested subgame push/pop and rollback paths |

*Verification scope:* All harnesses compile and execute at Tier 0 with zero GPU, windowing, or network mocks.

### 5.2 Performance & CI Time Budgets

All headless engine checks execute inside the `rust-native` (`240 s`) and `lightweight` (`90 s`) job envelopes from `docs/ci/budgets.json`:

| Workload | Target Budget | Hard CI Cap | Allocation / Determinism Rule |
| --- | --- | --- | --- |
| **26 Wild Showcase Cards** (`ef-mtg-oracle`) | `<= 20 ms` | `50 ms` | Zero panics, deterministic IR output |
| **20 Executable Judge Scenarios** (`ef-mtg-corpus`) | `<= 25 ms` | `50 ms` | Bit-exact pass/fail against CR assertions |
| **120-Game Simulated Corpus** (`ef-mtg-corpus`) | `<= 420 ms` | `1,000 ms` | Repeatable 64-bit FNV-1a `corpus_hash` |
| **1,000-Game Deterministic Soak** (`ef-qa-soak`) | `<= 1,650 ms` | `2,000 ms` | Zero panics, zero leaks, snapshot parity |
| **Offline `OracleIr` Compile (1,000 cards)** | `<= 120 ms` | `250 ms` | Zero silent drops, monotonic coverage ratchet |
| **Single-Object `CR 613.8` Layer Solve (p95)** | `<= 45 us` | `100 us` | Zero steady-state heap churn on cached queries |
| **Subgame Push + Unwind Cycle (p95)** | `<= 120 us` | `250 us` | Exact card conservation across all frames |
| **MCP Tool Call Overhead (`ef-engine-mcp` p95)** | `<= 2 ms` *(excluding corpus)* | `5 ms` | Strict NDJSON framing, zero `stdout` leaks |

All workspace verification commands run strictly offline:

```sh
cargo fmt -- --check
cargo clippy -p ef-mtg-oracle -p ef-mtg-subgames -p ef-mtg-corpus --all-targets --offline -- -D warnings
cargo test -p ef-mtg-oracle -p ef-mtg-subgames -p ef-mtg-corpus --offline
```
