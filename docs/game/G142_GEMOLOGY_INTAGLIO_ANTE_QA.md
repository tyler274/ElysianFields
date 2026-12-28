# G142 Gemology, Intaglio, Refraction & Material QA (`DAB-2999`)

Pure-offline audit and QA verification for `crates/ef-gemology-catalog` and
`crates/ef-card-art-audio-pipeline` (test + doc only; zero runtime,
`Cargo.toml`, `Cargo.lock`, or rules edits).

## Test Coverage Added

- `crates/ef-gemology-catalog/tests/g142_intaglio_refraction_qa.rs`
  (`#![forbid(unsafe_code)]`, 4 tests):
  - `reference_catalog_all_cuts_and_minerals_optical_bounds`: checks all 12
    built-in cuts from `build_reference_catalog()` (lowercase 64-char SHA-256
    digest, `refractive_index` in `[1.0, 3.5]`, `facet_count >= 4`, finite
    volume/ratios and `[0.0, 1.0]` optical metrics), mineral alias resolution
    (`diamond`, `sapphire`, `rock-crystal`, `cz`), Snell critical-angle identity
    `sin(theta_c) == 1 / n` via `analyze_cut`, and unknown-mineral rejection.
  - `intaglio_vault_monotone_upgrade_and_conflict_guards`: checks
    `LearnedDesignVault::learn` rejects missing `OpticalCutSpec` /
    `IntaglioReliefSpec`, rejects `OPTICAL_SCORE_MAX_BPS + 1`, treats exact
    duplicates as `AlreadyPresent`, blocks lower-tier, version, optical-score,
    and same-tier hash conflicts, accepts monotonic `UpgradedTier`, and rejects
    `attempt_delete`.
  - `intaglio_projection_all_axes_invert_and_refraction_modes`: exercises
    `project_triangles_to_heightfield` across all 4 `IntaglioProjectionAxis`
    variants (`FrontNegZ`, `FrontPosZ`, `TopNegY`, `SideNegX`), non-finite
    margin/bevel sanitization, `bust_top_fraction: Some(0.85)`,
    `invert_depth: true`, and `sample_intaglio_preview_metrics` across
    `FrontTableIntaglio`, `ReversePavilionIntaglio`, and
    `EssexDomeReverseIntaglio`.
  - `scoring_weights_and_bound_divergence_contracts`: verifies reverse
    (`6_500 + 3_500`) and table (`7_500 + 2_500`) weights sum to `10_000`,
    checks `relief_depth_to_bps_pure` endpoints and `u32::MAX` rejection, and
    pins the exact cross-module bound contrasts noted below.

## Real Factual Findings & Scope Boundaries

1. **Power-bonus formula divergence (non-blocking, Kani-verified)**:
   - `intaglio_and_upgrade_scoring::bounded_upgrade_power_bonus_pure` grants
     `clamped / 1_250 + tier.base_power_bonus()` (max `12`).
   - `permanence_and_bounds::card_power_bonus_from_optical_score` grants
     `clamped / 2_500 + tier.base_power_bonus()` (max `8`).
   Both remain unchanged to preserve existing Kani-verified contracts.
2. **Relief grid ceiling divergence (non-blocking)**:
   - `permanence_and_bounds::MAX_RELIEF_DIM_PX` allows `1_024` px in integer
     vault specs, whereas `bevy_gemcut_core::intaglio::MAX_RELIEF_DIM` (enforced
     by `project_triangles_to_heightfield`) caps rasterized relief grids at
     `256` px.
3. **Starter-deck / ante floor scope**:
   - Neither `crates/ef-gemology-catalog` nor
     `crates/ef-card-art-audio-pipeline` owns starter-deck or ante-floor logic
     (zero `ante` / `starter` references in either crate's `src/`).

## Verified Offline Gates

- `cargo fmt -p ef-gemology-catalog -p ef-card-art-audio-pipeline -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-gemology-catalog -p ef-card-art-audio-pipeline --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-gemology-catalog -p ef-card-art-audio-pipeline --lib --tests`: PASS (`66/66`)
  - `ef-card-art-audio-pipeline`: `36/36` (`lib` 0, `bevy_plugin_tests` 0, `g140_card_art_audio_pipeline_audit_tests` 4, `g140_card_art_audio_pipeline_qa_tests` 3, `g141_art_audio_pipeline_qa` 3, `mirror_commercial_gate_tests` 2, `pipeline_tests` 24)
  - `ef-gemology-catalog`: `30/30` (`lib` 0, `ef-gemology-cli` 0, `g140_gemology_catalog_audit_tests` 5, `g140_gemology_catalog_qa_tests` 6, `g141_gemcad_intaglio_qa` 3, `g142_intaglio_refraction_qa` 4, `gemology_catalog_tests` 6, `intaglio_and_upgrade_scoring_tests` 2, `permanence_and_bounds_tests` 4)
- `python3 scripts/check_wall.py`: PASS (`3641 file(s) scanned, 0 violations` prior to adding this doc; re-verified before commit)
