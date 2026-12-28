# G140 Tabletop HUD Layout Bounds, Phase Stops, and Readout QA

Integration QA suite added at
`crates/ef-tabletop-hud-ux/tests/g140_tabletop_hud_ux_qa_tests.rs` exercising
`ef-tabletop-hud-ux` public APIs (note: commander-tax ledger logic lives in
rules/oracle crates, while `ef-tabletop-hud-ux` owns responsive HUD layout,
safe-area containment, phase-stop/priority strip presentation, and mana/odds
readouts).

## Verified Invariants

1. **Responsive Viewport, Safe-Area, Scale & Panel Containment**:
   - Validates `clamp_hud_viewport_pure` (`320..=7_680`),
     `clamp_hud_scale_bps_pure` (`5_000..=20_000` bps),
     `scale_dimension_bps_pure`, safe-area containment across
     `1280x720`, `1318x768`, and `1440x900`, `compute_odds_overlay_layout`
     non-empty bounds, and fail-closed `EmptyPanel`,
     `PanelCoordinateOverflow`, and `PanelOutsideViewport` errors.
2. **Phase Stops, Priority Strip & Mana Readouts**:
   - Confirms `build_phase_strip` flags active step and configured stops,
     `build_stack_and_priority_hud` produces pure-ASCII priority labels, and
     `format_mana_cost` emits clean pure-ASCII mana notation.
3. **Collapsed Pill & Showcase Determinism**:
   - Checks `build_collapsed_pill` pure-ASCII label, deterministic
     `run_tabletop_hud_ux_showcase()` digest, and pure-ASCII JSON output.
