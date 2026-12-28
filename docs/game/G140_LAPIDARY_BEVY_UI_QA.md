# G140 Lapidary Bevy UI QA

Integration QA report for `crates/ef-lapidary-bevy-ui`, implemented in
`crates/ef-lapidary-bevy-ui/tests/g140_lapidary_bevy_ui_qa_tests.rs`.

## Scope

1. **Facet, milli-IOR, and gem-grade bounds**:
   - Exercises `LapidaryUiPreviewBounds`, `clamp_facet_count_pure`,
     `validate_facet_count`, `clamp_ior_milli_pure`, `validate_ior_milli`,
     `clamp_gem_grade_bps_pure`, `validate_gem_grade_bps`, and
     `grade_from_raw_bps_pure` across valid and out-of-range inputs.
   - Verifies signed slider deltas saturate cleanly at canonical bounds without
     wrapping or escaping.
2. **Bench cut preview optics, tilt angles, and mesh parity**:
   - Confirms `default_preview_raytrace_config` produces finite tilt angles in
     `[0.0, 90.0]` degrees and positive ray/bounce/sample counts.
   - Verifies `mineral_to_wesl_preset` covers all 12 minerals,
     `IntaglioTierPreview::ALL` round-trips with pure-ASCII badge labels, live
     optics stay finite in `[0.0, 1.0]` with `score_bps <= 10_000` and
     `shimmer_tier <= 5`, and all 12 `ALL_CUTS` build non-empty indexed Bevy
     preview meshes.
3. **Headless plugin action flow and fail-closed minting**:
   - Boots `LapidaryBevyUiPlugin` under `MinimalPlugins` and `ReducedMotion`,
     verifies `BenchActionRequest` refreshes emit bounded `PreviewUpdated`
     outcomes, and verifies minting without a learned design or secured lot
     fails closed with a pure-ASCII error banner.
4. **Ante modal default-disabled and soulbound safeguards**:
   - Confirms `AnteWagerModalState` defaults closed and disabled, enforces
     pure-ASCII enforcement labels, fails closed on `accept_and_lock`, and
     rejects `SoulboundStarter` cards with an explicit error banner.
