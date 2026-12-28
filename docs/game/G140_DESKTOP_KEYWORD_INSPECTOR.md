# G140.8 Desktop Card Hover / Selection Keyword Inspector Strip

## Scope

Adds a deterministic Bevy `0.20.1` Keyword Inspector Strip in
`ef-arena-bevy-gui::keyword_inspector_strip` (`#![forbid(unsafe_code)]`, pure ASCII, zero floats):

- **20 core MTG/Commander keywords** (`CORE_KEYWORDS`):
  `Flying`, `Trample`, `Haste`, `Vigilance`, `Lifelink`, `Deathtouch`, `Flash`, `Ward`,
  `Hexproof`, `Indestructible`, `Menace`, `First Strike`, `Double Strike`, `Reach`, `Defender`,
  `Scry`, `Surveil`, `Mill`, `Goad`, `Monarch`.
- **Word-boundary matcher** (`extract_core_keywords`): case-insensitive ASCII word-boundary
  matching avoiding false-positive substrings (`flyingfish`, `reaches`, `millstone`, `defenders`,
  `monarchy`).
- **State & plugin** (`KeywordInspectorState`, `KeywordInspectorAction`, `KeywordInspectorPlugin`,
  `spawn_keyword_inspector_strip`):
  - Bottom-right anchor (`right: 16px`, `bottom: 72px`, `width: 320px`, `ZIndex(62)`), cleanly
    fitting inside `1440x900` and `1280x720` opposite the left-hand modal parity panels.
  - Starts hidden (`Display::None`, zero inner nodes); every spawned parent/child entity carries
    `Node` (`0` Bevy `B0004` hierarchy warnings).
- **Live desktop mount (`ArenaBevyGuiPlugin`)**:
  - Registered alongside `ModalParityPlugin` with `clear_keyword_inspector_on_screen_change`
    auto-clearing active tooltips whenever `ArenaGuiSessionResource::gui.screen` transitions.
  - `sync_inspected_card_to_keyword_inspector` reactively bridges
    `ArenaGuiSessionResource::gui.inspected_card()` into `KeywordInspectorState` on
    `ArenaScreen::LiveTabletop` and `ArenaScreen::Deckbuilder`, tracking the last synced
    `(screen, object_id, name, oracle_text)` tuple to avoid per-frame rebuild churn, clearing
    cleanly when inspection returns to `None` or leaves an eligible screen, and keeping manual
    `KeywordInspectorAction` messages intact when no session card is tracked.
  - Verified by `crates/ef-arena-bevy-gui/tests/g140_keyword_inspector_live_tests.rs`
    (`live_inspected_card_syncs_keywords_and_clears_on_unhover_and_screen_change`) with
    startup `Display::None`, keyword-card sync (`Flying`, `Vigilance`, `Deathtouch`, `Ward`),
    vanilla-card hide, unhover clear, `Deckbuilder` sync, screen-change auto-clear, pure-ASCII
    text, and `0` `B0004` hierarchy warnings.
