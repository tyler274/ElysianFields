# G140 Browser Toast and Tooltip Non-Overlap Polish

CSS layout fix in `crates/ef-wasm-web-client/web/styles.css` resolving the
22px overlap between transient bottom-right `.toast-stack` notifications and
`#card-keyword-tooltip` observed at `1318x768`.

## Root Cause

- `.toast-stack` is fixed at `bottom: 18px; right: 18px;` (max-width `340px`).
- `#card-keyword-tooltip` is fixed at `bottom: 72px; right: 16px;` (max-width
  `340px`, `z-index: 950`).
- Only `54px` of vertical clearance existed between them, so multi-line or
  stacked toasts taller than `54px` overlapped the bottom edge of
  `#card-keyword-tooltip` by roughly `22px`.

## Fix

- When `#card-keyword-tooltip` is visible
  (`body:has(#card-keyword-tooltip:not([hidden]):not([aria-hidden="true"]))`),
  `.toast-stack` shifts horizontally left to `right: min(372px, calc(100vw - 24px))`
  with `max-width: min(320px, calc(100vw - 388px))` and `transition: none`.
- At `1318x768`, `#card-keyword-tooltip` spans `x = [962, 1302]` while
  `.toast-stack` spans `x = [626, 946]`, leaving a `16px` horizontal gap with
  `0px` overlap regardless of toast or tooltip height, and also clearing
  `.inspector-drawer` (`x = [966, 1306]`) by `20px`.
- On narrow viewports (`max-width: 759px`), `.toast-stack` moves to
  `top: 72px; bottom: auto; right: 12px;` below the sticky top bar.
- When `#card-keyword-tooltip` is hidden, existing `.toast-stack` placement
  remains unchanged.
