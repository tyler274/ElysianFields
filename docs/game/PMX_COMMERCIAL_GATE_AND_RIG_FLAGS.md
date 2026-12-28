# PMX Catalog Commercial Gate & Hosiery/Garter Rig Flags

## Overview

`crates/ef-hoyo-model-catalog/src/pmx_commercial_and_rig_flags.rs` enforces
strict `non_commercial_only = true` tagging on imported third-party PMX
reference models, assigns mandatory clean-room replacement prompt keys, and
defines typed optical/physics rig capability flags for all nine canonical
character archetypes reusing `ef_core::digest::fnv1a_64`.

## Core Guarantees

1. **Fail-Closed Commercial Gate (`pmx_allows_selection`, `resolve_pmx_archetype_license`)**
   - Forces `non_commercial_only = true` for all third-party PMX imports.
   - Under `PmxDistributionProfile::Commercial`, blocks selection until the
     model is replaced by a clean-room original asset.
2. **Typed Rig Capability Flags (`RigCapabilityFlags`)**
   - Compact `u16` bitflag struct covering: `HOSIERY_SHEER`, `HOSIERY_FISHNET`,
     `HOSIERY_OPAQUE`, `GARTER_BELT_STRAPS`, `SKINDENTATION_RING`,
     `SECONDARY_JIGGLE`, `RAIN_WETNESS_RIVULETS`, and `ABYSSAL_SUBSURFACE`.
3. **Nine Character Archetype Presets (`CharacterRigArchetype::ALL`)**
   - `Anastasya`, `Escoffier`, `Sandrone`, `Kafka`, `Firefly`, `Herta`,
     `Skirk`, `Yixuan`, `Remielle` - every preset provides a non-empty
     `replacement_prompt_key` and non-empty rig capability mask.
4. **Deterministic Digest**
   - Emits a 16-hex FNV-1a `resolution_digest_hex` reusing
     `ef_core::digest::fnv1a_64` (zero new `fn fnv1a_*` helpers).

## Formal Kani Harnesses (`PMX_LICENSE_GATE_KANI_HARNESS_COUNT = 2`)

Both harnesses are unconditional (zero assumption-escape primitives):

1. `proof_commercial_never_selects_non_commercial_pmx`
   - Verifies that `PmxDistributionProfile::Commercial` never permits any
     third-party or `non_commercial_only` PMX model.
2. `proof_every_archetype_preset_has_non_empty_replacement_key`
   - Verifies all 9 archetypes carry non-empty replacement prompt keys,
     `non_commercial_only == true`, and at least one capability bit.

## Verification

Offline verification covers:

- `cargo fmt -p ef-hoyo-model-catalog -- --check`
- `cargo clippy --offline -j 2 -p ef-hoyo-model-catalog --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-hoyo-model-catalog`
- `cargo test --offline -j 2 -p ef-hoyo-model-catalog -- --nocapture`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII scan (zero `U+2014`, zero absolute home-dir paths,
  zero AI attribution).
