# Clean-Room Commercial Replacement Prompt Pack

Module: `crates/ef-asset-prompt-forge/src/commercial_replacement_pack.rs`
Tests: `crates/ef-asset-prompt-forge/tests/commercial_replacement_pack_tests.rs`

## Coverage (12 original prompts, 4 domains)

- `CharacterSilhouette3d` (`3`): Icebound Citadel Warden, Velvet Clockwork
  Artificer, Void-Tide Astral Duelist
- `MaterialShaderSpec` (`3`): Micro-Weave Sheer & Opaque Hosiery BSDF, Garter
  Tension & Skindentation Pressure Ring Shader, Rain Rivulet Normal-Flow &
  Cobblestone Wetness Shader
- `OriginalMusicTheme` (`3`): Starlit Overture, Storm-Lit Gambit, Quiet
  Sanctuary
- `GemCadIntaglioCardArt` (`3`): Round-Brilliant Faceted Relic,
  Reverse-Pavilion Engraved Sovereign, Essex-Crystal Domed Astral Crest

## Verification Guarantees

- Reuses `ef_core::digest::fnv1a_64`, `ef_core::spoiler_norm::contains_gated_spoiler`,
  and `generator::lint_text_clean_room` (zero new `fnv1a_*` helpers).
- Every entry enforces `commercial_safe == true`, `non_commercial_only == false`,
  prompt length `1..=360` chars, canonical fallback narrator UUID
  `00613a3b-6460-4b4c-81df-13b06418310e`, clean-room trademark lint, and
  pre-Book-5A spoiler firewall compliance.
- Formal Coverage (zero assumption escapes):
  - `prove_commercial_entry_never_non_commercial`
  - `prove_prompt_length_clamped_within_cap`
