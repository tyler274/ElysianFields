# Card Assets Commercial Gate, Intaglio Tags, and Spoiler Scrub

This document specifies the pure-Rust, `wasm32`-clean prompt manifest gate in
`crates/ef-card-assets/src/commercial_and_intaglio_manifest.rs` (zero Bevy
dependency, reuses `ef_core::digest::fnv1a_64` and `ef_core::spoiler_norm`).

## 1. Commercial Voice Licensing Gate

- `AssetDistributionMode::Commercial` fails closed on every
  `non_commercial_only` / wiki-cloned voice entry, substituting a guaranteed
  non-empty fallback reference defaulting to
  `CANONICAL_FALLBACK_NARRATOR_UUID` (`00613a3b-6460-4b4c-81df-13b06418310e`).
- `AssetDistributionMode::NonCommercial` retains declared non-commercial voices.

## 2. Optical Prompt Tag Validation

`validate_optical_prompt_tags` verifies required lowercase tags per variant:

- `Standard`: none
- `FrontTableIntaglio`: `intaglio`
- `ReversePavilionIntaglio`: `reverse-intaglio`, `refraction`
- `EssexCrystal`: `essex-crystal`, `multi-layer`

## 3. Book 1-4B Spoiler Firewall Scrub

Every entry's `prompt_text` passes through
`ef_core::spoiler_norm::scrub_gated_spoiler(prompt, book_index)`, blocking
Unicode homoglyphs, fullwidth ASCII, zero-width formatters, combining marks,
and leetspeak before Book 5A (`book_index < 5`) and unlocking at `>= 5`.

## 4. Formal Harnesses (`#[cfg(kani)]`)

Two unconditional (zero assumption-escape) harnesses reside in
`crates/ef-card-assets/src/commercial_and_intaglio_manifest.rs`:

1. `prove_commercial_never_permits_non_commercial_asset`
2. `prove_fallback_voice_reference_always_non_empty`
