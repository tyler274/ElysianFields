# MTG Arena GUI Parity Specification

Status: Active Layout Contract (`DAB-1825` / `G95.5`)
Crates: `ef-arena-bevy-gui` (`ux_overlays`), `ef-arena-client-ux`
Reference Footage: MTG Arena 16:9 UI captures (`ZvNnTWRy3xU`, `yFKHBqo8kPE`)
Safety Invariants: `#![forbid(unsafe_code)]`, `wasm32`-clean, offline-by-default, pure ASCII, zero spoiler leak

---

## 1. Purpose and Coordinate System

This specification codifies the normalized 16:9 (`1920x1080` reference) layout geometry for ElysianFields' Bevy `0.20.1` MTG Arena client shell, grounded in live gameplay and menu captures from reference videos `ZvNnTWRy3xU` (menu/deckbuilder/mulligan/match HUD flow) and `yFKHBqo8kPE` (active stack resolution, priority stops, DFC transform preview, Saga/planeswalker inspection).

All regions use normalized screen coordinates `(x, y, w, h)` in `0.00..=1.00`:
- Origin `(0.00, 0.00)` is top-left; `(1.00, 1.00)` is bottom-right.
- Aspect anchor is `16:9`. Narrower or wider viewports preserve edge-pinned rail widths in pixels and flex the central battlefield span.
- Every UI label, tooltip, badge, and header string is strictly **pure ASCII**.
- Commercial narrator fallback lock stays pinned to UUID `00613a3b-6460-4b4c-81df-13b06418310e`.

### 1.1 Reference Palette Tokens

| Token | Hex | Linear/sRGB Use |
| --- | --- | --- |
| `EMBER_ORANGE` | `#F57524` | Primary forward CTAs (`Play`, `Keep 7`, `Next`), active turn glow, transform arrow |
| `BLUE_VIOLET` | `#5B5CE6` | Secondary mulligan/redraw action (`Mulligan`) |
| `CYAN_TARGET_ARC` | `#2EDBF5` | Live stack-to-target bezier arc and target indicator badges |
| `SCRIM_DARK` | `#080A10B3` | ~70% opacity dark scrim over the live 3D board during mulligan/modals |
| `KEYWORD_CARD_BG` | `#141721` | Stacked dark keyword tooltip callout cards beside hover preview |
| `SAGA_ACTIVE_GOLD` | `#F2C74D` | Active Saga chapter pip `[I]` / `[II]` / `[III]` border and label |
| `LOYALTY_BADGE_BG` | `#1C1A29` | Planeswalker loyalty badge `[LOY N]` shield background |

---

## 2. Reference Surface Mapping

| # | Surface | Reference Video | Normalized Anchor `(x, y, w, h)` | Primary Parity Elements |
| --- | --- | --- | --- | --- |
| 1 | Home + Slide-Out Play Blade | `ZvNnTWRy3xU` | Divider `x=0.78`; Blade `(0.78, 0.00, 0.22, 1.00)` | Glowing ember-orange `Play` pill, vertical divider glow at `x=78%`, format tabs, deck preview |
| 2 | Visual / Brawl 100-Card Deckbuilder | `ZvNnTWRy3xU` | Commander `(0.01, 0.10, 0.15, 0.34)`; Columns `(0.17, 0.10, 0.75, 0.78)`; Lands `(0.92, 0.10, 0.07, 0.78)` | Dedicated left Commander slot, CMC `1..7+` stacked columns, collapsed right Lands column |
| 3 | Over-Board London Mulligan | `ZvNnTWRy3xU` | Scrim `(0.00, 0.00, 1.00, 1.00)`; Fan `(0.12, 0.26, 0.76, 0.44)` | ~70% dark scrim over live 3D board, `"You Go First"`, `View Battlefield`, arced 7-card fan, blue-violet `Mulligan` + ember-orange `Keep 7` |
| 4 | Right-Side Stepped Stack Cascade | `yFKHBqo8kPE` | Dock `(0.79, 0.16, 0.20, 0.56)` | Top-most next-to-resolve card in front, stepped depth edges behind, dark `[N]` count pill, `>` / `<` collapse toggle, cyan targeting arc |
| 5 | Two-Tier Priority / Phase Stops | `yFKHBqo8kPE` | Rail `(0.62, 0.84, 0.37, 0.15)` | Horizontal Opponent/Own phase stop pips, ember-orange `Next` CTA, `>>` Pass Turn toggle, `F2` / `F6` / `Ctrl` Full Control |
| 6 | DFC `"TRANSFORMS INTO"` + Keyword Cards + Saga / PW | `yFKHBqo8kPE` | Preview `(0.02, 0.18, 0.34, 0.56)` or right inspector rail | Side-by-side `Front -> Back` preview under `TRANSFORMS INTO`, stacked dark keyword tooltip cards, Saga `[I] [II] [III]` pips, `[LOY N]` badge |

