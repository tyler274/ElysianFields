# Tutorial, Onboarding & Player Guidance Specification

Clean-room design specification for new-player onboarding, explainable rules assistance, adaptive coaching, and multiplayer Commander social clarity across **Elysian Fields**. All guidance logic executes inside the headless pure-Rust crate `ef-mtg-tutorial` (backed by `ef-mtg-cr` and `ef-mtg-rules`, with zero `bevy_render`, `wgpu`, audio-backend, or OS dependencies) and integrates seamlessly with single-player story encounters and 4-player Commander pods orchestrated by `ef-story-duel`.

---

## 1. Design Philosophy

Elysian Fields treats four goals as one inseparable P0 core pillar:

1. **Enjoyable single-player story** — Every onboarding moment lives inside playable encounters and dialogue beats rather than a detached rulebook or sterile slideshow.
2. **Multiplayer Commander** — Players learn real 4-seat politics, APNAP turn order, command-zone tax, and threat tracking directly from the same UI used in live pods.
3. **Full rules engine simulation** — Tutorials run on the exact deterministic MTG + Commander kernel (`ef-mtg-rules`) validated against the checked-in official Comprehensive Rules (`assets/rules/MagicCompRules-20261106.txt`). Onboarding never teaches a simplified fake ruleset that breaks once a player enters a real match.
4. **Gentle, live-switchable hand-holding** — Brand-new players feel confident from Turn 1 through clear visual cues, plain-language explanations, and safe misclick recovery, while veterans can trim coaching down to zero clutter at any moment without restarting a match.

### Separation of Responsibilities

| Crate / Layer | Role in Onboarding | Dependencies |
| --- | --- | --- |
| `ef-mtg-cr` | Authoritative lookup for `RuleNumber` citations, glossary entries, and keyword definitions (`701`/`702`) | Pure Rust (zero GPU/OS) |
| `ef-mtg-rules` | Deterministic `GameState`, legality checks, mana/stack/combat evaluation, and `CheckpointStack` snapshot serialization | `ef-mtg-cr`, pure Rust |
| `ef-mtg-tutorial` | `GuidanceLevel` policy, 5-lesson curriculum state machine, hesitation detector, mastery tracker, explainable rejection cards, and typed coaching directives (`voice_cue_id`, highlight targets) | `ef-mtg-cr`, `ef-mtg-rules`, pure Rust |
| `ef-story-duel` | Act 0–Act N story encounter catalog, 4-player Commander pod orchestrator, deterministic bot AI, and tutorial-to-story progression hooks | `ef-mtg-rules`, `ef-stage3d-core`, pure Rust |
| Presentation Client | Renders highlight pulses, preview arrows, explanation cards, `CheckpointStack` undo button, APNAP ring, `AccessKit` announcements, and optional voiced coach playback | Reads redacted view + guidance directives; never mutates rules truth |

---

## 2. Live-Switchable `GuidanceLevel` Tiers

Players select one of four exhaustive `GuidanceLevel` tiers from the pause overlay, top-bar coach icon, or keyboard shortcut. Changing tiers takes effect **immediately mid-match** on the next projected view without restarting the duel, resetting turn state, or rewriting the command replay log.

| Capability | `HandHeld` | `ContextualHints` | `CoachOnDemand` | `Experienced` |
| --- | --- | --- | --- | --- |
| Suggested play / step highlight pulse | Always on for next legal learning step | Only on newly encountered mechanics or hesitation | Only when player presses **Ask Coach** | Off |
| Auto-tap mana preview & manual override | On by default, amber-gold highlights | On by default | On by default | On (overrideable, zero tutorial callout) |
| "Why can't I cast this?" CR card | Auto-expands on illegal attempt | Shows compact pill; expandable | On click / hover help icon | Compact CR badge on click |
| Stack resolution preview arrow | Always on with numbered LIFO step badges | On when stack depth `>= 2` or foreign response | On hover / toggle | Minimal target tether |
| Combat damage preview breakdown | Full breakdown + lethal/rollover icons | Shows lethal, Trample rollover, and Commander deltas | On hover over blocking lane | Compact P/T & lethal pips only |
| Hesitation detection & nudges | Gentle pulse + hint + optional `voice_cue_id` | Scales down as mastery streak rises | Disabled unless player requests help | Off |
| Voiced coach callouts | Enabled (respects audio/subtitle prefs) | Brief cues on unfamiliar rules only | Only on manual **Ask Coach** click | Off |
| Safe Rewind (`CheckpointStack`) | Available in story/tutorial/practice | Available in story/tutorial/practice | Available in story/tutorial/practice | Available in story/tutorial/practice |
| Priority stops default | Friendly guided stops at key phases | Smart stops matching playable instants | Player-configured stops | Full competitive stop / Full Control rules |

