# GemCAD & Intaglio Permanence and Optical-Cut Bounds

## Overview

Module `crates/ef-gemology-catalog/src/permanence_and_bounds.rs` provides pure
integer, zero-float, `wasm32`-clean safeguards for learned gemstone and relief
designs:

1. **Append-Only Learned-Design Vault (`LearnedDesignVault`)**
   - Backed by `BTreeMap<u64, LearnedDesignEntry>` for deterministic iteration.
   - `attempt_delete` always fails with `VaultError::DeletionForbidden`.
   - `learn` rejects lower-tier overwrites, version regressions, optical score
     regressions, and conflicting same-tier payloads while permitting strict
     higher-tier upgrades and idempotent duplicates.
2. **Fixed-Point Integer Optical-Cut Bounds (`validate_optical_cut_spec`)**
   - Refractive index: `1_000..=3_500` milli-RI (`1.000..=3.500`).
   - Crown & pavilion facet angles: `1_000..=89_000` mdeg (`1.000..=89.000` deg).
   - Tilt: `-45_000..=45_000` mdeg (`-45.000..=+45.000` deg).
   - Facet count: `4..=512`.
3. **Intaglio & Reverse-Intaglio Relief Depth Validation (`validate_intaglio_relief_spec`)**
   - Host thickness: `500..=50_000` um.
   - Rejects negative relief depths and any carving depth breaching
     `host_thickness_um - MIN_REMAINING_WALL_UM` (`200` um uncut floor).
   - Heightfield dimensions: `1..=1_024` px.
4. **Monotone Card Power-Bonus Mapping**
   - `card_power_bonus_from_optical_score` maps `(QualityTier, optical_score_bps)`
     monotonically to integer bonus `0..=8`.
5. **Kani Proof Harnesses**
   - `kani_optical_and_intaglio_bounds_reject_invalid` (zero assumption escapes).
   - `kani_vault_guard_and_power_bonus_monotone` (zero assumption escapes).
