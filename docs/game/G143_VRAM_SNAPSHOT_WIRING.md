# G143.4 VRAM Snapshot and Zero-Restart Report Wiring

## Changes

- **`crates/ef-live-settings/src/dlss5_hot_reload_and_vram_budget.rs`** (+ `lib.rs` re-exports):
  - Added `VramTierSummaryRow`, `LiveVramTierReport`, `summarize_vram_tiers_report`, and `build_zero_restart_vram_report`.
  - Evaluates `evaluate_dlss5_vram_budget` and `tier.classify_usage_status(...)` across all 7 ascending tiers in `GpuVramTier::ALL`, computing a deterministic FNV-1a 64-bit `digest` via `ef_core::digest::fnv1a_64`.
- **`crates/ef-playable-shell/src/live_settings_and_a11y_routing.rs`** (+ `lib.rs` re-exports):
  - Added `ShellVramHudSnapshot`, `summarize_live_settings_vram_bands`, and `build_shell_vram_hud_snapshot`.
  - Wires `CANONICAL_VRAM_TIER_SPECS` / `summarize_preset_vram_bands` directly into live shell HUD snapshots alongside configured budget pressure status, `min_green_tier_label`, and a deterministic 16-hex-char digest via `save_profile::fnv1a_64_digest`.
- Preserves all existing public API signatures, struct layouts (`LiveSettingsHotSwapReceipt`), and Kani proof contracts.
- Added regression tests:
  - `crates/ef-live-settings/tests/g143_vram_report_wiring_qa.rs` (`#![forbid(unsafe_code)]`, 2 tests)
  - `crates/ef-playable-shell/tests/g143_vram_snapshot_wiring_qa.rs` (`#![forbid(unsafe_code)]`, 2 tests)

## Verification

Offline commands executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-playable-shell -p ef-live-settings -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-playable-shell -p ef-live-settings --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-playable-shell -p ef-live-settings --lib --tests`: PASS (`66/66`)
  - `ef-live-settings` (`28/28`): `lib` 0, `bevy_plugin_tests` 0, `dlss5_hot_reload_and_vram_budget_tests` 2, `g140_live_settings_audit_tests` 3, `g140_vram_tier_matrix_tests` 3, `g141_live_settings_qa` 4, `g141_vram_parity_qa` 3, `g142_vram_reconcile_qa` 3, `g143_vram_report_wiring_qa` 2, `live_settings_tests` 8
  - `ef-playable-shell` (`38/38`): `lib` 21, `g140_playable_shell_audit_tests` 3, `g140_playable_shell_qa_tests` 3, `g141_playable_shell_qa` 5, `g142_vram_band_parity_qa` 2, `g143_vram_snapshot_wiring_qa` 2, `live_settings_and_a11y_routing_tests` 2
- `python3 scripts/check_wall.py`: PASS (`3701 file(s) scanned, 0 violations`)
