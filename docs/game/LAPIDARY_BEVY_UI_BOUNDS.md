# Lapidary Bevy UI Facet, IOR, and Grade Bounds

Clean-room specification for `crates/ef-lapidary-bevy-ui/src/facet_and_ior_bounds.rs`.

## Invariants

- **Facet count**: strictly clamped and validated within `1..=MAX_FACETS` (`MAX_FACETS = bevy_gemcut_core::format::MAX_BINARY_TIERS = 512`, default `58`).
- **Refractive index (milli-IOR)**: strictly clamped and validated within `1_000..=3_000` (`MIN_IOR_MILLI = bevy_gemcut_core::MIN_RI_MILLI`, `MAX_IOR_MILLI <= bevy_gemcut_core::MAX_RI_MILLI`, default `1_544`).
- **Gem grade basis points**: strictly clamped and validated within `0..=10_000` (`MAX_GEM_GRADE_BPS = ef_lapidary_extraction::BPS_SCALE`), delegating grade band lookup directly to `ef_lapidary_extraction::AscendancyGrade::from_score_bps`.
- **Slider deltas**: widening signed saturating arithmetic guarantees no overflow, wrap, or panic on extreme deltas (`i32::MIN..=i32::MAX`, `i16::MIN..=i16::MAX`).
- **Determinism & hygiene**: `#![forbid(unsafe_code)]`, pure integer, zero floats, zero unordered maps, zero wall-clock reads, zero PRNG state, `wasm32`-clean, pure ASCII.

## Formal Harnesses

Two unconditional Kani harnesses with zero assumption-escape primitives (`LAPIDARY_BEVY_UI_BOUNDS_KANI_HARNESS_COUNT = 2`):

1. `kani_facet_and_ior_clamping_and_validation_bounds`: proves range closure, idempotence, validator agreement, and overflow-free delta updates for facet counts and milli-IOR values.
2. `kani_gem_grade_bps_and_preview_bounds_invariants`: proves basis-point clamping, `AscendancyGrade` alignment, delta closure, and strict `LapidaryUiPreviewBounds::validate` equivalence.
