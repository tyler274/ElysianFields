# Arena UX, Rules Parity, and Animated 3D Board Specification

This specification defines the authoritative contract for achieving **MTG Arena–grade gameplay and UX parity** while **going beyond Arena** through animated 3D hero characters rising off card slabs, extreme combo/token board-state readability, and adaptive 3–6 player Commander ergonomics.

It bridges the pure-Rust headless domain crates (`ef-mtg-rules`, `ef-mtg-deckbuilder`, `ef-arena-ux`, `ef-arena-table-ux`, `ef-match-controller`) with the existing 3D asset/animation crates (`ef-rig-anim`, `ef-cloth-hair-sim`, `ef-vfx-summon`, `ef-card-assets`, `ef-tabletop-3d`) and the target Bevy `0.20.1` presentation runtime (`ef-bevy-table-3d`).

> **Scope & Design Invariant**: Every layout, cluster, budget, arrow, phase-strip, and inspection payload is computed **deterministically in pure Rust** without `bevy_render` or `wgpu` dependencies so host tests, `wasm32` clients, `AccessKit 0.24.1` accessibility trees, and headless replay diffs share a single source of truth.

---

## 1. Architecture & Crate Contract

```mermaid
flowchart TD
    Rules["ef-mtg-rules (CR 100-903 kernel)"] --> Match["ef-match-controller (turn, mulligan, sideboard, conceded cleanup)"]
    Deck["ef-mtg-deckbuilder (parser, filter, wildcards, mulligan, sideboard)"] --> Match
    ArenaUx["ef-arena-ux (auto-tapper, priority stops, tooltips, previews)"] --> TableUx["ef-arena-table-ux (headless frame snapshot)"]
    Rules --> TableUx
    Match --> TableUx
    TableUx --> Frame["ArenaTableLayoutFrame (serde snapshot)"]
    Frame --> Runtime["ef-bevy-table-3d (target Bevy 0.20.1 runtime)"]
    Frame --> A11y["AccessKit 0.24.1 semantic UI tree"]
    Tabletop["ef-tabletop-3d (Avian 0.8.0 card slabs & hand fan)"] --> Runtime
    Rig["ef-rig-anim (19-bone VRM FK & blend tree)"] --> Runtime
    Cloth["ef-cloth-hair-sim (120 Hz XPBD hair/cloth/hosiery)"] --> Runtime
    Vfx["ef-vfx-summon (WGSL shaders & summon camera rail)"] --> Runtime
    CardAssets["ef-card-assets (.glb slabs, summon rigs, SFX WAV)"] --> Runtime
```

### 1.1 Existing vs. Target Crate Boundaries

| Crate | Layer | Current Role / Contract |
| --- | --- | --- |
| `ef-mtg-rules` | Headless domain | Authoritative MTG & Commander kernel (`GameState`, `PermanentState`, `Phase::ALL_IN_ORDER`, `Stack`, `Layer` evaluation, CR 704.5 SBAs, CR 800.4a concede cleanup). |
| `ef-arena-ux` | Headless UX brain | `auto_tap_for_cost`, `ControlMode`, `PriorityStopConfig`, `should_pause_for_player`, `preview_combat_outcome`, `build_action_tooltip`. |
| `ef-mtg-deckbuilder` | Headless domain | MTGA/Commander plain-text parser & exporter, legality checks, query/filter & mana-curve analytics, atomic wildcard crafting ledger, London Mulligan (CR `103.5`), Bo3 sideboard swapper (CR `100.4a`). |
| `ef-arena-table-ux` | Headless table UX | `Board3dBudget` allocator, `PermanentCluster` stacking & split-on-interact, `StackCluster` + `ComboLoopBanner`, viewport/camera & opponent ribbons, hand fan & 12-step phase strip, bundled arrows, Layer-modified hover inspector, `ArenaTableLayoutFrame`. |
| `ef-match-controller` | Headless orchestrator | Connects `ef-mtg-rules`, `ef-mtg-deckbuilder`, and `ef-arena-table-ux` into a single deterministic match loop (mulligan → play → Bo3 sideboard → match end). |
| `ef-rig-anim` | Headless animation | 19-bone humanoid VRM/glTF FK solver (`HumanoidBone::ALL`), motion retargeting, root-motion extraction, quaternion blend tree, cloth-collider capsule export. |
| `ef-cloth-hair-sim` | Headless secondary motion | Deterministic 120 Hz XPBD Cosserat hair strands, garment cloth panels, and strain-coupled hosiery optical shader parameters. |
| `ef-vfx-summon` | Bevy VFX & shaders | WGSL shaders (`SUMMON_CIRCLE_WGSL`, `HOLOGRAM_AVATAR_WGSL`, `WEAKNESS_BREAK_FLASH_WGSL`), Path/Element palettes, `SummonSequence` camera rail, `BossPhaseAudioDirector`. |
| `ef-card-assets` | Headless asset emitter | Pure-Rust glTF 2.0 `.glb` beveled card slabs (`generate_card_slab_glb`), skinned summon proxy rigs (`generate_summon_rig_glb`), `VfxBindingMeta`, hosiery sidecars, 16-bit PCM `.wav` SFX. |
| `ef-tabletop-3d` | Bevy 3D physics | Avian `0.8.0` tabletop card slabs (`CARD_WIDTH = 0.63`, `CARD_HEIGHT = 0.88`, `CARD_THICKNESS = 0.01`), hand fan curve, targeting arcs, highlight pulses. |
| `ef-bevy-table-3d` | Target Bevy `0.20.1` runtime | Consumes `ArenaTableLayoutFrame` each frame; binds `.glb` rigs, `ef-rig-anim` poses, `ef-cloth-hair-sim` secondary motion, and `ef-vfx-summon` shaders to live GPU entities. |

---

## 2. Beyond-Arena Animated 3D Card Models

Rather than restricting creatures to flat cardboard tiles that occasionally play a canned pop-out VFX, every battlefield permanent can project an animated, Yu-Gi-Oh–inspired 3D hero character or hologram directly off its beveled card slab. High-readability tactical clarity is preserved at all times through deterministic LOD allocation and one-key flat ghosting.

### 2.1 Visual Representation Tiers (`ModelLodTier`)

