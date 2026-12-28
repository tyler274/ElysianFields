# G140 WASM Tooltip and Inspector Drawer Overlap Fix (QA-W27-01)

## Root Cause

When `#inspector-drawer` was open (`body.inspector-open`), hovering a hand card carrying
keywords rendered the fixed bottom-right `#card-keyword-tooltip` directly over the lower half
of `#inspector-drawer` (`336 x 116.25 px` overlap) and also triggered the tooltip-offset
`.toast-stack` selector.

## Fix

- `crates/ef-wasm-web-client/web/styles.css`:
  - Added `body.inspector-open #card-keyword-tooltip` to the `display: none !important;` rule
    so hover tooltips stay suppressed whenever the inspector drawer is open.
  - Scoped the tooltip-clearance `.toast-stack` selectors with `body:not(.inspector-open)` so
    the drawer-docked `.toast-stack` rule remains in effect cleanly.
- `crates/ef-wasm-web-client/web/app.js`:
  - Guarded `renderKeywordInspectorTooltip`, `showTooltipFor`, and the deferred hover callback
    against `document.body.classList.contains("inspector-open")` (calling `hideTooltip()`).
  - Invoked `window.__efRenderKeywordInspectorTooltip(null)` immediately when opening the
    inspector drawer so any previously visible hover tooltip dismisses at once.
- `crates/ef-wasm-web-client/tests/qa_w11_web_fixes_tests.rs`:
  - Added `keyword_tooltip_suppressed_while_inspector_drawer_open`.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-wasm-web-client -- --check`
- `cargo test -j 2 -p ef-wasm-web-client --test qa_w11_web_fixes_tests --offline --locked`
- `python3 scripts/check_wall.py`
- Clean-room diff scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
