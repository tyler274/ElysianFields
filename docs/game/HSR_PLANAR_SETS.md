# Honkai: Star Rail Planar Sets & Extended MTG Mechanics

Clean-room specification for the **Honkai: Star Rail** mechanical extensions layered atop the official Magic: The Gathering Comprehensive Rules (`assets/rules/MagicCompRules-20261106.txt`, effective November 6, 2026), together with the six planned planetary card sets and the typed Effect AST contract.

---

## 1. Design Principles

1. **Additive, CR-respecting extensions.** Every new mechanic compiles down to existing CR concepts—supertypes (CR 205.4), counters (CR 122), Saga/transforming double-faced permanents (CR 714 / CR 712), activated/triggered abilities (CR 602 / CR 603), and state-based actions (CR 704.5). Standard Commander legality and core turn timing remain intact.
2. **Typed Effect AST, zero string-spliced scripts.** Card rules text is a display projection generated from strongly typed Rust AST nodes inside `ef-mtg-rules` / `ef-mtg-effects`. Engines never parse English oracle prose at runtime or splice SQL/script strings to resolve abilities.
3. **Clean-room card design.** All card names, templates, stats, mana curves, and rules implementations are authored cleanly inside this repository from first principles—never copied from external rules engines.

---

## 2. Extended MTG Mechanics

### 2.1 Paths (Supertype & Resonance)

Each major faction/philosophical Path is modeled as an explicit typed `PathKind` enum (`Destruction`, `Hunt`, `Erudition`, `Harmony`, `Nihility`, `Preservation`, `Abundance`, `Remembrance`, `Elation`) attached as a card supertype/trait:

- **Deck Identity Signal:** Paths complement `ColorIdentity` (CR 903.4) without replacing it. A card's Path governs tribal/faction synergies while its color identity strictly constrains Commander deckbuilding.
- **Path Resonance (Threshold Mechanic):** Permanents carrying `Resonance N` unlock enhanced effects when you control `N` or more permanents sharing that `PathKind`. Evaluated deterministically in the continuous-effects layer pipeline (CR 613).

| `PathKind` | Primary Color Pair Affinity | Core Mechanical Signature |
| --- | --- | --- |
| `Destruction` | Red / Black (Rakdos) | High-tempo self-risk, splash damage, comeback triggers at low life |
| `Hunt` | White / Red (Boros) or Blue / Red | Focused single-target removal, speed/extra combat steps, crit counters |
| `Erudition` | Blue / Red (Izzet) | Area-of-effect damage, card draw engines, stack interaction |
| `Harmony` | Green / White (Selesnya) | Go-wide buffs, break-effect amplification, untap/tempo choreography |
| `Nihility` | Black / Blue (Dimir) | Attrition, damage-over-time counters, stat reduction, exile drains |
| `Preservation` | White / Blue (Azorius) | Shield counters, Ward, redirect/absorb barriers, artifact fortifications |
| `Abundance` | Green / Black (Golgari) | Regeneration, life gain loops, max-life scaling, recursion |
| `Remembrance` | Blue / White (Azorius) | Stasis/freeze counters, memory copies, graveyard/exile flashbacks |
| `Elation` | Red / Blue / Chaos | Coin/wheel surprises, copy/redirect stack tricks, meta-rule twists |

### 2.2 Toughness & Weakness Break

Elite enemies, bosses, and select defenders enter with typed **Weakness Break** shields represented as structured counters (`WeaknessElement`: `Physical`, `Fire`, `Ice`, `Lightning`, `Wind`, `Quantum`, `Imaginary`):

- **Toughness Bar:** `Toughness(u8)` counters tracked on `PermanentState.counters` (separate from creature combat toughness `P/T` to avoid CR confusion; displayed diegetically as a glowing white bar above the card frame).
- **Reduction Trigger:** Whenever a source matching one of the permanent's listed `WeaknessElement` traits deals damage to it (or applies an element-tagged Break effect), remove toughness counters equal to the source's typed `BreakPower`.
- **Weakness Break Event:** When a permanent's toughness counter count transitions from `> 0` to `0`, the rules kernel queues a **Break** triggered ability (CR 603):
  1. Tap and place a **Stun counter** on the permanent (skipping its next untap step, CR 122.1d).
  2. Apply an element-typed secondary penalty (e.g., `Ice` adds a freeze delay, `Quantum` delays an extra stack turn, `Fire`/`Physical` deals bonus Break damage).
  3. Apply a **Vulnerable** continuous modifier (`+X` damage taken from all sources) until the permanent recovers its toughness bar at the end of its controller's next turn.
