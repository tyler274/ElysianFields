# Cosmetics Playmats Entitlement & Foil Budget Bounds

Module: `crates/ef-cosmetics-playmats/src/entitlement_and_foil_budget_bounds.rs`

Pure-integer, zero-float, zero-`unsafe`, `wasm32`-clean entitlement gating and
per-match VRAM/foil shader budget ceilings.

## Guarantees

1. **Zero Pay-to-Win Cosmetic Gating**: `evaluate_cosmetic_entitlement` rejects
   any non-zero `power_delta`, `toughness_delta`, or `mana_discount` across
   `Playmat`, `Sleeve`, and `Avatar` slots, and falls back cleanly for unowned
   or non-commercial items under `DistributionProfile::Commercial`.
2. **Bounded VRAM & Foil Shader Ceilings**: `resolve_match_foil_budget` enforces
   `0..=10_000` bps foil caps (`DesktopDiscrete`: `512 MB` / `10_000` bps;
   `MobileWebGpu`: `128 MB` / `4_500` bps; `reduced_motion`: `2_500` bps
   `FlatSafe` fallback) and emits a 16-hex digest reusing `crate::fnv1a_64`.

## Formal Proof Harnesses

- `proof_cosmetic_pay_to_win_stats_always_rejected` (zero escapes)
- `proof_foil_and_vram_budget_always_within_target_caps` (zero escapes)