| Tier | Visual Form | Mesh / Rig Source | Secondary Motion (`ef-cloth-hair-sim`) | Aura / Shader (`ef-vfx-summon`) | Elevation Scale | Default Opacity |
| --- | --- | --- | --- | --- | --- | --- |
| `Hero3dFull` | Full-body articulated 3D character standing on or hovering above the card slab | `ef-card-assets` `.glb` rig driven by `ef-rig-anim` 19-bone FK (`HumanoidBone::ALL`) | Active (`120 Hz` XPBD hair/cloth/hosiery LOD0 when camera distance `< 8.0 m`) | Full Path summon circle + aura trails + Weakness Break flash hooks | `1.0` | `1.0` |
| `HologramBust3d` | Stylized translucent upper-body hologram projecting from the slab face | Upper-body masked rig (`HumanoidBone::is_upper_body`) or proxy bust `.glb` | Simplified (single-chain ribbon/hair sway only, hosiery disabled) | `HOLOGRAM_AVATAR_WGSL` scanline fresnel + Path-tinted base ring | `0.65` | `0.82` |
| `TacticalCardSlab` | Crisp beveled 3D card slab with parallax art, foil mask, and raised P/T bezel | `generate_card_slab_glb` + PoT atlas from `ef-card-assets` | Disabled | Rim highlight only (castability / combat / hover state) | `0.15` | `1.0` |
| `GhostSilhouette` | Low-contrast translucent outline collapsed flat over high-contrast 2D rules frame | Cached silhouette proxy or faded slab material | Disabled | Disabled | `0.0` | `<= 0.25` |

### 2.2 Integration Contracts with Existing Crates

#### `ef-rig-anim` (19-Bone VRM FK & Blend Tree)
- **Canonical Skeleton**: Every `Hero3dFull` model maps onto `HumanoidBone::ALL` (`Hips`, `Spine`, `Chest`, `Neck`, `Head`, `LeftShoulder`–`LeftHand`, `RightShoulder`–`RightHand`, `LeftUpperLeg`–`LeftFoot`, `RightUpperLeg`–`RightFoot`).
- **Blend Evaluation**: `ef-bevy-table-3d` evaluates `evaluate_blend_tree` using normalized clip time from the `Card3dModelState` animation state machine, cross-fading between locomotion/combat poses with quaternion slerp.
- **Secondary Motion Capsules**: `extract_cloth_collider_capsules` exports `BodyCapsule` bounds each fixed step to `ef-cloth-hair-sim` so capes, sleeves, skirts, and hair strands never clip through the torso or card slab.
- **Upper-Body Masking**: `HologramBust3d` drives only upper-body bones above `Hips`, cutting skinning cost by roughly half while preserving expressive casting and idle breathing.

#### `ef-vfx-summon` (Path Summon Shaders & Aura Trails)
- **Shader Catalog**: Binds `SUMMON_CIRCLE_WGSL` to the card-slab base ring, `HOLOGRAM_AVATAR_WGSL` to `HologramBust3d` and dissolve transitions, and `WEAKNESS_BREAK_FLASH_WGSL` to `TakeHit` / lethal-strike impacts.
- **Palette Binding**: `path_aura_id` on `Card3dModelState` resolves directly to `path_palette` and `element_palette` HDR linear RGBA colors (`LinearColorRgba`), keeping faction/Path color coding consistent across 2D badges, arrows, circles, and aura ribbons.
- **Summon Rail Sequencing**: Iconic Commander and Mythic ETBs trigger `SummonSequence` (`CardZoom` → `CircleIgnite` → `HologramRise` → `BossRoar` → `TabletopReturn` → `Completed`). Players can dismiss any cinematic early via click, `Space`, or `Esc` without stalling match timers or multiplayer priority.
- **Boss/Music Crossfade**: `BossPhaseAudioDirector` coordinates music crossfades (`DEFAULT_BOSS_CROSSFADE_MS`, `DEFAULT_STINGER_CROSSFADE_MS`) when a Commander enters, flips, or triggers an `UltimateBurst`.

#### `ef-card-assets` (`.glb` Rigs, Slabs & Sidecars)
- **Card Slabs**: `generate_card_slab_glb` emits every slab mesh with metric proportions matching `ef-tabletop-3d` (`0.63 × 0.01 × 0.88`), ensuring exact hit-testing and tap rotation alignment (`-90°` Y).
- **Summon Rigs**: `generate_summon_rig_glb` supplies skinned `.glb` rigs with graceful fallback to procedural bust proxies when a bespoke character asset is not yet authored.
- **Sidecars & Binding Metadata**: `VfxBindingMeta` pins shader entry keys, Path/Element linear colors, and `SummonProxyKind`; `build_hosiery_sidecar` and `build_material_manifest` provide deterministic PBR and optical material parameters.
- **Audio Assets**: `generate_card_sfx_wav` produces peak-safe (`<= MAX_SAFE_PEAK_LINEAR`) 16-bit PCM `.wav` cues bundled alongside the card asset ID.

#### Bevy `0.20.1` Runtime (`ef-bevy-table-3d`)
- Runs strictly decoupled from rules evaluation: consumes one immutable `ArenaTableLayoutFrame` per tick, reconciles entity handles by `ObjectId` / `cluster_id`, and interpolates slab transforms at `CARD_INTERPOLATION_SPEED = 12.0` (clamped by `MAX_INTERPOLATION_DT = 0.1`).
- Enforces `default-features = false` Bevy `0.20.1` feature gating so headless CI, replay diffing, and `AccessKit 0.24.1` smoke suites compile and run without GPU initialization.
- Supports `native` (`vulkan` / `metal` / `dx12`) and `wasm32` (`webgpu` / `webgl2`); WebGL2 automatically lowers `max_hero_3d_models` if frame budget probes exceed `16.6 ms`.

### 2.3 Animation Clip State Machine (`AnimClipState`)

