# G144.13 Audit Report: `ef-lapidary-extraction`, `ef-lapidary-bevy-ui`, `ef-gemology-catalog`

- Branch: `feat/g144-lapidary-gemology-audit` (base `dfa9fd18`)
- Zero `Cargo.*`/rules edits; none of the 3 crates depends on `ef-core` (zero raw FNV-1a/SplitMix64 duplication found).

## Production Fixes

1. `crates/ef-gemology-catalog/src/catalog.rs`:
   - Added `sanitize_unit_f64` inside `impl From<OpticalMetrics> for OpticalSummary` so `NaN`, `+/-Inf`, and out-of-range upstream optical readings clamp safely into `[0.0, 1.0]` (finite values in `[0.0, 1.0]` remain bit-exact).
   - Guarded `nearest_mineral_for_ri(ri)` with `if !ri.is_finite()` to fall back deterministically to `MineralKind::Quartz` instead of letting `NaN` comparisons arbitrarily return the first table element.

## Added QA Suites

1. `crates/ef-lapidary-extraction/tests/g144_lapidary_extraction_audit_qa.rs` (2 tests):
   - Verifies `OpticalMetricsBps::from_unit_f64` / `new` / `clamp_bps` sanitize non-finite and out-of-range values and `carat_bonus_bps` stays monotonic within `0..=BPS_SCALE`.
2. `crates/ef-lapidary-bevy-ui/tests/g144_lapidary_ui_audit_qa.rs` (2 tests):
   - Verifies facet/IOR/grade bounds clamping and error variants, and confirms `LapidaryUiSfxCue` + `LapidaryKineticState::tick` sanitize non-finite inputs and scrub non-ASCII/control characters.
3. `crates/ef-gemology-catalog/tests/g144_gemology_catalog_audit_qa.rs` (2 tests):
   - Verifies `OpticalSummary::from` non-finite clamping, `optimize_cut` step rejection, and `project_intaglio_relief` non-finite rejection + deterministic SHA-256 depth digests.