> **Player Agency Guarantee:** Mastery streaks calm visual pulsing and shorten hint frequency inside `ContextualHints` and `CoachOnDemand`, but the director **never forces removal of `HandHeld`**. A player who enjoys warm, explicit signposting may keep `HandHeld` permanently.

---

## 3. Explainable Rules UI

Every assistance widget derives deterministically from the authoritative rules engine and official `RuleNumber` citations—never from hand-authored guesses or regex-parsed English text.

### 3.1 "Why Can't I Cast This?" Plain-Language Cards

Whenever a player hovers, drags, or attempts an illegal land play, spell cast, attacker declaration, or command-zone cast, `ef-mtg-rules` returns a typed legality rejection that `ef-mtg-tutorial` maps into a plain-language card citing the exact Comprehensive Rules entry:

| Situation | Example Plain-Language Message | Cited Rule |
| --- | --- | --- |
| Second land drop in a normal turn | "You already played your one land this turn. Wait until your next turn, or use an effect that grants an extra land drop." | `CR 305.2` |
| Unpaid mana, missing target, or wrong timing window | "You can't cast this spell right now: you need 1 more blue mana (or wait until a legal timing step with a valid target)." | `CR 601.2` |
| Attacking with summoning sickness, tapped creature, or violated restriction | "This creature can't declare an attack because it hasn't been under your control since the start of your turn." | `CR 508.1` |
| Casting a commander without enough mana for escalating tax | "This is your 2nd time casting your commander from the command zone, so it costs an extra {2} commander tax." | `CR 903.8` |

Each card renders:
1. A single-sentence **what happened** summary.
2. One concrete **what you can do next** action (e.g., highlight an untapped mana source, switch to a valid target, or pass to the next step).
3. An expandable **Official Rule** drawer displaying the exact `ef-mtg-cr` entry and example block for curious players.

### 3.2 Auto-Tap Mana Preview

Before a player commits to a spell or activated ability:
- A pure read-only copy of the player's visible `ManaPool` and untapped mana sources computes the proposed tap plan.
- Proposed lands and mana artifacts glow amber-gold with floating mana pips showing what will be spent and what remains open for responses (e.g., keeping an untapped source available for an instant).
- Players may tap or untap individual sources manually at any time to override the suggestion before confirming.

### 3.3 Stack Resolution Preview Arrow

When one or more spells or abilities occupy the stack:
- A vertical LIFO stack rail highlights the **next item to resolve** at the top with a directional **resolution preview arrow** pointing toward its chosen target(s) or affected zone.
- Numeric badges clarify resolution order (`1` resolves first, `2` resolves second) so new players intuitively grasp "last in, first out" before pressing **Resolve** or **Pass Priority**.
- Hovering a queued stack item previews its predicted outcome (e.g., target damage, toughness counter reduction, or counterspell negation) without mutating authoritative state.

### 3.4 Combat Damage Preview

During Declare Attackers and Declare Blockers, each combat lane renders an inline damage preview computed by the same rules math used during combat resolution:
- **First Strike (`CR 702.7b`)**: Splits the preview into two ordered mini-badges (`Step 1` vs. `Step 2`), showing whether a blocker is destroyed before it can strike back.
- **Deathtouch (`CR 702.2b`)**: Marks any assigned `>= 1` damage from a deathtouch source as lethal regardless of high toughness.
- **Trample (`CR 702.19b`)**: Displays lethal damage assigned to each blocker followed by a rollover arrow showing exact excess damage reaching the defending player, planeswalker, or battle.
- **Lifelink (`CR 702.15a`)**: Displays the projected life total gain delta beside the controller's life badge.
- **Commander Damage (`CR 903.10a`)**: Shows the updated per-commander running tally toward the `21`-damage lethal threshold directly on the defending seat preview.

### 3.5 Story/Tutorial Safe Rewind (`CheckpointStack`)

Misclicks should teach, never punish a newcomer into conceding a match.