```mermaid
stateDiagram-v2
    [*] --> SummonEntry
    SummonEntry --> Idle: entry clip complete / skipped
    Idle --> CastChannel: spell or activated ability on stack
    CastChannel --> Idle: resolves or countered
    Idle --> AttackStrike: declared attacker / strike beat
    AttackStrike --> Idle: combat damage done
    Idle --> BlockBrace: declared blocker
    BlockBrace --> TakeHit: incoming combat damage
    BlockBrace --> Idle: combat ends undamaged
    Idle --> TakeHit: non-combat damage / debuff
    TakeHit --> Idle: survives SBA check
    Idle --> UltimateBurst: mythic trigger / commander ultimate / lethal blow
    UltimateBurst --> Idle: burst complete
    Idle --> DestructionDissolve: destroyed / sacrificed / exiled
    TakeHit --> DestructionDissolve: lethal damage / 0 toughness (CR 704.5)
    AttackStrike --> DestructionDissolve: lethal blocker damage
    CastChannel --> DestructionDissolve: countered / removed while channeling
    DestructionDissolve --> [*]
```

| State (`AnimClipState`) | Trigger Source | Loop? | Interruptible? | Blend-In | Paired VFX / Audio Hook |
| --- | --- | --- | --- | --- | --- |
| `SummonEntry` | Permanent enters battlefield (`ETB`) or casts from Command Zone | No | Yes (by `DestructionDissolve` or user skip) | `0.00 s` | `SUMMON_CIRCLE_WGSL` + `MythicEtbCutIn` / `CreatureHeavyThud` |
| `Idle` | Default resting state while alive on battlefield | Yes | Yes (any) | `0.20 s` | Subtle Path idle particles; slowed when `TapState::Tapped` |
| `CastChannel` | Source owns an active item on `Stack` or player drags spell target | Yes | Yes | `0.15 s` | Tethered `SpellTargetGold` arc + `TriggerChime` |
| `AttackStrike` | Permanent declared as attacker / executes damage step lunge | No (holds ready pose until damage) | Yes (`TakeHit`, `DestructionDissolve`) | `0.10 s` | `AttackRed` arrow pulse + `CreatureHeavyThud` |
| `BlockBrace` | Permanent declared as blocker | Yes (brace loop) | Yes (`TakeHit`, `DestructionDissolve`) | `0.10 s` | `BlockCyan` shield shimmer |
| `TakeHit` | Damage marked or `-X/-X` applied | No | Yes (`DestructionDissolve`) | `0.05 s` | `WEAKNESS_BREAK_FLASH_WGSL` recoil + hit-stop (`45 ms`) |
| `UltimateBurst` | Commander signature trigger, high-MV mythic, or lethal strike | No | Yes (user skip) | `0.08 s` | Full Path burst + `CommanderVoiceLine` + `BossPhaseAudioDirector` |
| `DestructionDissolve` | Leaves battlefield (CR `704.5`, sacrifice, exile, bounce) | No | No (terminal) | `0.05 s` | `HOLOGRAM_AVATAR_WGSL` upward shard dissolve |

**Tapped Posture Rule**: A tapped `Hero3dFull` character does not merely fall sideways onto the board; its **card slab rotates `-90°` around Y** (matching physical MTG conventions) while the character drops to a braced/fatigued knee or desaturated kneeling hologram pose so the silhouette stays unmistakably "tapped / spent."

### 2.4 Deterministic `Board3dBudget` Priority Allocator

To guarantee locked frame rates even during degenerate token-copy combos with **1,000+ permanents** on the battlefield, `allocate_3d_model_budgets(candidates, budget, clarity_mode)` assigns every permanent cluster a deterministic LOD tier strictly within budget:

- **Default Budget (`Board3dBudget`)**:
  - `max_hero_3d_models: 12` (ceiling on `Hero3dFull` animated rigs)
  - `max_total_3d_entities: 32` (ceiling on `Hero3dFull` + `HologramBust3d` combined)
- **Adaptive Hardware Profiles**:
  - `DesktopHigh`: `12` hero / `32` total 3D entities (default)
  - `DesktopBalanced` / `WebGPU`: `8` hero / `24` total
  - `Mobile` / `WebGL2`: `4` hero / `12` total

#### Strict Priority Ranking (Highest → Lowest)

| Rank | Category | Base Priority Score Band | Target Tier (if budget allows) |
| --- | --- | --- | --- |
| 1 | **Commanders** (any seat) | `9000–9999` | `Hero3dFull` |
| 2 | **Mythics & Top-of-Stack Actors** | `8000–8999` | `Hero3dFull` |
| 3 | **Active Attackers & Blockers** | `7000–7999` | `Hero3dFull` (fallback `HologramBust3d`) |
| 4 | **Hovered / Actively Targeted Permanents** | `6000–6999` | `Hero3dFull` (fallback `HologramBust3d`) |
| 5 | **Swarm Champions** (`PermanentCluster` with `count > 1`) | `5000–5999` | `Hero3dFull` (1 rep per cluster) or `HologramBust3d` |
| 6 | **Standard Creatures & Planeswalkers** | `3000–4999` | `HologramBust3d` (fallback `TacticalCardSlab`) |
| 7 | **Non-Creature Artifacts / Enchantments** | `1500–2999` | `TacticalCardSlab` |
| 8 | **Lands (always clustered by mana color)** | `0–999` | `TacticalCardSlab` |

- **Tie-Breaking**: Equal priority scores break deterministically by `(controller_seat_order, object_id)` ascending, eliminating frame-to-frame LOD popping.
- **Hard Invariants**:
  1. `count(lod == Hero3dFull) <= budget.max_hero_3d_models`
  2. `count(lod == Hero3dFull || lod == HologramBust3d) <= budget.max_total_3d_entities`
  3. Under `TacticalClarityMode::TacticalFlatOverlay`, **every** candidate degrades immediately to `GhostSilhouette` with `mesh_opacity <= 0.25`, `elevation_scale == 0.0`, and `cloth_hair_lod_active == false`.

---

## 3. Extreme Combo & Token Board-State Readability

Complex Commander and combo boards routinely break conventional digital card clients with dozens of off-screen tokens, indistinguishable damaged copies, unreadable trigger stacks, and spaghetti targeting lines. Five cooperating mechanisms eliminate visual collapse while preserving **exact MTG rules fidelity**.

### 3.1 Deterministic `PermanentCluster` Stacking

