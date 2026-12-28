# Reference Garment, Hosiery, Garter Skindentation and Clear-Vinyl PBR Presets

## Overview

`crates/ef-hsr-character-materials/src/reference_garment_pbr.rs`
(`#![forbid(unsafe_code)]`, pure fixed-point integer math) defines four
reference-derived garment and hosiery material presets kept strictly inside
`ef-hsr-character-materials` (zero character IP leaks into upstreamable shader
or physics crates, zero `Cargo.toml`/`Cargo.lock` edits, zero new `fnv1a_*`
helpers).

## Variants

| Variant | Denier Falloff Archetype | Key Features |
| --- | --- | --- |
| `RemielleBlackLaceTop` | `CharcoalSheerLaceTop` | 20D-65D sheer ramp, velvet bodice, satin trim, sheer mesh sleeve, garter tension + skindentation, silver buckle + star charm |
| `RemielleWhiteLavender` | `LavenderTintedSheer` | 25D-75D lavender sheer ramp, pearl satin bodice, translucent pleated lavender skirt overlay (28 pleats), star charm |
| `RezeClearVinylChoker` | `OpaqueWhite` | Clear-vinyl PVC strap (`ior_milli = 1_530`, `transmission_bps = 8_400`, `metallic_bps = 0`), satin choker band, metallic choker pull ring |
| `KafkaVelvetCoatTail` | `HighDenierMatteOpaqueBlack` | 110D-150D matte opaque black hosiery, plum velvet coat, satin lapels, cuff mesh inset, gold lapel chain + star clasp |

## Formal Verification (`#[cfg(kani)]`)

Two unconditional harnesses (zero assumption-escape primitives):

1. `prove_denier_falloff_and_garter_bounds`: proves normalized denier range
   (`5..=200`, monotonic), quadratic Fresnel opacity evaluation bounded within
   `facing_opacity_bps..=grazing_opacity_bps <= 10_000`, and garter tension /
   skindentation / bulge caps.
2. `prove_garment_surface_and_clear_vinyl_bounds`: proves every normalized
   surface descriptor respects `1_000..=2_500` milli IOR and `0..=10_000` bps
   roughness/transmission/metallic bounds, and guarantees `ClearVinylStrap`
   stays refractive (`>= 1_450` milli IOR, `>= 5_000` bps transmission, `0`
   metallic).

## Verification

- `cargo fmt -p ef-hsr-character-materials -- --check`
- `cargo clippy -p ef-hsr-character-materials --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo test -p ef-hsr-character-materials --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
