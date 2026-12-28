# G140.36 Card Renderer Core QA

## Scope

Adds integration QA (`crates/ef-card-renderer-core/tests/g140_card_renderer_core_qa_tests.rs`)
verifying the platform-neutral card frame composer and renderer invariants:

- **Frame geometry & non-overlap**: validates `canonical_card_frame_boxes`, monotonic oracle
  font downscaling under longer text, `showcase_card_renderer_core` across all 5 LODs, exact
  `0..=10_000` bps containment, and deterministic scene digests.
- **Mana pips, keyword badges & foil slot**: verifies `parse_mana_cost`, left-to-right
  non-overlapping `IconKind::ManaPip` layout, `LayerRole::KeywordBadge` counts, and conditional
  `LayerRole::FoilSheen` emission.
- **Pure-ASCII & SVG safety**: confirms `sanitize_scene_for_ascii` scrubs em/en dashes and curly
  quotes, and `render_card_svg_from_scene` emits well-formed, script-free pure-ASCII SVG.