Two battlefield permanents stack into the same `PermanentCluster` **if and only if** their `ClusterSignature` is field-for-field identical:

```text
ClusterSignature = (
    owner: PlayerId,
    controller: PlayerId,
    card_def_id: CardDefId,
    is_token: bool,
    tapped_state: TapState,
    summoning_sickness: bool,
    effective_power: Option<i32>,
    effective_toughness: Option<i32>,
    counters: BTreeMap<String, u32>,
    keywords: BTreeSet<String>,
    attachment_signature: Vec<String>,   // sorted attached aura/equipment IDs
    combat_role: CombatRole,
)
```

> **Marked-Damage Guard**: Any permanent with non-zero `marked_damage` carries that delta into separation logic so a damaged blocker never hides inside an undamaged stack.

#### Compact Exact Badge Formatting (`format_count_badge`)

| Cluster Count `N` | Displayed Badge | Full Hover Tooltip |
| --- | --- | --- |
| `1` | *(hidden)* | Exact card name |
| `2 ..= 999` | `×12`, `×420`, `×999` | Exact integer count (e.g., `12 permanents`) |
| `1_000 ..= 999_999` | `×1.5k`, `×12k` | Exact comma-formatted integer (e.g., `1,500 permanents`) |
| `>= 1_000_000` | `×1M`, `×4.2M` | Exact comma-formatted integer (e.g., `1,000,000 permanents`) |

Rounding never loses rules state: `PermanentCluster.count: u64` and `member_ids: Vec<ObjectId>` always retain the exact underlying object set.

#### Swarm Champion & Automatic Un-Clustering
- Every cluster renders **one** card slab pile plus **one** representative 3D **Swarm Champion** rig (subject to `Board3dBudget`).
- Any rules delta — gaining a `+1/+1` counter, taking `1` damage, receiving an Aura/Equipment, tapping to pay a cost, gaining/losing a keyword, changing controller, or declaring a combat role — modifies `ClusterSignature` and **automatically un-clusters** the affected permanent(s) on the very next snapshot.

#### Split-on-Interact (`split_cluster(k)`)
Declaring partial attacks, partial blocks, or sacrificing `k` of `N` tokens never requires manually clicking 50 separate cards:
1. Click/drag a cluster badge (or press `S` while focused) to open the compact quantity stepper (`1`, `Half`, `Lethal`, `All`, or numeric entry `k`).
2. Submitting `ClusterSplitRequest { cluster_id, split_count: k, new_role }` partitions the cluster deterministically into:
   - Original cluster: `N - k` members retaining prior `combat_role`.
   - New cluster: `k` members promoted to `new_role` (e.g., `Attacking(Seat 2)`).
3. **Conservation Invariant**: `k + (N - k) == N`, zero duplicated or lost `ObjectId`s, and `1 <= k < N` (selecting `k == N` transitions the cluster in place without creating an empty shell).

### 3.2 Instant `TacticalClarityMode` Switching (`Tab` / `V`)

Players toggle clarity modes instantaneously with zero latency or rules-state interruption:

| Mode | Trigger Key | 3D Meshes | Opacity & Elevation | Slab / Rules Overlay | Recommended Use |
| --- | --- | --- | --- | --- | --- |
| `Cinematic3d` | Default / `Tab` cycle | Full `Hero3dFull` + `HologramBust3d` within `Board3dBudget` | `Hero = 1.0`, `Bust = 0.82`, `Elev = 1.0 / 0.65` | Minimal crisp P/T badge & keyword pips | Standard play, story duels, highlight moments |
| `CombatFocus3d` | `Tab` cycle | Active attackers, blockers, and hovered card stay `Hero3dFull`; non-combatants drop to `TacticalCardSlab` / low-alpha bust | Combatants `1.0`; idle `<= 0.45` | Emphasized lethal badges, combat-role borders, damage preview pills | Complex declare-attackers / declare-blockers math |
| `TacticalFlatOverlay` | `V` (instant toggle) / `Tab` cycle | **All** 3D meshes lower to `GhostSilhouette` | `<= 0.25` opacity, `elevation_scale == 0.0` | High-contrast 2D flat card frames, full keyword chips, exact P/T & counter badges | 4-player Commander board stalls, 1,000-token math, tournament precision |

Pressing `V` acts as a direct binary peek-toggle between the player's preferred 3D mode and `TacticalFlatOverlay`; pressing `Tab` cycles all three modes.

### 3.3 `StackCluster` Compression & `ComboLoopBanner` (CR `104.4b`)

The right-to-center LIFO stack rail compresses **consecutive** identical triggers without reordering a single non-identical item:

- **Merge Key**: `(source_card_def, controller, ability_id, target_signature)`
- **LIFO Preservation Rule**: If stack items from bottom to top are `[Bolt, TriggerA, TriggerA, TriggerA, Counterspell, TriggerA]`, they compress to `[Bolt, TriggerA ×3, Counterspell, TriggerA]` — **never** merging across `Counterspell`.
- **Cumulative Effect Preview**: Each `StackCluster` sums deterministic previews across its members:
  - Damage: `"×24 → 24 dmg"`
  - Life gain: `"×12 → +12 life"`
  - Card draw: `"×6 → draw 6"`
- **Expand/Collapse**: Clicking a `StackCluster` toggles `is_expanded` to inspect individual `stack_id` entries, their targets, and seat-colored frames.

#### `ComboLoopBanner` (CR `104.4b` Deterministic Shortcut)
When a consecutive `StackCluster` reaches `count >= 4` (configurable threshold), the UI pins a non-blocking `ComboLoopBanner` above the stack offering explicit shortcut actions:
- `ShortcutIterations(u32)` — propose repeating a verified loop body `N` times with exact post-loop preview (all opponents receive an implicit accept/interrupt window per CR `733.2a`).
- `ResolveAllIdentical` — batch-resolve the contiguous run until the next distinct item or stop trigger.
- `StopAtNextDistinct` — auto-resolve through the run and guarantee priority pauses at the next unique spell/ability.

### 3.4 Bundled Combat & Target Arrows (`TableArrowSet`)

