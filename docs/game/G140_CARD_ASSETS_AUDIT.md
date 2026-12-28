# G140.399 Audit: `ef-card-assets`

## Scope
- Crate: `crates/ef-card-assets/src/`
- Branch: `feat/g140-card-assets-audit`
- Files updated:
  - `crates/ef-card-assets/src/lib.rs`
  - `crates/ef-card-assets/src/types.rs`
  - `crates/ef-card-assets/src/gen_2d.rs`
  - `crates/ef-card-assets/src/gen_audio.rs`
- Tests added:
  - `crates/ef-card-assets/tests/g140_card_assets_audit_tests.rs`
- Unchanged invariants:
  - All 4 zero-escape `#[cfg(kani)]` harnesses across `commercial_and_intaglio_manifest.rs` and `mana_glyph_and_keyword_explainer.rs` untouched
  - Commercial narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e` preserved
  - Zero new duplicate hash helpers (reuses `ef_core::digest::fnv1a_64`)
  - Zero `Cargo.toml` / `Cargo.lock` / rules edits

## Findings & Fixes
1. **Crate-root unsafe guard (`src/lib.rs`)**
   - Promoted `#![forbid(unsafe_code)]` to the crate root.
2. **Unbounded image/audio allocation caps (`src/types.rs`, `src/gen_2d.rs`, `src/gen_audio.rs`, `src/lib.rs`)**
   - Added and re-exported `MAX_CARD_IMAGE_DIM = 4_096`, `MAX_AUDIO_SAMPLE_RATE_HZ = 192_000`, and `MAX_SFX_DURATION_MS = 30_000`.
   - Enforced all upper bounds in `CardAssetBuildConfig::validate()`.
   - Guarded `render_card_thumbnail_png` and `render_foil_mask_png` with `MAX_CARD_IMAGE_DIM` and `checked_mul` before allocating RGBA buffers, and used `checked_add(1)` in `encode_rgba_png`.
   - Clamped `sample_rate_hz` and `duration_ms` in `generate_card_sfx_wav`, and sanitized synthesized samples with `is_finite()`.
3. **Pure-ASCII compliance (`src/gen_2d.rs`)**
   - Replaced the literal `U+2026` ellipsis character in `truncate_chars` with `\u{2026}` so exact SVG output is preserved while all 10 `src/*.rs` files are strictly pure ASCII.

## Verified Notes
- `sanitize_card_id` strips traversal characters (`.`, `/`, `\`) and restricts IDs to lowercase `[a-z0-9_-]`.
- `commercial_and_intaglio_manifest.rs` reuses `ef_core::spoiler_norm::scrub_gated_spoiler` and `ef_core::digest::fnv1a_64`.
