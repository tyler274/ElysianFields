# G141.18 Card Frame Layout & Text-Fit QA

Crate: `crates/ef-card-renderer-core`
Test suite: `crates/ef-card-renderer-core/tests/g141_card_frame_layout_qa.rs`

## Verified Invariants

1. **Canonical frame box bounds and non-overlap (`card_frame_layout_and_text_fit_bounds.rs`)**:
   - Canonical 5-slot box set (`title`, `art`, `typeline`, `oracle`, `pt_box`) passes `validate_frame_boxes_non_overlapping`.
   - Zero-width and zero-height slots return `CardFrameBoundsError::SlotOutOfBounds`.
   - Extreme `u16::MAX` coordinates/sizes avoid integer overflow via `u32` edge arithmetic in `rects_overlap_pure` and fail closed.
   - `rects_overlap_pure` is symmetric; edge-touching half-open boxes pass while 1 bps intrusion returns `CardFrameBoundsError::SlotOverlap`.
   - Extending 1 bps past `BPS_SCALE` (`10_000`) returns `CardFrameBoundsError::SlotOutOfBounds`.
2. **Dynamic oracle font step-down and truncation reporting**:
   - `estimate_oracle_capacity_chars_pure` clamps inputs outside `[65, 110]` tenths of a point (`0` and `u16::MAX`).
   - `select_oracle_font_tenths_pt_pure` stays within `[65, 110]`, steps strictly by `5` tenths of a point, is monotonically non-increasing across `[0, usize::MAX]`, and flips `fits_without_truncation` cleanly between `max_cap` and `max_cap + 1`.
   - `compute_frame_layout_report` produces deterministic FNV-1a digests that change when truncation state flips.
3. **5-LOD layout bounds, primary-slot disjointness, and determinism (`layout.rs`)**:
   - Tested across all 5 `CardRenderLod` variants (`FullInspect`, `HandCard`, `BattlefieldPermanent`, `StackItem`, `DecklistStrip`) for 9 frame variants (`MonoW`, `HybridSplit`, `ArtifactSilver`, `LandPinline`, `ColorlessTranslucent`, `PlaneswalkerTall` with 5 abilities capped to 4 rows, `SagaVertical`, `DoubleFaced` front and tapped/sick/stacked back).
   - Every layer, text box, and icon lies within `0..=10_000` bps; `primary_slot_overlaps()` is empty; repeated runs are bit-identical; `rotation_deg == 90` applies only to tapped `BattlefieldPermanent`.
4. **Extreme mana-pip reservation, SVG clipping, escaping, and ASCII parity (`svg.rs`, `ascii_fallback.rs`)**:
   - A 16-pip mana cost string keeps all emitted pips in bounds and mutually non-overlapping across all LODs (`BattlefieldPermanent` omits header pips).
   - SVG emits `<clipPath id="clip-...">` for single-line text roles and escapes XML metacharacters (`<`, `&`, `"`).
   - `build_tooltip_card_snapshot` returns pure ASCII after non-ASCII punctuation (`U+2014`).

## Follow-Up Fixes (G141.22)

1. **Resolved**: `compute_frame_layout_report` now measures `oracle_text.chars().count()` instead of UTF-8 byte length `.len()`, so multi-byte oracle text matches equivalent character-count ASCII estimates. Covered by `multibyte_oracle_uses_char_count_and_decklist_pips_clear_title_bar` (238 em-dashes / 714 bytes == 238 ASCII bytes).
2. **Resolved**: `PipLayout` now carries an explicit `min_x` bound (`600` for existing layouts, `7_400` for `DecklistStrip`). `push_mana_pips` stops at `cursor_x < spec.pip_w.saturating_add(spec.min_x)`, so 6+ mana pips on `DecklistStrip` stay strictly within `7_400..9_220` (up to 4 pips) and never enter the `title_bar` rectangle (`3_180..7_260`). Covered by `multibyte_oracle_uses_char_count_and_decklist_pips_clear_title_bar`.

## Remaining Non-Blocking Observation

1. In `svg.rs`, single-line roles (`Title`, `Typeline`, `Collector`, `Keyword`) truncate with `...`, whereas multi-line `Oracle` / `Flavor` / `LoyaltyText` / `SagaText` wrap up to `max_lines` and drop remaining words without an ellipsis indicator.

## Verification Results

- `cargo fmt -p ef-card-renderer-core -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-card-renderer-core --all-targets -- -D warnings`: PASS (0 warnings, 1.78s)
- `cargo test -j 2 --offline --locked -p ef-card-renderer-core --lib --tests`: PASS (50/50)
- `python3 scripts/check_wall.py`: PASS (3519 file(s) scanned, 0 violations)