---

## 3. Detailed 16:9 Surface Contracts

### 3.1 Home + Slide-Out Play Blade

- **Top Nav Rail:** `(0.00, 0.00, 1.00, 0.07)` - Home, Profile, Decks, Packs, Store, Settings tabs left-aligned; currency/status pills right-aligned.
- **Vertical Glowing Divider:** Exact `x = 0.78` (`1498px` at `1920px` wide), `2px` core stroke in `EMBER_ORANGE` / cyan rim with subtle fade at top and bottom.
- **Slide-Out Play Blade:** `(0.78, 0.07, 0.22, 0.93)` - Opens smoothly over the right edge without hiding the hero character/board backdrop (`0ms` instant skip supported for deterministic tests).
- **Primary `Play` Pill:** Bottom-right anchor `(0.81, 0.86, 0.16, 0.09)` - Rounded pill in `EMBER_ORANGE` with high-contrast label `"Play"`.
- **Format Modes:** Play, Ranked, Brawl/Commander, Limited, Color Challenge stacked inside `(0.80, 0.11, 0.18, 0.44)`.
- **Deck Preview Strip:** `(0.80, 0.58, 0.18, 0.24)` showing active commander/cover card, legality pill, and deck switcher button.

### 3.2 Visual / Brawl 100-Card Deckbuilder

- **Header & Filter Bar:** `(0.00, 0.00, 1.00, 0.09)` - Search box, WUBRG color-identity filter pips, format badge (`Commander / Brawl 100`), card count pill (`100/100`).
- **Dedicated Left Commander Slot:** `(0.01, 0.10, 0.15, 0.34)` - Isolated framed card slot pinned left of the mana curve, displaying color identity pips, companion toggle below `(0.01, 0.46, 0.15, 0.18)`, and legality/synergy summary `(0.01, 0.66, 0.15, 0.22)`.
- **CMC `1..7+` Stacked Columns:** `(0.17, 0.10, 0.74, 0.78)` - Seven equal vertical stacks labeled `1`, `2`, `3`, `4`, `5`, `6`, `7+` (`0`-cost non-lands folded left of `1` when present). Each card overlaps vertically with title bar and mana pips visible.
- **Collapsed Lands Column:** `(0.92, 0.10, 0.07, 0.78)` - Slim right-edge vertical strip summarizing total land count (`Lands [37]`) with click-to-expand drawer for duals/basics/utility lands.
- **Bottom Action Bar:** `(0.00, 0.89, 1.00, 0.11)` - Curve histogram thumbnail, mana-pip distribution bar, `Export`, `Import`, and `Done` CTA.

### 3.3 Over-Board London Mulligan

