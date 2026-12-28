# G134 Web Lapidary Gem-Cutting, Intaglio Forge & Raid Satchel UI

Summary of the browser Lapidary modal added to `crates/ef-wasm-web-client/web/`.

## Features Added

1. **Topbar Entry & Modal (`#lapidary-open-btn` / `#lapidary-modal`)**:
   - Registered in `ALL_MODAL_IDS` with existing Escape/Tab focus-trap support.
2. **Mineral & GemCAD Cut Selectors**:
   - Minerals: `Quartz`, `Sapphire`, `Emerald`, `Ruby`, `Diamond`, `Essex Crystal`.
   - Cuts: `Standard Round Brilliant`, `Princess`, `Starlight Cushion`,
     `Front Intaglio`, `Reverse Intaglio`.
3. **Live Optics Readout & Safety Badges**:
   - Displays Snell Critical Angle (deg), Dispersion Fire, Optical Ascendancy
     Grade (`0..=100%`), tier badge (`Standard`/`Refined`/`Masterwork`/
     `Intaglio Apex`), and `Soulbound Starter Immunity`.
4. **Extraction Raid Satchel**:
   - `Extract Safely`: banks all backpack shards and permanently vaults the
     selected cut into learned designs.
   - `Simulate Raid Wipe`: forfeits riskable backpack shards only while
     preserving banked shards, learned intaglio designs, and Soulbound Starter
     Decks.

## Verification

- All existing `qa_w10`, `qa_w11`, and `g133` tests preserved.
- Added `tests/g134_lapidary_forge_ui_tests.rs` (3 regression tests).
- Zero external URLs, pure offline clean-room assets.
