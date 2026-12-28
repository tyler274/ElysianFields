# G133 Web Draw-Odds Overlay, Zero-Restart Settings/VRAM Modal & Banter Strip

Summary of browser client HUD additions in `crates/ef-wasm-web-client/web/`.

## Features Added

1. **Live Arena Draw-Odds Overlay (`#act-odds-btn` / `#odds-modal`)**:
   - Computes hypergeometric `P(X >= 1)` for next 1 and next 3 draws across
     Lands, Creatures, Spells, and Synergy strictly from the viewing player's
     remaining library and public zones (`computeViewerDrawOdds`).
   - Displays a `Decklist Visibility: Open/Closed` privacy badge reflecting
     active Rule-0 visibility with zero opponent library peeking.
2. **Zero-Restart Live Settings + VRAM Budget Estimator (`#settings-open-btn` / `#settings-modal`)**:
   - Instant runtime toggles for Quality Tier (`Low`/`Medium`/`High`/`Ultra`),
     Neural PT / Solari mode, Rain & Wetness, 3D Binaural Audio, Auto-Pass
     Default, and Reduced Motion applied directly to `document.body.dataset`.
   - Live color-coded VRAM usage meter (`MB / Budget MB`, `Safe`/`Warn`/`Over`).
3. **Toggleable Character Banter Strip (`#act-banter-toggle` / `#character-banter-strip`)**:
   - Single-line `white-space: nowrap` status strip with persona badge, toggled
     via `Banter: ON/OFF`, honoring `reduced_motion` and `body.inspector-open`
     clearance (`padding-right: min(352px, 27vw)`).

## Verification

- All existing `qa_w10_web_fixes_tests` and `qa_w11_web_fixes_tests` preserved.
- Added `tests/g133_odds_settings_hud_tests.rs` (3 regression tests).
- Zero external URLs, pure offline clean-room assets.
