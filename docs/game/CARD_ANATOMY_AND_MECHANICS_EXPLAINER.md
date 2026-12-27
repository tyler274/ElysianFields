# Card Anatomy Spec, Mana-Font Tokenizer & Nested Mechanics Explainer

This document specifies the pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean
card presentation model added to `crates/ef-arena-ux/src/card_anatomy.rs`.
Both the desktop Bevy UI shell and the standalone browser WASM frontend consume
this single deterministic data contract (`CardRenderSpec`) without duplicating
symbol tables, layout wrapping math, or mechanic reminder copy.

## 1. Reusable `CardRenderSpec` Anatomy

`CardRenderSpec` mirrors the standard physical card layout (`252 x 352` logical
units, `63 mm x 88 mm` scaled by `4x`):

| Slot | Struct / Field | Contents |
| --- | --- | --- |
| Title bar | `CardTitleBar` | Card name, optional subtitle, right-aligned `mana_cost_strip` (`Vec<ManaGlyphSpec>`) |
| Art window | `ArtFrameSlot` | Offline `asset_key`, aspect ratio (BPS), `(focal_x_bps, focal_y_bps)` crop, artist credit |
| Type bar | `TypeBarSpec` | Supertypes, core types, subtypes, color indicator pips, canonical ASCII `formatted_line` (`" - "`) |
| Rarity & gem badge | `RarityBadgeSpec` | `CardRarity`, set code, collector number, `IntaglioGemTier` (`None`, `FrontTable`, `ReversePavilion`, `EssexCrystal`), bonus summary |
| Oracle text box | `OracleTextBoxSpec` | Raw text, inline `Vec<InlineTextToken>`, layout `OracleTextBoxParams`, solved `OracleTextFit` |
| Flavor divider | `Option<FlavorDividerSpec>` | Optional flavor text and separator-rule toggle |
| Stat box | `Option<StatBoxSpec>` | `PowerToughness { power, toughness }`, `Loyalty { value }`, or `Defense { value }` |
| Surface FX | `CardSurfaceFlags` | `FoilFinish`, `wetness_bps` (`0..=10_000`), `rain_droplets`, `showcase_border`, `tapped` |
| Mechanics explainer | `Vec<MechanicExplainerCard>` | Bounded, ordered, duplicate-free reminder cards with CR references |

## 2. Inline Mana & Symbol Tokenizer

`tokenize_inline_text` performs a single-pass `O(n)` scan with a bounded brace
lookahead (at most 7 bytes) so unclosed `{`, nested `{`, empty `{}`, and unknown
tokens stay literal text with zero panics or quadratic behavior.

Supported symbol families:

- Colored & colorless mana: `{W}`, `{U}`, `{B}`, `{R}`, `{G}`, `{C}`
- Generic & variable mana: `{0}`..`{20}`, `{X}`
- Action symbols: `{T}` (tap), `{Q}` (untap)
- Hybrid mana: `{W/U}`, `{W/B}`, `{U/B}`, `{U/R}`, `{B/R}`, `{B/G}`, `{R/G}`, `{R/W}`, `{G/W}`, `{G/U}` (either order)
- 2-brid mana: `{2/W}`, `{2/U}`, `{2/B}`, `{2/R}`, `{2/G}`
- Phyrexian mana: `{W/P}`, `{U/P}`, `{B/P}`, `{R/P}`, `{G/P}`, `{C/P}`
- Special counters/sources: `{S}` (snow), `{E}` (energy)

Each resolved `ManaGlyphSpec` carries:

1. `css_class` matching Andrew Gioia's `mana-font` conventions (for example `ms ms-wu ms-cost ms-split ms-shadow`).
2. `pua_primary` (and optional `pua_secondary` for split glyphs) using exact `mana-font` Unicode Private Use Area codepoints (`U+E600..=U+E907`).
3. `vector_glyph_id` providing a clean-room vector fallback identifier (for example `ef_glyph_mana_w`, `ef_glyph_hybrid_wu`, `ef_glyph_phyrexian_g`) when external fonts are absent or commercial licensing forbids font embedding.
4. `accessible_label` for screen readers and hover tooltips.

## 3. Dynamic Oracle Text-Fit Solver

`fit_oracle_text(tokens, params)` uses exact integer fixed-point math (`BPS_SCALE = 10_000`)
so results match identically across x86_64, ARM64, and `wasm32-unknown-unknown`:

1. Steps `font_size_px` downward one pixel at a time from `base_font_px` to `min_font_px`.
2. Word-wraps tokens using `char_advance_bps` for literal characters and `symbol_advance_bps` for inline mana glyphs, hard-breaking single words wider than `box_width_px`.
3. Checks vertical height via `compute_layout_height_clamped` using saturating integer arithmetic.
4. Stops at the largest font size whose lines fit inside `box_height_px`.
5. If even `min_font_px` exceeds `box_height_px` (long Commander walls of text), truncates trailing lines, marks `overflows = true` with `truncated_lines`, appends `"..."`, and guarantees `total_height_px <= box_height_px`.

## 4. Recursive Nested Keyword & Mechanics Explainer Stack

`extract_mechanics_from_text` collects mechanics from explicit `MechanicKind` tags,
`ef_mtg_rules::KeywordAbility` values, and whole-word/phrase scans of the type line
and oracle text. All 22 core mechanics are supported:

`Flying` (CR 702.9), `Trample` (CR 702.19), `Deathtouch` (CR 702.2), `Lifelink` (CR 702.15),
`Hexproof` (CR 702.11), `Ward` (CR 702.21), `Vigilance` (CR 702.20), `Haste` (CR 702.10),
`First Strike` (CR 702.7), `Double Strike` (CR 702.4), `Menace` (CR 702.111), `Reach` (CR 702.17),
`Flash` (CR 702.8), `Indestructible` (CR 702.12), `Goad` (CR 701.38), `Monarch` (CR 724),
`Initiative` (CR 725), `Commander Tax` (CR 903.8), `Partner` (CR 702.124),
`Intaglio Gem Bonus` (House Rule EF-LAP-01), `Ante` (CR 407), and `Replacement Effect` (CR 614).

`build_explainer_stack_bounded` performs iterative BFS with a `BTreeSet` visited guard:

- Default depth cap: `MAX_EXPLAINER_DEPTH = 3` (depths `0`, `1`, `2`).
- Default card cap: `MAX_EXPLAINER_CARDS = 16`.
- Cycle-safe by construction (mutual edges such as `Flying <-> Reach` emit each card at most once).
- `IntaglioGemTier != None` automatically injects `IntaglioGemBonus` in `build_card_render_spec`.

## 5. Formal Kani Verification

Three unconditional (no assumption-escape primitive) harnesses live under `#[cfg(kani)]` in `card_anatomy.rs`:

1. `verify_tokenizer_linear_termination`: proves bounded ASCII byte slices terminate in `<= len` steps and produce `<= len` tokens.
2. `verify_oracle_layout_height_bounded`: proves `compute_layout_height_clamped` never overflows `u32`, always satisfies `clamped <= box_height_px`, and reports overflow accurately.
3. `verify_explainer_stack_depth_bounded`: proves `build_explainer_stack_bounded` respects `max_cards`, `depth < max_depth`, and uniqueness across symbolic root triples.

## 6. Offline Verification Commands

```bash
cargo fmt -p ef-arena-ux -- --check
cargo clippy --offline -j 2 -p ef-arena-ux --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-arena-ux
cargo test --offline -j 2 -p ef-arena-ux
python3 scripts/check_wall.py
```
