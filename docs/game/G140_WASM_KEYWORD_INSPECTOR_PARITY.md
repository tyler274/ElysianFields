# G140 Browser WASM Keyword Inspector Parity

## Summary
Bridged inspected and hovered card keywords and ASCII-scrubbed rules text into the Browser WASM HUD view-model in `crates/ef-wasm-web-client/`, matching Desktop `ef-arena-bevy-gui::keyword_inspector_strip` parity across all 20 core MTG/Commander keywords. Zero `Cargo.toml`/`Cargo.lock` edits.

## Changes
- `crates/ef-wasm-web-client/src/card_ui.rs`:
  - Added `CORE_KEYWORD_COUNT` (`20`), `BrowserCoreKeywordId`, `BrowserKeywordEntry`, `BrowserKeywordInspectorView`, and `extract_browser_core_keywords` using case-insensitive ASCII word-boundary matching and pure-ASCII scrubbing (`U+2014`/`U+2013` -> `-`).
  - Added `#[serde(default)] pub keyword_inspector: BrowserKeywordInspectorView` to both `InspectedCardView` and `HandHoverPreview`, populated in `build_inspected_card_view` and `compute_hover_preview`.
- `crates/ef-wasm-web-client/src/browser_live_hud_adapters.rs`:
  - Added `#[serde(default)] pub keyword_inspector: BrowserKeywordInspectorView` to `BrowserLiveHudSnapshot` while keeping `BrowserLiveHudSnapshot::build(...)` backwards-compatible.
  - Added `build_with_keyword_inspector`, `with_inspected_card`, and `with_hover_preview`, recomputing `digest_fnv1a` via existing `ef_arena_deckbuilder_ui::fnv1a_64`.
- `crates/ef-wasm-web-client/src/lib.rs`:
  - Re-exported `BrowserCoreKeywordId`, `BrowserKeywordEntry`, `BrowserKeywordInspectorView`, `CORE_KEYWORD_COUNT`, and `extract_browser_core_keywords`.
- `crates/ef-wasm-web-client/tests/g140_keyword_inspector_parity_tests.rs`:
  - Added 3 integration tests covering all 20 core keywords with substring-trap resistance, ASCII scrubbing and vanilla visibility semantics, live `WasmArenaController` inspect/hover bridging into `BrowserLiveHudSnapshot`, digest determinism/reset, and legacy JSON backwards-compatibility.
