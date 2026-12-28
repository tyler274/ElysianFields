# Voicebox Cast Bridge Commercial Fallback & Design Prompt Gate

## Overview

`crates/ef-voice-cast-bridge/src/commercial_cast_fallback.rs` enforces strict
`non_commercial_only = true` tagging on wiki `.ogg`-derived cloned cast
profiles, mandatory non-empty OmniVoice `design_prompt` defaults, fail-closed
`DistributionProfile::Commercial` routing to `DEFAULT_FALLBACK_NARRATOR_ID`
(`00613a3b-6460-4b4c-81df-13b06418310e`), and pure-ASCII Book 1-4B Spoiler
Firewall scrubbing.

## Core Guarantees

1. **Non-Commercial Tagging & Fallback (`resolve_commercial_cast_member`)**
   - Forces `non_commercial_only = true` whenever `source_ref` references `.ogg`.
   - Under `DistributionProfile::Commercial`, always returns
     `CastRouteKind::CommercialNarratorFallback` and routes
     `active_voice_id` to `DEFAULT_FALLBACK_NARRATOR_ID`.
   - Guarantees non-empty `design_prompt` and `fallback_narrator_uuid`.
2. **Book 1-4B Spoiler Firewall (`scrub_cast_metadata_spoiler`)**
   - Handles ASCII, Cyrillic, fullwidth, zero-width, combining, and bidi RLO
     obfuscations prior to Book 5A (`book_index < 5`), emitting pure ASCII.
3. **Deterministic Digest**
   - Emits a 16-hex deterministic checksum (`resolution_digest_hex`) without
     defining any new `fn fnv1a_*` helper.

## Formal Kani Harnesses (`CAST_FALLBACK_KANI_HARNESS_COUNT = 2`)

Both harnesses are unconditional (zero assumption-escape primitives):

1. `proof_commercial_never_selects_non_commercial_cast_member`
   - Verifies that `DistributionProfile::Commercial` never sets
     `selected_non_commercial = true` and routes wiki `.ogg` /
     `non_commercial_only` entries to `CommercialNarratorFallback`.
2. `proof_fallback_uuid_always_non_empty`
   - Verifies that `resolved_fallback_len > 0` across all inputs.

## Verification

Offline verification covers:

- `cargo fmt -p ef-voice-cast-bridge -- --check`
- `cargo clippy --offline -j 2 -p ef-voice-cast-bridge --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-voice-cast-bridge`
- `cargo test --offline -j 2 -p ef-voice-cast-bridge -- --nocapture`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII scan (zero `U+2014`, zero absolute home-dir paths,
  zero AI attribution).
