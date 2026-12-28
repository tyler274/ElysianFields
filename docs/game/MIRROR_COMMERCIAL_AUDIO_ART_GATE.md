# Mirror Integrity & Commercial Audio/Art Gate

## Overview

`crates/ef-card-art-audio-pipeline/src/mirror_commercial_gate.rs` implements
an offline content-addressed SHA-256 mirror integrity verifier and strict
`DistributionProfile::Commercial` isolation gate reusing
`ef_core::digest::fnv1a_64`, `crate::mirror::sha256_hex`, `LicenseTag`, and
`CANONICAL_NARRATOR_VOICE_ID` (`00613a3b-6460-4b4c-81df-13b06418310e`).

## Core Guarantees

1. **Fail-Closed SHA-256 Verification (`verify_and_gate_mirror_asset`)**
   - Any digest mismatch or malformed SHA-256 string immediately returns
     `MirrorGateOutcome::RejectedHashMismatch` with `resolved_target = None`.
2. **Commercial Licensing Isolation (`check_mirror_gate_pure`)**
   - Under `DistributionProfile::Commercial`, `LicenseTag::NonCommercialOnly`
     assets are never allowed directly; audio/voice assets reroute to
     `CANONICAL_NARRATOR_VOICE_ID` (`00613a3b-6460-4b4c-81df-13b06418310e`)
     and art assets reroute to `COMMERCIAL_ART_FALLBACK_ID`.
3. **Deterministic Digest**
   - Emits a 16-hex FNV-1a `decision_digest_hex` reusing
     `ef_core::digest::fnv1a_64` (zero new `fn fnv1a_*` helpers).

## Formal Kani Harnesses (`MIRROR_COMMERCIAL_GATE_KANI_HARNESS_COUNT = 2`)

Both harnesses are unconditional (zero assumption-escape primitives):

1. `proof_commercial_never_allows_non_commercial_mirror_asset`
   - Verifies that `DistributionProfile::Commercial` never returns
     `AllowedDirect` for `LicenseTag::NonCommercialOnly`.
2. `proof_hash_mismatch_always_fails_closed`
   - Verifies that `hash_matches == false` always returns
     `RejectedHashMismatch` regardless of profile or license tag.

## Verification

Offline verification covers:

- `cargo fmt -p ef-card-art-audio-pipeline -- --check`
- `cargo clippy --offline -j 2 -p ef-card-art-audio-pipeline --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-card-art-audio-pipeline`
- `cargo test --offline -j 2 -p ef-card-art-audio-pipeline -- --nocapture`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII scan (zero `U+2014`, zero absolute home-dir paths,
  zero AI attribution).