| Arrow Kind | Color & Style | Label Format Example |
| --- | --- | --- |
| `AttackRed` | Crimson beveled spline, pulsing toward target seat/planeswalker | `"×12 → Seat 2 · 36 dmg [LETHAL]"` |
| `BlockCyan` | Cyan arched spline snapping attacker ↔ blocker | `"×3 blocks ×12"` |
| `SpellTargetGold` | Gold luminous arc with target reticle | `"Bolt → Seat 3 · 3 dmg"` |
| `TriggerLinkPurple` | Dashed violet link from source permanent to triggered target | `"×24 → Seat 1 · 24 dmg"` |

- **Cluster Bundling**: Attacking/blocking clusters emit **one bundled arrow** displaying unit count, summed combat damage (accounting for double strike/trample previews where known), and an explicit `[LETHAL]` tag whenever projected damage meets or exceeds target life/toughness.
- **Anti-Spaghetti Auto-Filter (`auto_filter_threshold = 6`)**:
  - When total active arrows `<= 6`: default `ArrowFilterMode::AllActive`.
  - When total active arrows `> 6` (common on 4p Commander boards): automatically switches to `ArrowFilterMode::HoveredOrActiveOnly`, showing only arrows connected to the hovered card/cluster, active stack top, or active combat participant — while keeping compact summary pills (`→ Seat 2: 36`) anchored on each seat ribbon.
  - Players can override at any time to `AllActive` or `CombatOnly`.

---

## 4. MTG Arena UX Baseline & 4-Player Commander Ergonomics

### 4.1 1v1 Polarization vs. 3–6 Player Commander Adaptive Camera

| Aspect | `Duel1v1Vertical` (1v1 Constructed / Limited) | `CommanderAdaptiveSeats` (3–6 Player Pod) |
| --- | --- | --- |
| **Table Geometry** | Classic vertical polarization: opponent top half, local player bottom half | Local player anchored bottom-center; 2–5 opponent zones arranged in adaptive arc across upper perimeter |
| **Land Layout** | Compact mana-color-clustered row along player's back edge (auto-stacked by identical land/tap state) | Compact mana summary + clustered land strips tucked behind each seat's non-creature row |
| **Front / Back Rows** | Full-size creature front row, non-creature artifact/enchantment back row | Active focal seat expands dynamically; distant seats compress to ribbons + key static-ability icons |
| **Four-Corner Readability** | Not required (2 seats fill viewport) | Solved via **Opponent Seat Summary Ribbons** + adaptive focal camera presets |
| **Mobile Layout** | Vertical scroll-free split with collapsible stack | Focuses 1 active/selected seat at a time with swipe/tap ribbon strip across top |

#### Adaptive Camera Focus Presets (`CameraFocusTarget`)

| Preset | Framing | Trigger |
| --- | --- | --- |
| `Overview` | Full pod vista showing all seats, command zones, and summary ribbons | Default / `Home` / pinch-out |
| `ActiveSeat(PlayerId)` | Smooth pan/zoom framing the active turn player's battlefield (or clicked opponent ribbon) | Turn change / click opponent ribbon / `1–6` |
| `CombatLane` | Diagonal low-angle lane centering attackers, blockers, and target seat | `DeclareAttackers` / `DeclareBlockers` / `CombatDamage` |
| `StackCenter` | Shallow-DoF center framing pushed stack cluster and source permanent tethers | `Stack.len() >= 2` or user clicks stack rail |
| `InspectCard(ObjectId)` | Tight close-up of slab + 3D hero rig paired with Layer-modified inspector | Right-click / long-press / `Z` |

### 4.2 Opponent Seat Summary Ribbons & Static-Ability Shorthand Badges

Every opponent seat displays a compact, always-visible **Opponent Seat Summary Ribbon** containing:
- Seat number, player handle, and distinct seat accent color (shared across arrows, stack borders, and seat frames).
- Life total (`+` delta flash on gain/loss) and **Commander Damage pips** keyed by attacking commander (pulsing amber at `>= 15`, crimson lethal at `>= 21`, per CR `903.10a`).
- Zone counters: Hand, Library, Graveyard, Exile, and Command Zone (with commander tax badge `+2`, `+4`, ...).
- Floating mana pool summary chips (`W/U/B/R/G/C`).
- **Static-Ability Shorthand Badges** (eliminates squinting across 4 boards to ask "Wait, is there a stax piece out?"):

| Badge Variant (`StaticAbilityBadge`) | Visual Chip | Meaning / Rules Reminder |
| --- | --- | --- |
| `Tax` | `TAX +N` | Spells/attacks cost extra mana (e.g., Sphere/Rhystic/Propaganda-class effects) |
| `RuleOfLaw` | `1/TURN` | Players may cast at most one spell each turn |
| `NonbasicLandsAreMountains` | `MOUNTAIN` | Nonbasic lands lose other types/abilities and are Mountains |
| `GraveyardHate` | `NO GY` | Replacement/static effect exiles or shuts off graveyards |
| `Hexproof` | `HEX` | Seat or key permanents cannot be targeted by opponents |
| `Goaded` | `GOAD` | Marked creatures must attack a player other than the goading seat if able |
| `Custom(String)` | Uppercase short chip | Extensible table-wide static reminder (e.g., `NO ETB`, `FLASH OFF`) |

Hovering or tapping any shorthand badge highlights the exact source permanent on the battlefield and opens its Layer-modified card inspector.

### 4.3 Arc Hand Fan, `CastabilityGlow` & Peripheral Cast Dock

- **Arc Hand Fan Geometry**: Normalized coordinates derive directly from `ef-tabletop-3d` constants (`HAND_FAN_RADIUS = 3.2`, `HAND_FAN_SPACING = 0.70`, `HAND_FAN_ELEVATION = 0.06`, `HAND_FAN_Z_STEP = 0.012`), dynamically tightening fan chord angles when hand size exceeds `7` (e.g., Reliquary Tower / massive draw turns) without collapsing card titles.
- **Hover-Zoom Detach**: Hovering or focusing a hand card lifts it vertically above the arc, resets rotation to `0°`, raises `z_order` to top, and previews the auto-tapper's proposed mana sources in amber-gold.
- **Castability Glow (`CastabilityGlow`)**:

