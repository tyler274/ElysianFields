# G140.412 Audit: `ef-cosmetics-playmats`

- Scope: `crates/ef-cosmetics-playmats/src/` (branch `feat/g140-cosmetics-playmats-audit` off `ca688005`)
- Dependencies / rules: zero `Cargo.toml` / `Cargo.lock` / rules edits; zero new duplicate hash helpers (reuses `ef_core::digest::fnv1a_64`).
- Commercial fallback narrator UUID preserved: `00613a3b-6460-4b4c-81df-13b06418310e`.

## Findings and Fixes

1. **SVG external URL filter hardening (`crates/ef-cosmetics-playmats/src/lib.rs`)**
   - Extended `contains_external_url` to also reject `ws://`, `wss://`, `data:`, `javascript:`, `url(//`, `href='//'`, and `xlink:href='//'`.
   - Switched SVG byte accumulation in `showcase_cosmetics_playmats` to `saturating_add`.
2. **SVG viewport upper bounds preventing overflow (`crates/ef-cosmetics-playmats/src/{lib,sleeves,playmats,styles}.rs`)**
   - Added `pub const MAX_SVG_DIM: u32 = 8_192` in `lib.rs`.
   - Clamped `width`/`height` in `render_sleeve_svg` (`100..=MAX_SVG_DIM`, `140..=MAX_SVG_DIM`), `render_playmat_svg` (`320..=MAX_SVG_DIM`, `180..=MAX_SVG_DIM`), and `render_style_overlay_svg` (`100..=MAX_SVG_DIM`, `140..=MAX_SVG_DIM`) to prevent `u32` multiplication overflow on extreme dimensions (e.g. `u32::MAX`).
3. **UTF-8 char-boundary safety in optional Bevy helper (`crates/ef-cosmetics-playmats/src/bevy_plugin.rs`)**
   - Guarded `parse_hex_color` with `trimmed.is_ascii()` before slicing `&trimmed[0..2]` / `&trimmed[0..1]` so malformed multi-byte UTF-8 inputs of byte length 3 or 6 cannot panic. (Note: `--features bevy-plugin` left off during gate runs for host RAM hygiene.)
4. **Verified clean invariants**
   - Crate-root `#![forbid(unsafe_code)]` present in `src/lib.rs`.
   - All 9 `src/*.rs` files are 100% pure ASCII with zero restricted path/token leaks and zero production `.unwrap()`/`.expect()`.
   - Zero-escape `#[cfg(kani)]` harnesses in `src/entitlement_and_foil_budget_bounds.rs` (2) and `src/weather_and_intaglio_showcase.rs` (2) remain intact.

## Tests Added

- `crates/ef-cosmetics-playmats/tests/g140_cosmetics_playmats_audit_tests.rs` (2 tests):
  - `svg_renderers_clamp_extreme_dimensions_without_overflow`
  - `contains_external_url_catches_single_quote_data_js_and_ws_schemes`

## Offline Verification Gates

Executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked` (default features):
- `cargo fmt -p ef-cosmetics-playmats -- --check`: PASS
- `cargo clippy -j 2 -p ef-cosmetics-playmats --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 1.87s)
- `cargo test -j 2 -p ef-cosmetics-playmats --lib --test g140_cosmetics_playmats_audit_tests --test g140_cosmetics_playmats_qa_tests --test entitlement_and_foil_budget_bounds_tests --test weather_and_intaglio_showcase_tests --test cosmetics_playmats_tests --offline --locked`: PASS (40/40: lib 0/0 [0.00s], `cosmetics_playmats_tests` 29/29 [0.03s], `entitlement_and_foil_budget_bounds_tests` 2/2 [0.00s], `g140_cosmetics_playmats_audit_tests` 2/2 [0.00s], `g140_cosmetics_playmats_qa_tests` 4/4 [0.01s], `weather_and_intaglio_showcase_tests` 3/3 [0.00s]; build 3.53s)
- `python3 scripts/check_wall.py`: PASS (`3357 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`, `fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`)
