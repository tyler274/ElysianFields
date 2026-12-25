# Astral Express Meta-Campaign Design (*Inscryption*-Inspired)

Cross-genre, cross-medium campaign design uniting the **3D Duel Arena** (Magic: The Gathering Commander with Honkai: Star Rail planar mechanics), the **3D Animated Stage Play Theater** (acted narrative cycles driven by `Stage3dAct` v1.0), and the **Astral Express Parlor Car** diegetic 3D hub.

---

## 1. High-Concept Vision

Inspired by the layered, tactile framing of *Inscryption*, the campaign never presents its card game and its story theater as disconnected menu tabs. The player inhabits the **Astral Express Parlor Car** at night between planetary jumps. Around the car sit physical objects that launch, mutate, and comment upon every game mode:

- **The Lounge Duel Table** — Stepping up to the inlaid brass table unfolds a 3D holographic Duel Arena with tactile cards, glass energy counters, physical dice, and Path-aligned ambient lighting.
- **The Observation Window Theater** — Looking into the panoramic rear window drops heavy velvet curtains around the stars and raises the 3D Animated Stage Play proscenium, performing full-cast acted scenes synchronized 1:1 to voiced audio cues.
- **The Express Data Bank Console** — Inspects unlocked card lore, *Dramatis Personae* dossiers, *Ars Arcanum* mechanic primers, and deck lists strictly gated by the active arc's Spoiler Firewall.
- **The Curio Workbench (Deck-Modification Anomalies)** — Alters duel decks in permanent, story-linked ways through physical ritual objects (see §3).
- **The Sealed Archive Terminal** — Houses the dormant, unmounted minigame cartridge slot (see §6).

```mermaid
flowchart LR
    HUB["Astral Express Parlor Car\n(Diegetic 3D Hub)"]
    TABLE["Lounge Duel Table\n(3D Duel Arena — MTG/HSR)"]
    STAGE["Observation Window\n(3D Animated Stage Play Theater)"]
    BENCH["Curio Workbench\n(Deck-Modification Anomalies)"]
    BANK["Data Bank Console\n(Spoiler-Firewalled Lore)"]
    TERM["Sealed Archive Terminal\n(Inactive Cartridge Slot)"]

    HUB --> TABLE
    HUB --> STAGE
    HUB --> BENCH
    HUB --> BANK
    HUB -. "dormant gate" .- TERM
    TABLE -->|"Victory unlocks\nstory beats & curios"| HUB
    STAGE -->|"Act finale unlocks\nboss encounter & card"| HUB
    BENCH -->|"Mutated deck\npersists to campaign"| TABLE
```

---

## 2. Cross-Medium Campaign Loop

Every planetary arc alternates deliberately between **acted theater** and **tactical card combat** so each medium reinforces the stakes of the other:

1. **Act Curtain (Stage Play Theater):** The player watches (or interactively paces) an acted 3D stage scene derived from the arc's adapted novel/act cycle (`*.stage3d.json`). Key locations, motifs, and foreshadowed villains appear directly on the stage.
2. **Table Interlude (Parlor Car):** Returning to the Parlor Car reveals a new physical object on the table—a sealed deck box, a glowing Curio shard, or an ominous hand-drawn boss card placed face-down by the unseen Dealer/Narrator.
3. **Encounter Duel (3D Duel Arena):** The player enters a story-tuned duel encounter matching the narrative climax (e.g., defending Belobog's ramparts, breaking a Lord Ravager's Weakness shield before a Saga timer expires, surviving a 4-player dreamscape pod).
4. **Anomaly Choice (Curio Workbench):** Between duels, the player resolves a diegetic deck-modification event—grafting a Path resonance, splitting a volatile memory card, or accepting a risky Elation bargain.
5. **Phase Finale (Hybrid Boss Duel + Stage Shift):** Mythic boss encounters fuse both mediums: flipping a Boss Phase Saga triggers an immediate dynamic HOYO-MiX stem transition, lighting shift, holographic arena transform, and mid-duel spoken banter via the `Stage3dAct` bridge.

---

## 3. Deck-Modification Anomalies

To preserve replayable tension across a multi-planet campaign without breaking underlying CR legality in competitive/multiplayer modes, anomalies apply exclusively to the **Campaign Deck Instance** (`FormatRules::HsrStoryDuel`) and are tagged as campaign-scoped mutations inside `ef-campaign-core`:

| Anomaly Station | Diegetic Ritual | Gameplay Effect | Narrative Link |
| --- | --- | --- | --- |
| **Light Cone Etcher** | Etches a translucent glyph onto one card frame | Permanently splices a minor Path trigger or reduced mana cost (`-1` generic) onto a creature | Mirrors equipping Light Cones aboard the Express |
| **Stellaron Crucible** | Places a glowing amber vessel over two cards | Fuses one keyword/ability from Card A onto Card B while adding a `Corruption` drawback counter | High-risk power echoing Stellaron disasters |
| **Fuli's Memory Prism** | Reflects a card across two mirrors | Creates an ephemeral foil copy in the campaign deck that enters with a `Memory` counter | Foreshadows Remembrance & Amphoreus cycle themes |
| **Herta's Curio Auction** | Spins a ticking brass metronome | Trades a random rare for a sealed Curio artifact (persistent emblem or command-zone relic) | Captures Simulated Universe gamble cadence |
| **Masked Fool's Bargain** | A laughing mask slides across the baize | Swaps a card's rules text with a secret Elation twist revealed only on its first cast | Plants subtle meta-layer unease before Planarcadia |
| **Sacrificial Ledger** | Tears a corner off an unwanted card | Permanently purges a card from the campaign deck to thin variance before a boss | Reinforces meaningful loss and deck shaping |