- `ef-mtg-rules` supports deterministic JSON snapshots (`to_snapshot_json` / `from_snapshot_json`).
- `ef-mtg-tutorial` maintains a bounded `CheckpointStack` capturing safe decision boundaries (start of main phase, before mana payment, before declaring attackers/blockers, before resolving a stack item).
- Clicking **Undo / Rewind** pops the latest checkpoint, restores `GameState` deterministically, and posts a friendly explanation note (e.g., *"Rewound to Declare Blockers — try pairing your First Strike defender against the larger attacker."*).

> **Multiplayer & Fairness Boundary:** `CheckpointStack` is strictly enabled in **single-player story**, **tutorial lessons**, and **opt-in solo/practice duels**. It is disabled in standard multiplayer Commander pods and competitive queues where rewinding after revealing hidden library draws or opponent responses would compromise fair play.

---

## 4. 5-Lesson Herta Space Station Guided Curriculum

Onboarding unfolds directly inside the playable **Act 0** opener aboard **Herta Space Station** and flows naturally onto the **Lounge Duel Table** inside the **Astral Express Parlor Car** (see [`INSCRYPTION_META_DESIGN.md`](./INSCRYPTION_META_DESIGN.md)). Each lesson is a structured variant of the `LessonId` enum tracked by `ef-mtg-tutorial`, and players may replay any unlocked lesson from the Parlor Car at any time.

```mermaid
flowchart LR
    L1["1. ManaAndCasting\n(Act 0 — Storage Zone)"]
    L2["2. CombatAndBlocking\n(Act 0 — Supply Corridor)"]
    L3["3. InstantsAndTheStack\n(Act 0 — Master Control Deck)"]
    L4["4. CommanderAndPolitics\n(Express Parlor — 4-Seat Table)"]
    L5["5. HsrPathsAndWeaknessBreak\n(Act 0 Finale / First Boss)"]

    L1 --> L2 --> L3 --> L5
    L5 --> L4
```

| Order | `LessonId` | In-World Setting | Core Concepts Practiced | Key CR / Domain Anchors |
| --- | --- | --- | --- | --- |
| 1 | `ManaAndCasting` | Act 0 — Storage Zone skirmish | Playing one land per turn, reading mana symbols, using auto-tap preview, casting a creature or sorcery | `CR 305.2`, `CR 601.2` |
| 2 | `CombatAndBlocking` | Act 0 — Supply Corridor defense | Declaring attackers, assigning blockers, reading First Strike / Deathtouch / Trample / Lifelink previews, trying `CheckpointStack` rewind after a risky block | `CR 508.1`, `CR 702.7b`, `CR 702.2b`, `CR 702.19b`, `CR 702.15a` |
| 3 | `InstantsAndTheStack` | Act 0 — Master Control Deck | Casting instants during an opponent's turn, reading the LIFO stack resolution preview arrow, choosing when to hold or pass priority | `CR 601.2`, LIFO Stack, APNAP Priority |
| 4 | `CommanderAndPolitics` | Astral Express Parlor Car (4-seat lounge game) | Casting a commander from the command zone, paying escalating `{2}` commander tax, tracking 21-point commander damage, reading goad cues and table politics | `CR 903.8`, `CR 903.10a`, `CR 701.15a`, `CR 701.38a` |
| 5 | `HsrPathsAndWeaknessBreak` | Act 0 Finale — Space Station elite encounter | Triggering `PathKind` resonance, depleting a white Toughness bar using matching `WeaknessElement` sources, exploiting Weakness Break stun/vulnerable windows, spending **Ultimate Energy** at instant speed | [`HSR_PLANAR_SETS.md`](./HSR_PLANAR_SETS.md) (§2.1–§2.3) |

### Curriculum Pacing & Spoiler Firewall

- **Zero walls of text:** Each lesson introduces at most two new visual elements at a time and rewards completion with a tangible playable card or Parlor Car keepsake.
- **Replayable Lounge Practice:** After clearing Act 0, players can reopen any of the five lessons from the Express Data Bank console with their chosen `GuidanceLevel`.
- **Strict Early-Arc Spoiler Firewall:** All Act 0 and Books 1–4B lesson text, tooltip copy, and voiced coach lines obey the Spoiler Firewall enforced across `docs/game/` and `ef-stage3d-core`. Late-arc frame-narrator identity details never appear in onboarding lessons, tooltips, or voice cues.

---

## 5. Adaptive Hesitation Detection & Voiced Nudges

