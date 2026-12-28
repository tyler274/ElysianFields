# G140.1 Web Kinetic Menu Polish

Strictly additive CSS polish appended to `crates/ef-wasm-web-client/web/styles.css` using GPU-composited properties only (`transform`, `opacity`, `clip-path`).

## Additions

- **Active-tab accent sheen & hover lift**: skewed `::before` light sweep on active `.nav-btn` and `.campaign-tabs` tabs, beveled `clip-path`, and smooth `translate3d` hover lift/press feedback on navigation tabs, theme chips, and modal/topbar buttons.
- **Theme-aware accents**: tailored sheen and tooltip border palettes for `punk-cutout`, `painterly-serif`, and `sticker-orbit`.
- **Modal header diagonal ribbon glint**: subtle `::after` diagonal glint clipped by `overflow: hidden` on `.modal-header` and `.g77-modal-header` so no horizontal scrollbar appears.
- **Keyword tooltip (`#card-keyword-tooltip`)**: fixed bottom-right (`bottom: 72px`, `right: 16px`, `max-width: min(340px, calc(100vw - 24px))`, `z-index: 950`, `pointer-events: none`, opaque backdrop `rgba(10, 14, 26, 0.97)`, `box-shadow: 0 12px 32px rgba(0, 0, 0, 0.72)`, crisp neon border, clipped corners, safe wrapping), hidden via `display: none` when `[hidden]` or `[aria-hidden="true"]`.
- **Pass #24 bottom-clearance refinement**: raised tooltip offset from `bottom: 16px` to `bottom: 72px` with a higher-opacity backdrop and stronger drop shadow so it clears the bottom bar cleanly with strong legibility.
- **Reduced motion**: both `html[data-reduced-motion="true"]` and `@media (prefers-reduced-motion: reduce)` disable all keyframe animations, transitions, and hover translations cleanly.