- **Audio/VFX Hook:** Emits a typed `CombatVfxEvent::WeaknessBreak { target, element }` to the client for glass-shatter VFX, brief hitstop, and chime feedback.

### 2.3 Ultimate Energy

Characters with signature abilities carry an **Ultimate Energy** gauge tracked as `EnergyCounter` state scoped to the permanent (`current: u16`, `threshold: u16`):

- **Charge Sources:** Creatures gain energy from entering the battlefield, attacking, resolving Path-aligned spells, dealing elemental hits, or triggering skill abilities.
- **Instant-Speed Ultimate Activation:** Once `current >= threshold`, the permanent's **Ultimate** activated ability may be activated **any time the controller has priority** (CR 117.1b / CR 602.2)—even on an opponent's turn or in response to a spell on the stack—by paying `SpendUltimate(threshold)`.
- **Presentation Parity:** On the 3D Duel Arena, charged Ultimate portraits glow and pulse softly with a diegetic radial arc. Activating an Ultimate triggers a brief holographic cut-in camera push (`CameraShot::DramaticPush`) and an optional voiced battle line via `audio_cue_id`.

### 2.4 Boss Phase Sagas & Transforms

Mythic encounters and arc antagonists use **Boss Phase Sagas / Double-Faced Transforms** built on CR 712 (Double-Faced Cards) and CR 714 (Sagas):

- **Phase Escalation:** When a boss reaches its final Saga lore counter or hits a life/damage threshold (e.g., `<= 0` Phase I HP with an active phase-transition replacement effect per CR 614), it exiles and returns transformed (or advances to Phase II / Phase III) rather than dying immediately.
- **Typed Audio Transition Cue:** Every phase flip emits a structured `SoundEvent { cue_type: SoundCueType::BossPhase, phase: Some(n), track_id, ... }` consumed identically by both the 3D Duel Arena and the Stage3D Theater, ensuring the boss's HOYO-MiX musical stem drops straight into the next movement seamlessly.
- **Arena Shift:** Phase transforms also notify the arena lighting controller (`lighting_mood` transition) and spawn a fresh Toughness bar with updated weakness icons.

### 2.5 Trailblazer Commander Cycle

The canonical protagonist (**Stelle**, with an optional display-variant compile toggle for Caelus without changing card IDs or mechanics) leads an evolving cycle of **Trailblazer Commanders** across the campaign:

- **Single Canonical Identity Slot:** Each Trailblazer card shares a typed `CommanderArchetype` trait and evolves its color identity and Path as the player unlocks planetary arcs.
- **Modal / Bicolor Flexibility:** Players may slot one unlocked Trailblazer aspect as their deck's designated Commander or flip between unlocked Path Aspects via a campaign loadout selector before queuing.
- **Progression Arc:**
  - *Destruction* (`R/B` — Herta Space Station starter)
  - *Preservation* (`W/U` — Jarilo-VI unlock)
  - *Harmony* (`G/W` — Penacony unlock)
  - *Remembrance* (`U/W` — Amphoreus unlock)
  - *Modal Trailblazer* (5-color-identity capstone option unlocked post-campaign with strict Commander color-identity declaration chosen before game start).

---

## 3. Planned Planetary Card Sets (6 Sets)

