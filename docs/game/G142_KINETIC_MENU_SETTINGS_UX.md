# G142 Live Kinetic Menu and Settings UX Polish

Wave G142.6 audits and hardens live zero-restart settings propagation,
Persona 5 `PunkCutout` slanted diagonal menu controls, and 9-segment VRAM
estimator bar parity across `crates/ef-arena-bevy-gui` and
`crates/ef-live-settings`. Zero `Cargo.toml` or `Cargo.lock` edits were made,
and `crates/ef-live-settings` was left unmodified (read-only audit).

## Fixes Applied (`crates/ef-arena-bevy-gui`)

1. **Propagate `LiveSettingsRes.active.ux.reduced_motion` to kinetic stage
   (`src/g115_unified_mount.rs`)**:
   - Previously, `sync_live_settings_to_subsystems_system` updated
     `LightningSystemState::motion_mode` and
     `G115UnifiedGuiState::last_reduced_motion`, leaving the Bevy
     `ReducedMotion` resource (which drives `KineticForegroundState` and
     slanted `-6 deg` callout cards) stale.
   - Now updates `Option<ResMut<ReducedMotion>>` on transitions where
     `unified.last_reduced_motion != reduced`, snapping callout card slants
     between `-6 deg` and `0 deg` live with zero restarts while preserving
     manual toggles when `LiveSettingsRes` has not changed.
2. **Sync `OddsPersonaHudResource` on `HubToggleReducedMotion`
   (`src/ui.rs`)**:
   - Previously, `ArenaButtonAction::KineticToggleReducedMotion` updated
     `odds_persona.set_reduced_motion(next)`, whereas
     `ArenaButtonAction::HubToggleReducedMotion` omitted that call.
   - Added `odds_persona.set_reduced_motion(rm_on);` to keep both toggles in
     exact parity.

## Regression Suite (`tests/g142_kinetic_menu_settings_ux_qa.rs`)

- `live_settings_reduced_motion_propagates_to_kinetic_stage_and_snaps_slant`:
  flips `ux.reduced_motion` via `SettingsCommandEvent::ApplyImmediate`, checks
  `G115UnifiedGuiState`, `ReducedMotion`, `KineticForegroundState`,
  `requires_app_restart == false`, and all `7` `KineticModeCardMarker` slants
  snapping `-6.0 deg -> 0.0 deg -> -6.0 deg`.
- `live_settings_vram_bar_segments_sum_and_match_documented_budgets`: sweeps
  all `5` `HardwarePreset`s x all `5` `GraphicsPreset`s confirming `9`
  segments summing to `total_mb`, exact `available_budget_mb` matching
  `G141_VRAM_TABLE_PARITY.md` (`23_296`, `7_296`, `5_376`, `3_072`, `1_664`),
  exact `headroom_mb`, finite `[0.0, 1.0]` fractions, and
  `requires_app_restart == false`.
- `zero_restart_kinetic_style_switch_and_viewport_fit_desktop_resolutions`:
  verifies distinct `p5_menu_palette` accents across `PunkCutout`,
  `PainterlySerif`, and `StickerOrbit`, live cycle count `3`, and
  `evaluate_kinetic_viewport_fit` passing at `1280x720` and `1440x900` under
  both standard and reduced motion.
- `hub_reduced_motion_toggle_syncs_odds_persona_and_skip_is_zero_ms`: confirms
  `skip_transition()` settles wipe progress to `1.0` (`0 ms`) and dispatching
  `ArenaButtonAction::HubToggleReducedMotion` updates `ReducedMotion`,
  `KineticForegroundState`, `DesktopModeHubResource.perf_hud`, and
  `OddsPersonaHudResource` together.

## Noted Non-Blocking Observations

- `ef-arena-bevy-gui` does not yet mirror
  `LiveSettingsRes.active.ux.kinetic_menu_style` into `KineticStyleSelection`
  because `GameSettingsV1::default()` selects `PainterlySerif` while Main Menu
  intentionally boots into `PunkCutout`.
- Cross-model VRAM reserve drift between `ef-live-settings::vram_estimator`
  and `ef-live-settings::dlss5_hot_reload_and_vram_budget` remains documented in
  `docs/game/G141_VRAM_TABLE_PARITY.md` (no `ef-live-settings` source edits in
  this branch).

## Offline Verification Results

- `cargo fmt -p ef-arena-bevy-gui -p ef-live-settings -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui -p ef-live-settings --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-live-settings --lib --tests`: PASS (`23/23`: lib `0`, `bevy_plugin_tests` `0`, `dlss5_hot_reload_and_vram_budget_tests` `2`, `g140_live_settings_audit_tests` `3`, `g140_vram_tier_matrix_tests` `3`, `g141_live_settings_qa` `4`, `g141_vram_parity_qa` `3`, `live_settings_tests` `8`)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g142_kinetic_menu_settings_ux_qa --test g129_p5_kinetic_menus_tests --test g115_unified_mount_tests --test g126_live_settings_autopass_bridge_tests --test g127_dlss5_neural_gui_bridge_tests`: PASS (`16/16`: `g115_unified_mount_tests` `3`, `g126_live_settings_autopass_bridge_tests` `3`, `g127_dlss5_neural_gui_bridge_tests` `3`, `g129_p5_kinetic_menus_tests` `3`, `g142_kinetic_menu_settings_ux_qa` `4`; targeted suite subset run per heavy test-binary matrix)
- `python3 scripts/check_wall.py`: PASS (`3636 file(s) scanned, 0 violations`)