| Glow Variant | Border Color | Condition |
| --- | --- | --- |
| `CastableNowBlue` | Crisp Electric Blue | Legal timing AND payable from current floating mana |
| `CastableWithAutoTapCyan` | Bright Cyan | Legal timing AND payable via `ef-arena-ux::auto_tap_for_cost` |
| `ManaShortAmber` | Muted Amber | Legal timing, insufficient available mana (tooltip shows exact delta) |
| `TimingBlockedNone` | Neutral / None | Illegal timing or restriction (sorcery on stack, Rule of Law cap, etc.) |

- **Peripheral Cast Dock**: Dedicated collapsible pill rack flanking the player's hand exposing every playable non-hand card without opening modal zone browsers:
  - `Graveyard` (Flashback, Escape, Unearth, etc.)
  - `Exile` (Impulse draw, Plot, Rebound, Cascade)
  - `Adventure` (Creature/Instant-Sorcery adventure halves)
  - `Foretell` (Foretold face-down cards with cost reduction badge)
  - `Command Zone` (Commander(s) + live CR `903.8` cast tax badge)

### 4.4 Horizontal 12-Step Phase Strip, Stops, Full Control & Auto-Tapper

Mirroring `ef-mtg-rules::Phase::ALL_IN_ORDER` (CR `500–514`), a clean horizontal phase strip anchors the bottom-right control dock:

`UNTAP` · `UPKEEP` · `DRAW` · `MAIN 1` · `BEGIN COMBAT` · `ATTACKERS` · `BLOCKERS` · `DAMAGE` · `END COMBAT` · `MAIN 2` · `END` · `CLEANUP`