- **Dark Scrim:** Full viewport `(0.00, 0.00, 1.00, 1.00)` rendered at ~70% dark opacity (`alpha = 0.70`) directly over the live 3D battlefield so seat order, opening backdrop, and battlefield terrain stay dimly visible.
- **Turn-Order Banner:** `(0.34, 0.11, 0.32, 0.07)` - High-contrast centered header: `"You Go First"` (or `"You Go Second"` / seat index `"Seat N"` in 4-player Commander pods).
- **View Battlefield Toggle:** Top-right pill `(0.80, 0.11, 0.14, 0.06)` labeled `"View Battlefield"` that temporarily hides the scrim/fan so the player can inspect the board before deciding.
- **Arced 7-Card Fan:** `(0.12, 0.26, 0.76, 0.44)` - Up to 7 cards laid along a gentle parabolic arc (outer cards angled slightly downward, center card upright and largest). Clicking a card toggles bottom-selection state during London Mulligan bottoming (`Keep N`).
- **Decision CTAs:** Bottom-center pair `(0.32, 0.76, 0.36, 0.10)`:
  - Left button: **blue-violet** (`BLUE_VIOLET`) `"Mulligan"` (secondary redraw action).
  - Right button: **ember-orange** (`EMBER_ORANGE`) `"Keep 7"` (or `"Keep N"` after mulligans taken).

### 3.4 Right-Side Stepped Stack Cascade

Implemented in `crates/ef-arena-bevy-gui/src/ux_overlays.rs` (`spawn_stack_and_priority_panel`).

- **Expanded Dock:** `(0.79, 0.16, 0.20, 0.56)` - Right-edge floating stack tower aligned opposite the player's hand center.
- **Header Controls:**
  - Dark pill count badge `[N]` (`StackCascadeCountBadge`) showing live item count in high-contrast monospace/caps framing.
  - Collapse / Expand toggle button (`StackCascadeToggleButton`) rendered right beside the count pill: `">"` collapses to the right rail (`expanded = false`); `"<"` expands back out (`expanded = true`).
- **Stepped Depth Geometry:**
  - The top-most next-to-resolve entry (`rank == 1`, `TOP1`) renders **in front** as the full-width focal card with seat color-coded border, kind label, mana cost, oracle preview, and cyan targeting arc indicator (`"ARC -> <targets>"` in `CYAN_TARGET_ARC`).
  - Older stack items sit **behind** as stepped edge strips (`StackCascadeBackEdge`, capped at `3` visual depth edges, stepped `4px` horizontally and `2px` vertically per depth layer) so the player reads LIFO depth at a glance without covering the center battlefield.
  - When collapsed (`expanded = false`), stepped card layers and back edges are hidden while the dark `[N]` count pill, `"<"` expand toggle, top-item summary line, and priority buttons remain accessible.
- **Cyan Targeting Arc:** Stack items with `target_links` display explicit `CYAN_TARGET_ARC` (`#2EDBF5`) arc markers (`"ARC -> <target>"`) correlating with the tabletop bezier arrow overlay.
- **Existing Contracts Preserved:** Header text still contains `"LIFO Stack (N item(s) - top resolves next)"` (or `"Stack (Empty)  |  Priority Strip"`), and priority buttons retain exact labels `"Respond"`, `"Resolve Top"`, `"Auto-Pass F2"`, `"Pass Turn F6"`, and `"Hold Full Control"`.

### 3.5 Two-Tier Priority / Phase Stops

Implemented across `spawn_dual_phase_stops_row` and bottom HUD rails.

- **Upper Tier (Opponent Turn Stops):** Horizontal row of clickable phase stop pips (`UPK`, `DRW`, `M1`, `COM`, `ATK`, `BLK`, `DMG`, `M2`, `END`), highlighted in amber when active.
- **Lower Tier (Own Turn Stops):** Mirror horizontal row directly alongside or below, highlighted in emerald when active.
- **Primary Action CTA:** Bottom-right anchor `(0.84, 0.85, 0.14, 0.08)` - Ember-orange (`EMBER_ORANGE`) `"Next"` / `"Resolve"` pill advancing the active priority window or confirming selected actions.
- **Pass Turn Toggle:** Adjacent pill `(0.76, 0.85, 0.07, 0.08)` labeled `">>"` (maps to `F6` Auto-Pass Until End Step), paired with `F2` Auto-Pass Stack and `Ctrl` Hold Full Control.
- **Active Step Indicator:** Currently active phase pip pulses with a bright rim; yielding (`F2`/`F6`) visually marks skipped steps while Full Control overrides auto-pass unconditionally.