Silent confusion makes new players churn long before they open a help menu. Inside `ef-mtg-tutorial`, a lightweight deterministic state machine monitors player pacing signals and turns them into gentle, reversible coaching cues:

### 5.1 Signals Observed

- **Decision pause timer:** Elapsed time waiting on the active player's priority window crosses the active `GuidanceLevel` threshold (shorter in `HandHeld`, generous in `ContextualHints`, disabled in `CoachOnDemand` / `Experienced`).
- **Repeated illegal attempts:** Two or more rejected actions of the same legality category within a single turn (for example, repeatedly attempting a second land drop under `CR 305.2`).
- **Selection thrashing:** Repeatedly toggling attacker assignments, mana taps, or cancel/re-target loops without confirming.

### 5.2 Nudge Escalation & Mastery Scaling

1. **Level 1 — Gentle Pulse:** Softly illuminates the suggested legal button, land, target, or preview toggle (no modal blocker, no camera hijack).
2. **Level 2 — Concise Hint Card:** Anchors a single-sentence contextual card beside the relevant UI region with a one-click CR citation drawer.
3. **Level 3 — Optional Voiced Coach Callout:** Emits a typed `voice_cue_id` pointing to a calm, encouraging spoken line routed through the same audio/subtitle bridge used by the Stage3D theater (respecting mute toggles, commercial fail-closed voice licensing profiles, and subtitle display).
4. **Mastery Streak Scaling:** Every clean, unassisted resolution increments that concept's mastery streak counter. Higher streaks widen hesitation timers and lower pulse intensity automatically inside `ContextualHints` and `CoachOnDemand`. As stated in §2, mastery **never forces removal of `HandHeld`**.

### 5.3 Accessibility Parity

Every visual pulse, explanation card, preview arrow, and `voice_cue_id` nudge emits a mirrored semantic event for `AccessKit 0.24.1` and live caption banners. Players using keyboards, screen readers, or muted setups receive the exact same guidance and timing cues as sighted audio users.

---

## 6. Multiplayer Commander Social Assist

Four-player Commander creates rich social moments alongside dense board states. The client pairs authoritative state from `ef-mtg-rules` and `ef-story-duel` with four low-clutter social clarity aids:

- **APNAP Turn-Order Ring:** A circular seat indicator showing exact turn order, the **active player** crest, the **current priority holder** ring, and who still owes a stack response—making Active Player / Non-Active Player ordering unmistakable.
- **Per-Commander 21-Damage Tracker Badges:** Compact color-coded portrait badges mounted beside each seat tallying combat damage dealt by **each individual commander** (`CR 903.10a`), paired with that commander's escalating tax pip (`CR 903.8`). Warnings gently highlight once a tally reaches `14/21` or higher.
- **Politics & Goad Reminders:**
  - **Goaded creatures (`CR 701.15a`)** carry a clean target-exclusion ribbon indicating they must attack if able and cannot attack the goading seat unless no other legal target exists.
  - **Votes (`CR 701.38a`)** render a sequential seat-order voting strip showing who votes next and current tallies.
  - **Table Deal / Reminder Pins:** Optional non-binding cosmetic chips (e.g., temporary truce reminder icon) clearly distinguished from rules-enforced effects so players never confuse politics with CR restrictions.
- **Hover-Inspect Cards:** Hovering or keyboard-focusing any permanent, commander, emblem, stack item, or keyword opens a crisp side-by-side inspect card displaying oracle text, active counters (including Toughness / Ultimate Energy / Stun), plain-language keyword reminders, and a one-key CR rule lookup.

---

## 7. Related Specifications

- [`ARCHITECTURE.md`](./ARCHITECTURE.md) — Layered workspace crates, headless purity rules, and roadmap (`G0`–`G9`).
- [`HSR_PLANAR_SETS.md`](./HSR_PLANAR_SETS.md) — `PathKind` resonance, Toughness & Weakness Break, Ultimate Energy, and planar set definitions.
- [`INSCRYPTION_META_DESIGN.md`](./INSCRYPTION_META_DESIGN.md) — Astral Express Parlor Car hub, cross-medium loop, and strict Spoiler Firewall tiers.
- [`STAGE3D_VTUBER_BRIDGE.md`](./STAGE3D_VTUBER_BRIDGE.md) — `Stage3dAct` v1.0 schema and voiced `audio_cue_id` playback contract.
