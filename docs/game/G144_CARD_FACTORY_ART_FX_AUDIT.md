# G144 Card Factory, Procedural Art, Assets, and 3D VFX Audit

Scope: deep offline audit and targeted fixes across four crates:

- `crates/ef-mtg-card-factory`
- `crates/ef-procedural-card-art`
- `crates/ef-card-assets`
- `crates/ef-card-summon-3d-fx`

## Production Fixes

- `crates/ef-procedural-card-art/src/kinetic_and_weather.rs`:
  - Added `MAX_PROCEDURAL_RASTER_DIM` (`1_024`) and `MAX_PROCEDURAL_SVG_DIM` (`4_096`) and clamped previously unbounded public renderers (`render_rarity_card_frame_rgba8`, `render_rarity_card_frame_svg`, `render_iridescent_foil_micromask_rgba8`, `render_mana_glyph_svg`, `render_mana_glyph_rgba8`, `render_keyword_badge_svg`, `render_keyword_badge_rgba8`, `render_halftone_dot_screen_svg`, `render_jagged_panel_mask_rgba8`, `render_jagged_panel_mask_svg`, `render_wet_cobblestone_puddle_rgba8`, `render_lightning_sprite_sheet_rgba8`).
  - Added finite guards on `config.border_px` in `render_jagged_panel_mask_rgba8` and `render_jagged_panel_mask_svg` so `NaN`/`Inf` never propagate into SVG `stroke-width` or raster border width.
  - Aligned `render_jagged_panel_mask_svg` dimensions with `jagged_polygon_vertices` (`MAX_PROCEDURAL_RASTER_DIM`).
- `crates/ef-procedural-card-art/src/raster.rs`:
  - Clamped `render_hsr_path_emblem_rgba8` `size` to `16..=1_024`.
- `crates/ef-procedural-card-art/src/render.rs`:
  - Stripped XML 1.0 disallowed control characters (`< 0x20` except `\t`, `\n`, `\r`) in `escape_xml` and `escape_xml_truncated`.
- `crates/ef-mtg-card-factory/src/compiler.rs`:
  - Extended `is_bidi_or_format_char` to cover `\u{00AD}`, `\u{061C}`, `\u{180E}`, and `\u{2060}..=\u{2065}` when sanitizing generated Rust comment stubs.
- `crates/ef-card-assets/src/gen_audio.rs`:
  - Clamped `sample_rate_hz` and `duration_ms` inside `build_audio_graph` to `MAX_AUDIO_SAMPLE_RATE_HZ` (`192_000`) and `MAX_SFX_DURATION_MS` (`30_000`) so `AudioStemSpec.frame_count` matches `generate_card_sfx_wav`.
- `crates/ef-card-assets/src/gen_2d.rs`:
  - Stripped XML 1.0 disallowed control characters in `escape_xml`.

## Audit-Clean Crate

- `crates/ef-card-summon-3d-fx`: zero production defects found. Uses pure integer fixed-point arithmetic (zero floats, zero unordered maps, zero wall-clock/RNG calls), caps storm batches at `MAX_STORM_BATCH_COUNT` (`1_024`) and unclustered token spawns at `256`, enforces `ClarityThrottlePolicy` frame cost and emitter budgets, and carries Kani proofs for timeline monotonicity, emitter conservation, and reduced-motion flash ceilings.

## Added QA Suites

All new integration test files use `#![forbid(unsafe_code)]`, pure ASCII, and zero forbidden test prefixes:

- `crates/ef-procedural-card-art/tests/g144_procedural_art_bounds_qa.rs` (2 tests)
- `crates/ef-mtg-card-factory/tests/g144_card_factory_audit_qa.rs` (1 test)
- `crates/ef-card-assets/tests/g144_card_assets_bounds_qa.rs` (2 tests)
- `crates/ef-card-summon-3d-fx/tests/g144_summon_fx_bounds_qa.rs` (2 tests)

## Offline Verification Gates

Run under `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ... -j 2 --offline --locked`:

- `cargo fmt -p ef-mtg-card-factory -p ef-procedural-card-art -p ef-card-assets -p ef-card-summon-3d-fx -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-mtg-card-factory -p ef-procedural-card-art -p ef-card-assets -p ef-card-summon-3d-fx --all-targets -- -D warnings`: PASS (0 warnings, `9.62s`)
- `cargo test -j 2 --offline --locked -p ef-mtg-card-factory -p ef-procedural-card-art -p ef-card-assets -p ef-card-summon-3d-fx --lib --tests`: PASS (`159/159`, build `1m 39s`)
  - `ef-card-assets`: `27/27` (`lib` 3, `card_assets` 7, `commercial_and_intaglio_manifest_tests` 2, `g140_card_assets_audit_tests` 4, `g140_card_assets_qa_tests` 3, `g141_card_assets_qa` 2, `g143_card_assets_fallback_qa` 2, `g144_card_assets_bounds_qa` 2, `mana_glyph_and_keyword_explainer_tests` 2)
  - `ef-card-summon-3d-fx`: `41/41` (`lib` 25, `bevy_plugin_tests` 0, `g140_card_summon_3d_fx_audit_tests` 4, `g140_card_summon_3d_fx_qa_tests` 3, `g143_summon_fx_timeline_qa` 2, `g144_summon_fx_bounds_qa` 2, `governor_bounds_tests` 2, `summon_timeline_and_fx_cap_bounds_tests` 3)
  - `ef-mtg-card-factory`: `31/31` (`lib` 17, `card_factory_stat_and_mana_bounds_tests` 2, `g140_mtg_card_factory_audit_tests` 3, `g140_mtg_card_factory_qa_tests` 3, `g141_card_factory_qa` 3, `g143_card_factory_qa` 2, `g144_card_factory_audit_qa` 1)
  - `ef-procedural-card-art`: `60/60` (`lib` 37, `bevy_plugin_tests` 0, `g140_procedural_card_art_audit_tests` 4, `g140_procedural_card_art_qa_tests` 3, `g141_proc_art_harden_qa` 3, `g141_proc_art_qa` 3, `g144_procedural_art_bounds_qa` 2, `kinetic_and_weather_tests` 6, `kinetic_menu_art_tests` 2)
- `python3 scripts/check_wall.py`: PASS (`3921 file(s) scanned, 0 violations`)
