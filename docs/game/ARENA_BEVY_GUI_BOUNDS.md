# Arena Bevy GUI Layout and Modal Bounds

## Scope

Adds pure-integer vertical band non-overlap and modal viewport containment invariants in
`ef-arena-bevy-gui::gui_layout_and_modal_bounds` (`#![forbid(unsafe_code)]`, zero floats,
zero unordered maps, zero wall-clock or PRNG calls, pure ASCII):

- **`gui_screen_band_layout_pure` & `validate_screen_vertical_non_overlap_pure`**:
  - `MainMenu`: toggle bar hidden (`y = 46..70` anchor reserved), modal overlay `top = 74`.
  - `LiveTabletop`: banter ticker `y = 54..80`, toggle bar `y = 86..110`, modal overlay `top = 114`
    (strictly `bar_top > ticker_bottom` and `overlay_top > bar_bottom`).
  - `Deckbuilder`, `MultiplayerLobby`, `MulliganModal`, `MatchSummary`: toggle bar hidden,
    overlay anchor `top = 74`.
  - Verified directly against `modal_parity_layout_for_screen` on `1280x720` and `1440x900`.
- **`clamp_modal_rect_to_viewport_pure`**:
  - Guarantees `x + width <= vp_w` and `y + height <= vp_h` with checked integer arithmetic
    for all `u32` inputs.

## Zero-Escape Kani Harnesses (`2`)

1. `kani_screen_vertical_bands_strictly_non_overlapping`
2. `kani_modal_rect_clamp_contained_and_overflow_safe`
