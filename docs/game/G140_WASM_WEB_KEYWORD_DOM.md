# G140 Browser WASM Keyword Inspector DOM Wiring

## Summary
Wired the Rust `keyword_inspector` view-model (`InspectedCardView`, `HandHoverPreview`, and `BrowserLiveHudSnapshot`) into `crates/ef-wasm-web-client/web/app.js` and `crates/ef-wasm-web-client/web/styles.css` so hovering or inspecting a card in the Browser WASM client renders the 20-keyword explainer strip matching Desktop `ef-arena-bevy-gui::keyword_inspector_strip` parity.

## Changes
- `crates/ef-wasm-web-client/web/app.js`:
  - Added `mountKeywordInspectorSection(drawer, inspector)` rendering core keyword chips and scrubbed rules text inside `#inspector-drawer` strictly via `document.createElement` and `textContent` (zero `innerHTML` injection).
  - Added `renderKeywordInspectorTooltip(inspector)` (exposed as `window.__efRenderKeywordInspectorTooltip`) and `findAuthoritativeInspector(cardEl)` inside the `#card-keyword-tooltip` controller so authoritative Rust `keyword_inspector` payloads take precedence over DOM regex scraping, falling back cleanly when hovering non-session cards.
  - Wired tooltip sync into `renderInspectorDrawer()` and `applyHoverPreviewDom(nextState)` while keeping existing `#card-keyword-tooltip` / `.toast-stack` non-overlap intact.
  - Extended `renderMatches(...)` to render optional `.tooltip-rules` strictly via `textContent`.
- `crates/ef-wasm-web-client/web/styles.css`:
  - Added styling for `.keyword-inspector-section`, `.keyword-inspector-label`, `.keyword-chip-list`, `.keyword-chip`, `.keyword-chip-desc`, and `.tooltip-rules`.