| # | Set Name | Set Type & Target Size | Core Paths & Themes | Signature Mechanics |
| --- | --- | --- | --- | --- |
| 1 | **`Herta Space Station`** | Introductory Prologue Deck (100-card Commander starter + 40-card tutorial pair) | `Erudition`, `Destruction`, `Preservation` | Gentle onboarding to Toughness/Break, Ultimate Energy, and Curio artifacts |
| 2 | **`Jarilo-VI`** | Full Planar Set (~160 cards + 2 precons) | `Preservation`, `Destruction`, `Nihility` | Ice/Freeze counters, fortification tokens, geomarrow mana ramps, Belobog rampart defense, *Cocolia* 2-phase Boss Transform |
| 3 | **`Xianzhou Luofu`** | Full Planar Set (~180 cards + 2 precons) | `Hunt`, `Abundance`, `Destruction` | *Mara-Struck* transformation counters (power surge vs. self-erosion), follow-up attack chains, Spirit-Beast tokens, *Phantylia* multi-phase Boss Saga |
| 4 | **`Penacony`** | **250-card Commander Draft Set** (designed for 4-player pod drafts) | `Harmony`, `Nihility`, `Elation`, `Destruction` | Allied-pair designated commanders (see §3.1), *Dreamscape* dual-faced layers (Golden Hour / Memory Zone), Break-effect payoffs, *Sunday* 3-phase choir Boss Saga |
| 5 | **`Amphoreus`** | Full Planar Set (~190 cards + 2 precons) | `Remembrance`, `Erudition`, `Destruction` | *Chrysos Heirs* legendary cycle, recurring *Flame-Chase* Saga loops, `Memory` counters that persist across graveyard/exile bounces, Time-tide phase resets |
| 6 | **`Planarcadia`** | Finale Meta-Set (~150 cards + Finale Encounter Deck) | `Elation` + Cross-Path Convergence | Fourth-wall stack tricks, seating/priority swaps, stage-twist enchantments, *Aha / Late-Arc Reveal* finale (strictly gated outside Books 1–4B!) |

### 3.1 `Penacony` 250-Card Commander Draft Blueprint

Modeled for repeatable 4-player pod drafts (3 × 20-card packs per drafter, 2 picks per pack, 60-card drafted Commander decks):

- **Card Slot Distribution (250 unique cards):**
  - `10` **Allied-Pair Designated Commanders** (one primary + one background/companion synergy per 2-color pair, ensuring every drafted pair has viable synergy immediately).
  - `10` **Tri-Color / Face Mythic Commanders** (headline dreamscape factions: Family, Astral Express, Stellaron Hunters, Masked Fools, Galaxy Rangers).
  - `50` **Common/Uncommon Draft Staples** per core archetype bucket (`125` mono-color core cards evenly balanced across W/U/B/R/G).
  - `45` **Dreamscape Artifacts & Light Cones** (color-agnostic fixing, mana rocks, Curios, and Break enhancers).
  - `35` **Lands & Fixing** (dual Dreamscape gates, fetchable planar lands, utility venues).
  - `25` **Sagas, Boss Encounters & Event Instants** (including *Golden Hour* / *Reverie* transforms).
- **Special Draft Rule:** Any mono-color legendary drafted may partner with a matching allied-pair **Dreamscape Companion** emblem card if both sit in the same `PathKind` resonance band, reducing dead-draft seats.

---

## 4. Strict Typed Effect AST Boundary

Every card's mechanical behavior is authored as structured data compiling into a closed Rust `Effect` enum—never arbitrary scripts, dynamic eval, or regex-parsed English text:

```rust
pub enum Effect {
    DealDamage {
        target: TargetSpec,
        amount: ValueExpr,
        element: Option<WeaknessElement>,
        break_power: u8,
    },
    GainUltimateEnergy {
        target: TargetSpec,
        amount: ValueExpr,
    },
    AddCounter {
        target: TargetSpec,
        kind: CounterKind,
        amount: ValueExpr,
    },
    TransformBossPhase {
        source: ObjectRef,
        next_phase: u8,
        boss_phase_cue: Option<String>,
    },
    DrawCards {
        player: PlayerRef,
        count: ValueExpr,
    },
    CreateToken {
        controller: PlayerRef,
        token: TokenDefId,
        count: ValueExpr,
    },
    ApplyContinuous {
        layer: Layer, // CR 613.1 layers 1..=7
        modifier: StatOrAbilityMod,
        duration: Duration,
    },
    Sequence(Vec<Effect>),
    Conditional {
        predicate: Condition,
        then_effect: Box<Effect>,
        else_effect: Option<Box<Effect>>,
    },
}
```

### Invariants Enforced at Compile & Load Time

1. **Exhaustive Evaluation:** The rules engine handles every `Effect` variant exhaustively—zero wildcard fallback arms.
2. **Generated Text Only:** Player-facing oracle text is rendered deterministically from the AST (supporting future localization keys without mutating rules behavior).
3. **Static Legality Validation:** `ef-mtg-rules` verifies target arity, CR 613 layer validity, `WeaknessElement` coverage, and Spoiler Firewall compliance before any set manifest enters a build.
4. **No Side-Channel Strings:** Audio cues (`boss_phase_cue`), VFX tags, and `audio_cue_id` references travel in typed metadata fields separate from rules resolution so headless tests and servers execute identically with audio/rendering completely disabled.