- **Active Step Glow**: The current step radiates the active turn seat's accent color; waiting-for-priority pulses the primary action button (`Pass`, `Resolve`, `Next`, `No Attacks`).
- **Toggleable `StopPip`s**: Clicking any step pip toggles a persistent stop keyed by `(PlayerId, StepKey)` — supporting opponent-specific stops (e.g., stop on Seat 3's `End` step only) alongside own-turn stops mapped onto `ef-arena-ux::PriorityStopConfig`.
- **Full Control Override (`FullControlMode`)**:
  - `Off` (default `ControlMode::SmartPass`): honors configured `StopPip`s and `StackStopPolicy::PauseOnlyIfLegalResponse`.
  - `SingleTurnCtrl` (`Ctrl`): holds priority at **every** window until the end of the current turn, then snaps cleanly back to `Off`.
  - `PermanentCtrlShift` (`Ctrl+Shift`): locks Full Control across all turns until toggled off, displaying a high-visibility amber lock ring around the avatar/phase strip.
- **Smart Auto-Tapper + Manual Pre-Tap Queue**:
  - Hovering a castable spell previews `tap_plan.tapped_sources` from `ef-arena-ux::auto_tap_for_cost` (`Basic` → `Dual` → `Utility` priority tiers).
  - Clicking mana sources before casting pushes them into the **manual pre-tap override queue**; the solver respects all locked/pre-tapped sources and never steals mana needed for an already-queued spell or hold-back stop.
  - Holding `Z` / pressing Undo reverts manual mana taps with no stack cost (CR `734.1` safe mana-ability rewind) before any non-mana spell or ability is committed.

### 4.5 Instant Layer-Modified Hover-Zoom Inspector

Hovering, right-clicking, or pressing `Z` on any permanent, stack item, or hand card opens `CardHoverInspector` showing **live CR `613` Layer-evaluated truth** alongside printed base characteristics:
- **Base vs. Effective P/T**: e.g., `2/2 → 5/4` colored green for buffs, crimson for debuffs, neutral when unmodified.
- **Added / Stripped Abilities**: Explicitly separates `+ Added` chips (`Flying`, `Trample`, `Haste`) from `− Removed` strikethrough chips (e.g., `~~Indestructible~~`).
- **Active Counters**: Typed badges (`+1/+1 ×3`, `Loyalty 5`, `Stun ×1`, `Shield ×1`, `Finality ×1`).
- **Commander Status**: Owner seat, CR `903.8` cast count & tax (`+4`), and per-opponent commander damage tracker.
- **3D Preview Binding**: Displays the active `Card3dModelState` tier/animation clip and triggers subtle inspection feedback.
- **Layer Audit Drawer (Optional Expand)**: Shows ordered Layer 1–7 modifications for rules disputes, differential replay inspection, and competitive clarity.

### 4.6 Audio / VFX Feedback Matrix

| Cue (`SfxCue`) | Visual / Shader Companion | Gameplay Trigger | Priority / Cooldown |
| --- | --- | --- | --- |
| `ManaClink` | Subtle color-tinted spark on tapped land slab | Land or mana rock tapped / auto-tap committed | Low (`35 ms` coalesce) |
| `CreatureHeavyThud` | Tabletop micro-recoil + dust ring (Avian camera impulse) | Creature ETB (`P >= 4`) or combat damage connect | Medium (`80 ms` coalesce) |
| `MythicEtbCutIn` | `SummonSequence` rail + `SUMMON_CIRCLE_WGSL` ignition | Mythic rare / legendary signature ETB (skippable) | High (duck ambient) |
| `TriggerChime` | Rising pitch cascade on `StackCluster` increment | Triggered ability pushed onto stack (caps pitch at `×16`) | Low (`40 ms` pitch-scaled) |
| `PhaseShift` | Active step pip sweep glow across horizontal phase strip | Transition between discrete CR `500–514` steps | Low (`60 ms` coalesce) |
| `CommanderVoiceLine` | `HOLOGRAM_AVATAR_WGSL` rim flare + subtitle toast | Commander cast, `UltimateBurst`, or lethal swing | High (single-voice mutex) |
| `SwarmSplitClick` | Crisp slab fan-apart snap between split clusters | `split_cluster(k)` confirms partial attack/block | Low (`40 ms`) |
| `ClarityToggleWhoosh` | Smooth `120 ms` elevation & opacity cross-fade | `Tab` / `V` toggles `TacticalClarityMode` | Low (`100 ms`) |

All audio cues obey peak-safe limiting (`<= MAX_SAFE_PEAK_LINEAR` from `ef-card-assets`), mute cleanly in headless CI, and map to screen-reader/caption events via `AccessKit 0.24.1` so sound is never required for competitive play.

### 4.7 Mulligan, Sideboard, Deckbuilder & Wildcard Flows

| Subsystem | Target Crate | Rules / Contract Summary |
| --- | --- | --- |
| **London Mulligan** | `ef-mtg-deckbuilder` (`LondonMulliganState`) | CR `103.5` deterministic seeded shuffle (`SplitMix64`); optional `free_first_mulligan: true` for Commander/casual pods; draws 7 each mulligan, enforces exact `bottom_indices.len() == required_bottom_count()`, rejects duplicates/OOB indices, and places bottomed cards **in player-chosen order**. |
| **Bo1 Wishboard / Bo3 Sideboard** | `ef-mtg-deckbuilder` (`SideboardSwap`, `apply_sideboard_swap`) | Bo1 supports a 15-card Wishboard (accessible to "outside the game" effects); Bo3 supports full 15-card sideboard swaps between games (CR `100.4a`), enforcing minimum mainboard (`60` constructed / `40` limited), `<= 15` sideboard cap, and **exact multiset conservation** across `main + sideboard`. |
| **MTGA / Commander Import & Export** | `ef-mtg-deckbuilder` (`decklist`) | Lossless round-trip plain-text parser & exporter supporting `Commander`, `Companion`, `Deck`, `Sideboard`, `Maybeboard` sections, set/collector codes (`4 Lightning Bolt (STA) 42`), plain lines (`1 Sunday, Harmonious Choir`), and `#`/`//` comments. |
| **Deck Legality Validator** | `ef-mtg-deckbuilder` (`validate_deck_legality`) | Formats: `Standard60`, `Commander100`, `Limited40`, `Bo1Wishboard`, `HsrStoryDuel`. Checks card counts, 4-copy limit (basic lands exempt), Commander 100-card exact singleton, designated commander presence, and color-identity subset compliance. |
| **Deckbuilder Search, Filters & Analytics** | `ef-mtg-deckbuilder` (`filter`) | `DeckQueryFilter` (color/color-identity modes `Any` / `SubsetOf` / `Exact`, MV range, rarity, card type, HSR Path tag, set code, free-text name/oracle). `DeckAnalytics` computes `0..=7+` mana curve histogram, color pip counts, type breakdown, and average MV (excluding lands). |
| **Wildcard Crafting Ledger** | `ef-mtg-deckbuilder` (`wildcards`) | Rarity balances (`Common`, `Uncommon`, `Rare`, `Mythic`), owned copy map, `compute_missing_cost` (respects 4-copy or singleton cap), single `craft_card`, and **atomic all-or-nothing** `craft_missing_for_deck` rollback if any rarity balance is insufficient. |

---

## 5. Parity Scorecard Table

| Domain | Capability | Parity Tier | Target Crate(s) | Verification Criterion |
| --- | --- | --- | --- | --- |
| **Rules Engine** | 12-step CR `500–514` turn structure & APNAP priority | Baseline | `ef-mtg-rules` | All 12 `Phase::ALL_IN_ORDER` steps & priority passes covered by deterministic tests |
| **Rules Engine** | CR `613` continuous effects & layer-evaluated characteristics | Baseline | `ef-mtg-rules` | Base vs. effective P/T & keyword deltas propagate cleanly to inspector & clusters |
| **Rules Engine** | CR `704.5f/g` non-creature SBA guard & owner graveyard routing | Baseline | `ef-mtg-rules` | 0/0 non-creatures survive SBA; destroyed creatures move battlefield → owner graveyard |
| **Rules Engine** | CR `800.4a` multiplayer concede cleanup (control reversion, stack purge, no deadlock) | Baseline | `ef-mtg-rules`, `ef-match-controller` | 3+ player pod test: conceded seat leaves cleanly, stolen permanents return, priority advances |
| **Rules Engine** | CR `104.4b` deterministic loop shortcutting hook | Beyond | `ef-mtg-rules`, `ef-arena-table-ux` | `ComboLoopBanner` triggers at `>= 4` identical consecutive stack items with safe pause option |
| **Arena Table UX** | 1v1 vertical polarization & mana-color land clustering | Baseline | `ef-arena-table-ux`, `ef-bevy-table-3d` | `Duel1v1Vertical` layout coordinates cleanly separate lands, creatures, non-creatures |
| **Arena Table UX** | Arc hand fan, hover-zoom detach & `CastabilityGlow` | Baseline | `ef-arena-table-ux`, `ef-tabletop-3d` | 4-tier glow (`Blue` / `Cyan` / `Amber` / `None`) + non-overlapping arc constants |
| **Arena Table UX** | Peripheral cast dock (Graveyard / Exile / Adventure / Foretell / Command Zone) | Baseline | `ef-arena-table-ux` | Playable non-hand objects surface directly without modal zone browsing |
| **Arena Table UX** | Horizontal 12-step Phase Strip, `(Seat, Step)` `StopPip`s & `Ctrl`/`Ctrl+Shift` Full Control | Baseline | `ef-arena-table-ux`, `ef-arena-ux` | Per-seat stop overrides + single-turn vs. permanent Full Control state transitions tested |
| **Arena Table UX** | Smart auto-tapper preview + manual pre-tap queue | Baseline | `ef-arena-ux`, `ef-arena-table-ux` | Preview matches `auto_tap_for_cost`; manual locks respected and rewindable pre-commit |
| **Arena Table UX** | Instant Layer-modified Hover-Zoom Inspector | Baseline | `ef-arena-table-ux` | Base vs. effective P/T, added/stripped abilities, counters, and commander tax displayed |
| **Beyond-Arena 3D Models** | Yu-Gi-Oh–style 3D hero characters & holograms (`Hero3dFull`, `HologramBust3d`, `TacticalCardSlab`, `GhostSilhouette`) | Beyond | `ef-arena-table-ux`, `ef-card-assets`, `ef-bevy-table-3d` | All 4 LOD tiers emitted with deterministic opacity, elevation, and shader bindings |
| **Beyond-Arena 3D Models** | 19-bone VRM FK (`ef-rig-anim`) + 120 Hz hair/cloth/hosiery (`ef-cloth-hair-sim`) | Beyond | `ef-rig-anim`, `ef-cloth-hair-sim`, `ef-bevy-table-3d` | Capsule export + LOD0 secondary motion active only on `Hero3dFull` |
| **Beyond-Arena 3D Models** | 8-state animation clip machine (`SummonEntry`..`DestructionDissolve`) | Beyond | `ef-arena-table-ux`, `ef-bevy-table-3d` | Every clip maps to valid trigger, blend time, and tapped-posture fallback |
| **Beyond-Arena 3D Models** | Deterministic `Board3dBudget` (`12` hero / `32` total entities) | Beyond | `ef-arena-table-ux` | 1,000+ token stress test enforces `hero <= 12` and `total_3d <= 32` deterministically |
| **Combo/Token Readability** | Exact `ClusterSignature` stacking & compact badges (`×12`, `×1.5k`, `×1M`) | Beyond | `ef-arena-table-ux` | Any counter/damage/attachment/tap/combat delta automatically un-clusters |
| **Combo/Token Readability** | `split_cluster(k)` partial interaction with Swarm Champion rig | Beyond | `ef-arena-table-ux` | `k + (N - k) == N` exact `ObjectId` conservation invariant verified |
| **Combo/Token Readability** | Instant `TacticalClarityMode` (`Tab` / `V`) flat ghosting | Beyond | `ef-arena-table-ux`, `ef-bevy-table-3d` | `TacticalFlatOverlay` enforces `opacity <= 0.25` and `elevation_scale == 0.0` for all rigs |
| **Combo/Token Readability** | LIFO-preserving `StackCluster` compression + cumulative math + `ComboLoopBanner` | Beyond | `ef-arena-table-ux` | 40 consecutive triggers collapse to 1 cluster without reordering distinct items |
| **Combo/Token Readability** | Bundled cluster arrows + auto `HoveredOrActiveOnly` filter (`> 6` arrows) | Beyond | `ef-arena-table-ux` | Arrow label reports count, total dmg, `[LETHAL]`; zero spaghetti above threshold |
| **Match Flow & Deckbuilder** | MTGA/Commander plain-text import/export & format legality validation | Baseline | `ef-mtg-deckbuilder` | Lossless round-trip + Standard60 / Commander100 / Limited40 / Bo1Wishboard checks |
| **Match Flow & Deckbuilder** | Search/filters, mana-curve analytics & atomic wildcard ledger | Baseline | `ef-mtg-deckbuilder` | All-or-nothing rollback verified when any rarity balance is insufficient |
| **Match Flow & Deckbuilder** | London Mulligan (CR `103.5`, free 1st Commander mulligan) | Baseline | `ef-mtg-deckbuilder`, `ef-match-controller` | Exact bottom count, duplicate/OOB rejection, chosen bottom ordering verified |
| **Match Flow & Deckbuilder** | Bo1 15-card Wishboard & Bo3 15-card Sideboard swapper (CR `100.4a`) | Baseline | `ef-mtg-deckbuilder`, `ef-match-controller` | Min mainboard, `<= 15` sideboard cap, and exact pool multiset conservation verified |
| **Audio/VFX Juice** | Path summon shaders (`ef-vfx-summon`) & `BossPhaseAudioDirector` crossfades | Beyond | `ef-vfx-summon`, `ef-bevy-table-3d` | Shaders validate headless; boss/ultimate stingers duck cleanly and are skippable |
| **Audio/VFX Juice** | Full 8-cue `SfxCue` feedback matrix + `AccessKit 0.24.1` caption parity | Baseline | `ef-arena-table-ux`, `ef-card-assets`, `ef-bevy-table-3d` | Peak-safe `.wav` generation; mute/headless safe with equivalent accessibility events |
| **Multiplayer Commander Ergonomics** | 3–6p `CommanderAdaptiveSeats` & 5 `CameraFocusTarget` presets | Beyond | `ef-arena-table-ux`, `ef-bevy-table-3d` | Solves desktop & mobile four-corner readability without hiding active threats |
| **Multiplayer Commander Ergonomics** | Opponent Seat Summary Ribbons & `StaticAbilityBadge` shorthand chips | Beyond | `ef-arena-table-ux` | `Tax`, `RuleOfLaw`, `NonbasicLandsAreMountains`, `GraveyardHate`, `Hexproof`, `Goaded` rendered with click-to-highlight source |

---

## 6. Cross-References & Implementation Order

1. **Headless Rules & Flow Foundation**: `ef-mtg-rules` (CR `704.5f/g` SBA guard, CR `800.4a` concede cleanup) + `ef-mtg-deckbuilder` (decklist, filter, wildcards, mulligan, sideboard).
2. **Headless Table UX Brain**: `ef-arena-table-ux` (`model_3d`, `clustering`, `stack_overlay`, `layout`, `hand_and_phase`, `arrows_and_inspector`, `ArenaTableLayoutFrame`).
3. **End-to-End Match Orchestration**: `ef-match-controller` wiring mulligan, turn loop, stop pips, cluster splits, loop shortcuts, Bo3 swaps, and concede recovery into one deterministic state machine.
4. **Live GPU Runtime Binding**: `ef-bevy-table-3d` consuming `ArenaTableLayoutFrame`, driving `ef-tabletop-3d` slabs, `ef-rig-anim` 19-bone FK, `ef-cloth-hair-sim` XPBD secondary motion, `ef-vfx-summon` WGSL shaders, and `ef-card-assets` `.glb`/`.wav` bundles.

Related documents:
- [`ARCHITECTURE.md`](./ARCHITECTURE.md) — layered workspace architecture, headless invariants, and hidden-information replication.
- [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md) — `120 Hz` XPBD Cosserat hair, cloth panels, and optical hosiery simulation parameters.
- [`CARD_ASSET_PRODUCTION.md`](./CARD_ASSET_PRODUCTION.md) — `.glb` slab, summon rig, atlas, and peak-safe `.wav` asset generation contract.
- [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md) — Bevy `0.20.1` native vs. `wasm32` rendering tiers and hardware budget scaling.
- [`TUTORIAL_AND_ONBOARDING.md`](./TUTORIAL_AND_ONBOARDING.md) — `GuidanceLevel` tooltips and progressive disclosure integration.