### 3.6 DFC `"TRANSFORMS INTO"` Hover Preview, Keyword Callouts, Saga Pips & Planeswalker Loyalty

Implemented in `crates/ef-arena-bevy-gui/src/ux_overlays.rs` (`spawn_enhanced_card_inspector`).

- **Side-by-Side DFC `"TRANSFORMS INTO"` Preview:**
  - Shown whenever `card.is_double_faced()` (`back_face.is_some()`).
  - Header bar (`DfcTransformHeader`) centered above both faces displaying `"TRANSFORMS INTO"` and `"Front -> Back"`.
  - Horizontal pair (`DfcFacePreviewCard`) rendering the **Front** face card on the left, a centered ember-orange `"->"` transform arrow, and the **Back** face card on the right. Active inspected face receives a bright gold border; inactive face uses a muted border so flip state reads instantaneously.
  - Existing `"Flip Face"` button, `"[Front]"` / `"[Back]"` title suffix, zoom `+/-`, `"Rulings"` toggle, and `"Unpin"` button remain preserved verbatim.
- **Stacked Dark Keyword Tooltip Cards:**
  - Rendered right beside / beneath the preview as a vertical stack (`DfcKeywordTooltipStack`) of dark bordered cards (`DfcKeywordTooltipCard`, background `KEYWORD_CARD_BG`).
  - Deduplicates keywords case-insensitively across the active face (and back face on DFCs), capped at 6 callout cards to prevent inspector overflow.
  - Each card pairs the keyword title (teal) with a concise pure-ASCII Comprehensive Rules gloss (e.g. `Flying -> "Can only be blocked by creatures with flying or reach."`).
- **Saga Chapter Pip Indicator (`[I] [II] [III]`):**
  - Triggered when `type_line` contains `"Saga"` (case-insensitive).
  - Parses highest Roman numeral chapter (`I..=VI`) from oracle text; defaults to `3` when no chapter numeral is present.
  - Renders `SagaChapterPipRow` with ordered `SagaChapterPip` pills (`[I]`, `[II]`, `[III]`, ...). Completed chapters (`chapter < lore`) highlight emerald, the active chapter (`chapter == lore`) highlights `SAGA_ACTIVE_GOLD`, and upcoming chapters stay muted.
- **Planeswalker Loyalty Badge (`[LOY N]`):**
  - Triggered when `counters` contains a `"loyalty"` entry (case-insensitive) or `face.loyalty` is `Some(n)`.
  - Renders `PlaneswalkerLoyaltyBadge(n)` displaying `"[LOY N]"` on `LOYALTY_BADGE_BG` with gold shield border. Live `"loyalty"` counter values take precedence over printed starting loyalty.

---

## 4. Non-Regression and Verification Checklist

- Pure ASCII verified across `docs/game/MTG_ARENA_GUI_PARITY_SPEC.md`, `ux_overlays.rs`, and `g95_arena_stack_hover_tests.rs`.
- `#![forbid(unsafe_code)]` and `wasm32`-clean (zero OS/filesystem/network calls).
- Zero hidden-information leaks and zero spoiler leaks; Commercial narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e` preserved.
- Automated headless Bevy UI test coverage in `crates/ef-arena-bevy-gui/tests/g95_arena_stack_hover_tests.rs`:
  - Stack Cascade `[N]` dark pill badge, `TOP1` front card, stepped back edges, cyan targeting arc, and `>` / `<` collapse toggle.
  - Side-by-side DFC `"TRANSFORMS INTO"` dual-face preview and stacked dark keyword callout cards.
  - Saga chapter pips `[I] [II] [III]` active/completed/upcoming state transitions.
  - Planeswalker loyalty badge `[LOY N]` from both starting loyalty and live counters.
  - Pure-ASCII check on all rendered inspector and stack overlay text.