> **Multiplayer Boundary:** Campaign anomalies are stripped or segregated from standard `FormatRules::Commander` pods unless every seat explicitly opts into an **Anomaly Pod** rules preset.

---

## 4. Fourth-Wall & Elation Meta-Layer Twists

As the campaign advances from prologue to finale, the framing layer subtly shifts from cozy storybook narrator to self-aware cosmic joke—without violating the early-arc Spoiler Firewall:

- **Tier 1 (Herta Space Station → Jarilo-VI): Diegetic Comfort.** The Parlor Car feels warm, tactile, and straightforward. The off-stage Frame Narrator (`narrator`) delivers crisp, wry commentary during stage plays and occasional dry remarks on catastrophic misplays. No fourth-wall breakage reveals the narrator's true identity.
- **Tier 2 (Xianzhou Luofu → Penacony): Subtle Seams.** Small impossibilities appear inside the Parlor Car: a card sleeve reflects a scene from an act the player has not watched yet; a Dreamscape encounter lets an opponent briefly rearrange the camera angle or whisper over the music track; the stack rail momentarily displays a fake spell titled *Wait—No* before laughing itself off the stack.
- **Tier 3 (Amphoreus): Memory Loops & Frame Cracks.** Completed card losses leave faint chalk marks on the tabletop across resets. Certain `Memory`-counter cards remember prior duel choices made in earlier acts. The Observation Window theater and Duel Table begin bleeding particles into each other when a cycle flips.
- **Tier 4 (Planarcadia): Full Elation Inversion.** The fourth wall lifts deliberately as the story reaches its climax. The Frame Narrator steps directly onto the duel side of the table, plays meta-rule permanents (e.g., swapping seating order, temporarily flipping the camera behind the proscenium, changing a visible stop icon into a confetti burst), and confronts the player with the reveal withheld throughout Books 1–4B.

---

## 5. Planetary Arc Progression & Strict Spoiler Firewall

Every playable deck, stage act, and Data Bank entry is indexed by `volume_id` and gated by a monotonic **Spoiler Firewall** (`valid_from` / `min_book`) enforced both at build time and at runtime inside `ef-stage3d-core::check_spoiler_firewall`.

| Campaign Act | Planetary Set | Story Cycle Scope | Trailblazer Archetype | Firewall Tier |
| --- | --- | --- | --- | --- |
| **Prologue** | `Herta Space Station` | Introductory arc (1-act prologue + tutorial duel) | Destruction (starter) | **Strict** (no late-arc narrator identity) |
| **Book 1** | `Jarilo-VI` | 5-Act Play Cycle + 5 Story Duels | Preservation unlock | **Strict** (no late-arc narrator identity) |
| **Book 2** | `Xianzhou Luofu` | 5-Act Play Cycle + 5 Story Duels | Destruction/Preservation flex + Hunt/Abundance allies | **Strict** (no late-arc narrator identity) |
| **Book 3** | `Penacony` | 5-Act Play Cycle + Dreamscape Commander Pod | Harmony unlock | **Strict** (no late-arc narrator identity) |
| **Books 4A–4B** | `Amphoreus` | Two 5-Act Play Cycles + Cycle-Loop Duels | Remembrance unlock | **Strict** (zero early leak of late-arc identity) |
| **Books 5A–5B** | `Planarcadia` | Two 5-Act Play Cycles + Meta-Finale | Full Modal Commander Cycle | **Unlocked** (late-arc reveal permitted in-story) |

### Firewall Enforcement Rules

1. **Zero early identity leaks.** For all early volumes (`book-01`, `book-02`, `book-03`, `book-04a`, `book-04b`, and companion novellas `n1-*`–`n4-*`, `nc*`), neither narrative prose, subtitles, *Dramatis Personae* cards, Data Bank tooltips, nor card flavor text may expose the v4.x late-arc frame-narrator name or self-identification.
2. **Fail-closed runtime check.** Loading an early-arc `Stage3dAct` manifest or card pack runs `check_spoiler_firewall` before opening the curtain; any leak halts presentation with a typed validation error rather than silently rendering spoiled text.
3. **Progressive unlocks.** Re-inspecting an earlier planetary deck in the Data Bank after finishing `Books 5A–5B` reveals optional *Director's Marginalia* annotations on a separate toggle, keeping first-time replay and clean exports 100% spoiler-safe.

---

## 6. Dormant Clinic Minigame Cartridge Slot

Inside the Parlor Car sits a dusty **Sealed Archive Terminal** resembling an antique brass disk reader labeled *Diagnostic Cartridge — Offline*.

- **In-Universe Role:** Flavorful nod to the wider Elysian Fields suite (the clinical tools maintained separately in this repository), rendered purely as an atmospheric, locked prop in the base game build.
- **Architectural Safety:** The terminal holds **zero** runtime links to `ef-clinic-*`, `ef-mobile-*`, or clinical persistence crates. It displays only a static "No cartridge mounted" indicator unless a future standalone launcher explicitly supplies an isolated external process route behind an opt-in feature flag.
- **Data Separation:** No clinical accounts, credentials, session tokens, or health records are ever read by, cached in, or bundled with the game client or save file.
