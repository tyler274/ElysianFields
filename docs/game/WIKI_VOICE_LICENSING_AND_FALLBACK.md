# Wiki Voice Catalog Licensing Gate, Fallback Proof & Spoiler Scrub

## Overview

`crates/ef-wiki-voice-catalog/src/voice_licensing_and_fallback.rs` enforces
dual-profile (`NonCommercial` vs `Commercial`) licensing invariants, mandatory
OmniVoice `design_prompt` synthesis metadata, fail-closed canonical narrator
fallback routing (`00613a3b-6460-4b4c-81df-13b06418310e`), and Book 1-4B
metadata scrubbing directly via `ef_core::spoiler_norm` and
`ef_core::digest::fnv1a_64`.

## Core Guarantees

1. **Mandatory Non-Commercial Tagging (`normalize_licensed_voice_entry`)**
   - Forces `non_commercial_only = true` on every `VoiceSourceKind::WikiCloned`
     entry and any entry referencing `.ogg` wiki clips.
2. **Mandatory OmniVoice `design_prompt` & Fallback UUID**
   - Replaces empty prompts with `DEFAULT_OMNIVOICE_DESIGN_PROMPT`.
   - Replaces empty fallback UUIDs with `COMMERCIAL_FALLBACK_NARRATOR_UUID`
     (`00613a3b-6460-4b4c-81df-13b06418310e`).
3. **Fail-Closed Commercial Route (`resolve_licensed_voice_route`)**
   - Under `DistributionProfile::Commercial`, `non_commercial_only` entries
     never resolve to cloned voice references; they always route to
     `COMMERCIAL_FALLBACK_NARRATOR_UUID` with `used_commercial_fallback = true`.
   - Emits deterministic 16-hex FNV-1a `resolution_digest_hex`.
4. **Canonical Spoiler Scrub (`scrub_voice_metadata_spoilers`)**
   - Delegates directly to `ef_core::spoiler_norm` (`SPOILER_BOOK_5A_INDEX = 5`),
     scrubbing ASCII, Cyrillic, fullwidth, and zero-width obfuscated aliases
     across display names and prompts prior to Book 5A.

## Formal Kani Harnesses (`VOICE_LICENSING_KANI_HARNESS_COUNT = 2`)

Both harnesses are unconditional (zero assumption-escape primitives):

1. `proof_commercial_profile_never_selects_non_commercial_voice`
   - Verifies that `resolve_licensed_route_flags` under
     `DistributionProfile::Commercial` never sets
     `selected_non_commercial = true`, and always sets
     `fallback_route == FallbackRouteKind::CanonicalNarrator` for wiki `.ogg`
     or `non_commercial_only` inputs.
2. `proof_catalog_entry_always_has_non_empty_fallback_uuid`
   - Verifies that `resolved_fallback_len > 0` and
     `has_design_prompt == true` across all inputs.

## Verification

Offline verification covers:

- `cargo fmt -p ef-wiki-voice-catalog -- --check`
- `cargo clippy --offline -j 2 -p ef-wiki-voice-catalog --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-wiki-voice-catalog`
- `cargo test --offline -j 2 -p ef-wiki-voice-catalog -- --nocapture`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII scan (zero `U+2014`, zero absolute home-dir paths,
  zero AI attribution).
