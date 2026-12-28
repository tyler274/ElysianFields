# Kinetic Menu & GUI Vector Art Pack

Directory: `assets/ui/kinetic/` (12 original clean-room vector SVGs)
Validator: `crates/ef-procedural-card-art/src/kinetic_menu_art.rs`

## Asset Manifest

| File | Style Family | `viewBox` |
| --- | --- | --- |
| `p5_starburst_backdrop.svg` | Kinetic Slash | `0 0 800 450` |
| `p5_slash_divider.svg` | Kinetic Slash | `0 0 640 80` |
| `p5_callout_badge.svg` | Kinetic Slash | `0 0 280 96` |
| `p5_commander_crest.svg` | Kinetic Slash | `0 0 200 200` |
| `p5_deckbuilder_emblem.svg` | Kinetic Slash | `0 0 200 200` |
| `p5_lapidary_gem_crest.svg` | Kinetic Slash | `0 0 200 200` |
| `p5_roguelike_skull_crown.svg` | Kinetic Slash | `0 0 200 200` |
| `p5_settings_gear_shard.svg` | Kinetic Slash | `0 0 200 200` |
| `p5_autopass_bolt.svg` | Kinetic Slash | `0 0 200 200` |
| `p5_mana_wheel_pentagon.svg` | Kinetic Slash | `0 0 200 200` |
| `metaphor_filigree_frame.svg` | Ornamental Filigree | `0 0 400 260` |
| `zzz_sticker_burst_tag.svg` | Sticker Burst | `0 0 240 120` |

## Safety & Hygiene Guarantees

- Pure ASCII XML with explicit `viewBox` and bounded size (`<= 16_384` bytes).
- Strict geometric element allowlist (`svg`, `defs`, `linearGradient`,
  `radialGradient`, `stop`, `g`, `path`, `polygon`, `polyline`, `rect`,
  `circle`, `ellipse`, `line`).
- Zero `<script>`, `<text>`, `<foreignObject>`, `<image>`, inline event
  handlers, external URLs, or watermarks.
- Deterministic 16-hex pack digest reusing `ef_core::digest::fnv1a_64`.

## Formal Proof Harnesses

- `proof_svg_byte_size_guard_exact` (zero escape primitives)
- `proof_svg_tag_allowlist_blocks_script_and_text` (zero escape primitives)
