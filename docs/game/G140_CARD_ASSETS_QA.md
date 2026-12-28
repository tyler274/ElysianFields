# G140 Card Assets Registry, Fallback, and Commercial Gate QA

Integration QA suite added at
`crates/ef-card-assets/tests/g140_card_assets_qa_tests.rs` exercising
`ef-card-assets` public APIs under default features and `wasm32` (note: raw
SHA-256 content-address hashing lives in `ef-core` / manifest crates while
`ef-card-assets` owns asset generation, optical prompt tags, spoiler scrubbing,
commercial voice fallback gating, and mana/keyword glyph descriptors).

## Verified Invariants

1. **Commercial Gate, Narrator Fallback UUID & Optical Prompt Tags**:
   - Locks `CANONICAL_FALLBACK_NARRATOR_UUID` to
     `00613a3b-6460-4b4c-81df-13b06418310e` and confirms
     `is_commercial_asset_allowed` blocks `non_commercial_only` entries under
     `AssetDistributionMode::Commercial`.
   - Verifies `validate_optical_prompt_tags` rejects missing tier tags
     (`ManifestPolicyError::MissingOpticalTag`).
2. **Book 1-4B Spoiler Scrubbing & Deterministic Manifest Digests**:
   - Checks `validate_and_scrub_manifest` scrubs the gated v4.x token
     (constructed from hex bytes at runtime) on Book `0..=4`, leaves Book 5+
     intact, routes non-commercial voices to the canonical narrator UUID under
     `Commercial`, preserves them under `NonCommercial`, and emits deterministic
     FNV-1a `digest_hex`.
3. **Mana Glyphs, Keyword Caps & Card ID Sanitization**:
   - Validates `generic_mana_pua_pure` (`0..=20`), `capped_keyword_count_pure`,
     pure-ASCII `ManaGlyphDescriptor` metadata, and `sanitize_card_id`.
