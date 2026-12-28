# G140 Bevy Any-Hair Audit (`bevy-any-hair`)

Scope: Audit and harden `crates/bevy-any-hair/src/` covering guide/strand/atlas
OOM caps, non-finite float guards, mismatched guide slice safety, and
pure-ASCII hygiene.

## Findings & Fixes

1. **Unbounded `GuideConfig` sample, knot, and child counts (`src/guides.rs`, `src/lib.rs`)**
   - `GuideConfig::validate()` checked only lower bounds (`>= 3`) on
     `points_per_guide` and `control_knot_count`, and did not bound
     `children_per_guide`, allowing OOM/overflow on extreme values.
   - Fix: Added and re-exported `MAX_POINTS_PER_GUIDE = 256`,
     `MAX_CONTROL_KNOT_COUNT = 128`, and `MAX_CHILDREN_PER_GUIDE = 64`,
     enforced in `GuideConfig::validate()`.
   - Guarded `SolidHairMesh::synthetic_shell` against non-finite
     `shell_thickness` and `drape_length`.

2. **Hair-card width `NaN`, short-slice indexing, and atlas strand-count DoS (`src/cards.rs`, `src/lib.rs`)**
   - Sanitized `width_scale` in `build_lod_cards` so `NaN`/`Inf` multipliers fall
     back to `1.0` instead of poisoning card vertices.
   - Replaced direct indexing of `guide.tangents[i]` / `guide.widths[i]` in
     `sample_guide_at` with checked `.get(...)` fallbacks.
   - Added and re-exported `MAX_STRANDS_PER_COLUMN = 512` to cap
     `config.strands_per_column` in `bake_procedural_atlas`.

3. **Non-finite clearance, box-margin, and `smoothstep` overflow guards (`src/scalp.rs`, `src/math.rs`)**
   - Guarded `ScalpEllipsoid::project_outside`, `ScalpProxy::enforce_point_clearance`,
     and `ScalpProxy::enforce_strand_clearance` against non-finite `clearance`.
   - Guarded `Aabb3::expand_margin` against non-finite `margin` and `smoothstep`
     against overflowing `edge1 - edge0`.

## Verified Clean

- `#![forbid(unsafe_code)]`, 100% pure ASCII across all 9 `src/*.rs` files, zero
  `.unwrap()`/`.expect()`/`panic!` in `src/`.
- All five zero-escape Kani harnesses in `formal_proofs.rs` and the Cosserat
  bounds harnesses in `strand_stability_and_budget.rs` remain intact.
- No new duplicate hash helpers added.

## Verification

- Added `crates/bevy-any-hair/tests/g140_bevy_any_hair_audit_tests.rs` (2 tests).
- Verified offline locked gates: `cargo fmt --check`, `cargo clippy --lib --tests -D warnings`,
  focused `cargo test`, `scripts/check_wall.py`, `scripts/audit_dry_duplication.py --ratchet`,
  and clean-room diff scan.
