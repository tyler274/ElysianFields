# G140.304 Watermark Button Clearance Polish

## Problem (Desktop Vulkan Visual QA Pass #19)
In `pass_19/02_deckbuilder.png` and `pass_19/03_lobby_rule0.png`, the Pass #18
fix (`4760f1db`) cleared the top-left header titles, but right-anchoring
`DECKBUILDER` and `POD LOBBY` inside the top header rows (`top: -2px`) left
faint tail letters (`DER` / `BBY`) behind the top-right action buttons
(`Import / Export`, `Motion: Full`, `Skip 0ms`).

## Fix
1. `crates/ef-arena-bevy-gui/src/kinetic_foreground.rs`:
   - Replaced `KineticGhostPlacement::top_px: f32` with `top_px: Option<f32>`
     and `bottom_px: Option<f32>`.
   - Preserved `MainMenuShell` (`ELYSIAN FIELDS`) placement unchanged
     (`left: 12px, top: -4px, max_opacity: 0.16`).
   - Anchored `LobbyShell` (`POD LOBBY`) and `DeckbuilderHeader`
     (`DECKBUILDER`) to the bottom-right corner (`left: Auto, top: Auto,
     right: 18px, bottom: 14px, offset_px: [0.0, 0.0], max_opacity: 0.08`) so
     they completely clear both top-left titles and top-right action buttons.
2. `crates/ef-arena-bevy-gui/src/ui.rs`:
   - Moved `spawn_kinetic_ghost_layer` for `POD LOBBY` and `DECKBUILDER` out of
     their clipped top header rows into the full-height outer shell containers
     (`LobbyShell` and `DeckbuilderRootMarker`), both of which carry `Node` and
     `Overflow::clip()`, preserving zero `B0004` warnings and preventing bottom
     clipping.

## Verification
- Updated `kinetic_foreground::ghost_watermark_tests`:
  - `lobby_and_deckbuilder_watermarks_clear_top_bar_buttons_and_cap_opacity`
  - `spawn_kinetic_ghost_layer_applies_clamped_opacity_and_bottom_right_anchor`
- Run offline gates (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`):
  - `cargo fmt -p ef-arena-bevy-gui -- --check`
  - `cargo clippy -j 2 -p ef-arena-bevy-gui --lib --tests --offline --locked -- -D warnings`
  - `cargo test -j 2 -p ef-arena-bevy-gui --lib ghost_watermark_tests --offline --locked`
  - `cargo test -j 2 -p ef-arena-bevy-gui --test kinetic_foreground_tests --offline --locked`
  - `python3 scripts/check_wall.py`
  - `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
  - Clean-room diff scan
