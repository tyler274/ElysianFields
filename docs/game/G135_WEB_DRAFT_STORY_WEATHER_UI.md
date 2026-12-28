# G135 Web Draft, Story Campaign & Weather Thunder Delay UI

Summary of the live `#campaign-modal` added to `crates/ef-wasm-web-client/web/`.

## Features Added

1. **Modal Containment & Topbar Trigger (`#campaign-open-btn` / `#campaign-modal`)**:
   - Reuses `.modal-backdrop .g77-modal { max-height: calc(100vh - 48px); overflow-y: auto; }`
     with `#campaign-modal .g77-modal-body` inner scrolling so the modal stays
     contained inside `1318x768` with zero viewport overflow.
2. **8-Seat Booster Draft Pod**:
   - Interactive pack picking across P1P1..P1P15 -> P2 -> P3 rollover (45 cards),
     passing direction indicator (`Left` / `Right` / `Left`), pool count,
     W/U/B/R/G color counters, status badge, and `Reset Pod`.
3. **HSR 6-Chapter Story Campaign**:
   - Chapters: `Jarilo-VI`, `Xianzhou Luofu`, `Penacony`, `Amphoreus`,
     `Herta Space Station`, and `Astral Express Interlude`.
   - Per-chapter unlock/lock toggle, `Spoiler Firewall: Active` badge, and zero
     literal gated v4.x name tokens.
4. **Weather & Acoustic Thunder Delay**:
   - Storm intensity / rain wetness slider (`0..100%`) mapped to `Dry`, `Mist`,
     `Drenched`, and `Storm-Soaked`.
   - Lightning distance slider (`0..5000 m`) computing thunder delay strictly
     as `distance_m / 343` seconds (343 m/s speed of sound).
   - `Trigger Lightning` button displaying live flash-to-thunder countdown.

## Verification

- Added `tests/g135_draft_story_weather_ui_tests.rs` (3 regression tests).
- Preserved all existing `qa_w10`, `qa_w11`, `g133`, and `g134` tests.
- Zero external URLs, pure offline clean-room assets.
