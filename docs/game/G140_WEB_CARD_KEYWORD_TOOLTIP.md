# Web Card Hover Keyword Breakdown Tooltip

Adds a delegated, safe-DOM MTG/Commander keyword breakdown tooltip to the browser WASM client.

## Changes

- `crates/ef-wasm-web-client/web/index.html`: Adds `<div id="card-keyword-tooltip" role="tooltip" aria-hidden="true" hidden></div>`.
- `crates/ef-wasm-web-client/web/app.js`: Appends a strictly additive IIFE attaching delegated `mouseover`, `focusin`, `mouseout`, `focusout`, and `Escape` listeners for `.card`, `[data-card-name]`, `.hand-card`, `.hand-card-shell`, `.hand-card-btn`, `.battlefield-card`, `.perm-tile`, `.draft-card`, and `.goldfish-card-chip`.
- Keyword scanning checks `data-rules-text`, `data-keywords`, `aria-label`, `title`, element `textContent`, enclosing `.hand-card-shell` `textContent`, and `#hover-preview-bar` `textContent` (including a `setTimeout(..., 0)` retry cancelled on leave/`Escape` so existing hover handlers finish updating `#hover-preview-bar` first).

## Safety & Coverage

- Uses `document.createElement` and `textContent` exclusively (zero `innerHTML` with untrusted content).
- Fails quietly if `#card-keyword-tooltip` or card elements are absent.
- Covers 20 core keywords: `Flying`, `Trample`, `Haste`, `Vigilance`, `Lifelink`, `Deathtouch`, `Flash`, `Ward`, `Hexproof`, `Indestructible`, `Menace`, `First Strike`, `Double Strike`, `Reach`, `Defender`, `Scry`, `Surveil`, `Mill`, `Goad`, and `Monarch`.
