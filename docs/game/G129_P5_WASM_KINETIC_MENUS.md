# G129 Persona 5 / Metaphor / ZZZ Kinetic WASM Menus

## Summary

Upgraded `crates/ef-wasm-web-client/web/` (`index.html`, `styles.css`, `app.js`) with a live zero-restart kinetic menu theme engine defaulting to **`PunkCutout` (Persona 5)** while preserving all existing DOM IDs, `data-nav` routes, `Play Land` behavior, hover-tooltip listener, modals, and Tabletop handlers.

## Presets & Controls

- **`punk-cutout` (Default)**: High-contrast crimson (`#e60023`), obsidian (`#0d0d12`), ivory (`#f7f3ea`), and brushed gold (`#d4af37`) palette with jagged `clip-path: polygon(...)` diagonal buttons and menu cards, a slowly rotating CSS halftone starburst backdrop behind `.hero`, spring-overshoot hover transitions (`cubic-bezier(0.34, 1.56, 0.64, 1)`), and a diagonal slash screen-wipe (`#kinetic-slash-wipe`) when switching screens.
- **`painterly-serif`**: Warm gilded parchment/indigo palette with double-ruled borders and serif hero/card typography.
- **`sticker-orbit`**: Bold electric-yellow (`#f5ff2e`), cyan (`#00e5ff`), coral (`#ff3e6c`), and charcoal (`#111319`) rounded pop-sticker aesthetic with offset shadows.
- **Reduced Motion Toggle (`#reduced-motion-toggle-btn`)**: Persisted safely in `localStorage` (`ef_kinetic_theme`, `ef_reduced_motion`) inside `try/catch` and honoring `prefers-reduced-motion: reduce`. Disables starburst spin, slash wipe, and hover transform springs.

## Preserved Contracts

- All existing topbar navigation (`data-nav="MainMenu|Deckbuilder|Lobby|Tabletop"`), modal triggers, and card/hand/command-zone handlers remain untouched.
- Tabletop cards, hand rows, and modals are intentionally unskewed for maximum readability.
- Zero duplicate hover-tooltip listeners; single `mouseenter`/`mouseleave` binding in `bindTabletop` preserved verbatim.
