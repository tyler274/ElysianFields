# G140 Arena Board Presets QA

Integration test suite in
`crates/ef-arena-board-presets/tests/g140_arena_board_presets_qa_tests.rs`
verifying camera layout presets, weather and kinetic theme bindings, viewer-seat
escrow bundle bounds, token batch limits, pure-ASCII labels, and deterministic
digests.

## Coverage Summary

| Test | Scope | Verified Invariant |
| --- | --- | --- |
| `camera_presets_validate_non_overlapping_with_pure_ascii_slugs` | `CameraPreset`, `compute_layout_plan` | All 5 presets validate with pure-ASCII slugs, bounded `[VIEWPORT_MIN_BPS, VIEWPORT_MAX_BPS]` rects, and fail-closed invalid viewer-seat errors |
| `weather_and_kinetic_theme_bindings_stay_bounded_and_ascii` | `WeatherPresetKind`, `WeatherTabletopPreset`, `KineticThemePaletteId` | All 6 weather presets valid and pure ASCII; palette codes `1..=3` strict; reduced-motion zeroes parallax, shake, flash, and wipe duration |
| `commander_weather_escrow_bundle_viewer_bounds_and_token_batch_conservation` | `build_commander_weather_escrow_bundle`, `verify_escrow_rects`, `solve_token_swarm_batches` | All 4 viewer seats produce non-overlapping rects with permanent design lock; seat `4` fails closed; draw-call cap respected |
| `preset_showcase_and_budget_spec_digest_determinism` | `showcase_arena_board_presets`, `BoardPresetBudgetSpec` | Identical showcase digest, 500 tokens grouped cleanly, face-down exile redacted, monotonic tier compatibility, digest sensitivity to palette and motion |
