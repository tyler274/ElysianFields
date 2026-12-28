# G139 Proof Ratchet XIII Sweep (700 Zero-Escape Kani Milestone)

Baseline commit: `d4ff8288` (`652` harnesses)
Target commit: `9abd640c` (`700` harnesses, `+48` across `24` modules)

## Ratchet Totals

| Metric | Previous | Current | Delta |
| --- | --- | --- | --- |
| `kani_harnesses` | 652 | 700 | +48 |
| `verus_proof_fns` | 76 | 76 | 0 |
| `lean_theorems` | 123 | 123 | 0 |
| `forbid_unsafe_game_crates` | 192 | 195 | +3 |

All `24` audited modules added in `d4ff8288..9abd640c` contain **0** proof-escape primitives.

## Audited Modules and Harnesses (24 modules, 48 harnesses)

| Module | Count | Harnesses |
| --- | --- | --- |
| `crates/bevy-kinetic-ui/src/spring_and_stagger_bounds.rs` | 2 | `kani_damping_ratio_and_stagger_delay_bounds`, `kani_stagger_sequence_duration_overflow_safe` |
| `crates/bevy-wesl-gemstone/src/gemstone_dispersion_and_bounce_bounds.rs` | 2 | `kani_gemstone_ior_and_abbe_dispersion_bounds`, `kani_gemstone_bounce_cap_and_profile_bounds` |
| `crates/bevy-wesl-hair/src/hair_strand_and_roughness_bounds.rs` | 2 | `proof_hair_strand_count_cap_and_allocation_bounds`, `proof_hair_roughness_bps_and_cuticle_shift_bounds` |
| `crates/bevy-wesl-wetness/src/wetness_film_and_angle_bounds.rs` | 2 | `kani_film_thickness_and_contact_angle_bounds`, `kani_wetness_roughness_modulation_monotonic_and_bounded` |
| `crates/ef-arena-gui-e2e/src/e2e_step_and_assertion_bounds.rs` | 2 | `kani_e2e_step_cap_and_monotonic_progression`, `kani_e2e_assertion_exact_conservation` |
| `crates/ef-bevy-ecs-tabletop/src/tabletop_pool_and_batch_sync_bounds.rs` | 2 | `kani_entity_pool_capacity_and_spawn_despawn_bounds`, `kani_batch_sync_cap_and_exact_conservation` |
| `crates/ef-bevy-rules-ecs/src/layer_order_and_sba_bounds.rs` | 2 | `kani_cr613_layer_sublayer_key_strict_order`, `kani_sba_cap_and_trigger_queue_bounds_conservation` |
| `crates/ef-bevy-table-3d/src/table_slot_and_orbit_bounds.rs` | 2 | `kani_slot_grid_coord_and_flat_index_bounds`, `kani_orbit_pitch_yaw_and_elevation_bounds` |
| `crates/ef-desktop-wasm-runner/src/canvas_and_frame_step_bounds.rs` | 2 | `kani_canvas_dim_and_dpr_scaling_bounds`, `kani_frame_step_budget_clamping_and_validation` |
| `crates/ef-game-shell/src/shell_panel_and_focus_bounds.rs` | 2 | `kani_shell_panel_mutual_exclusion_exact`, `kani_focus_stack_symmetry_and_toast_cap_conservation` |
| `crates/ef-gpu-offscreen/src/target_dim_and_readback_bounds.rs` | 2 | `kani_target_dim_and_row_pitch_256_alignment_bounds`, `kani_checked_readback_byte_budget_bounds` |
| `crates/ef-lapidary-bevy-ui/src/facet_and_ior_bounds.rs` | 2 | `kani_facet_and_ior_clamping_and_validation_bounds`, `kani_gem_grade_bps_and_preview_bounds_invariants` |
| `crates/ef-live-window-bridge/src/event_queue_and_resize_bounds.rs` | 2 | `proof_event_queue_capacity_and_admission_conservation`, `proof_window_resize_and_dpi_scale_bps_bounds` |
| `crates/ef-raytraced-audio-bevy/src/ray_bounce_and_absorption_bounds.rs` | 2 | `kani_bounce_depth_and_absorption_bps_bounds`, `kani_reflection_energy_monotonic_attenuation` |
| `crates/ef-replicon-transport/src/replication_window_and_seat_filter_bounds.rs` | 2 | `proof_seat_filter_zero_cross_seat_leak`, `proof_replication_window_and_tick_rate_cap_bounds` |
| `crates/ef-roguelike-ui/src/relic_slot_and_choice_bounds.rs` | 2 | `kani_relic_slot_capacity_and_choice_index_bounds`, `kani_currency_spend_conservation_and_guard` |
| `crates/ef-scene-studio/src/studio_timeline_and_preset_bounds.rs` | 2 | `kani_timeline_duration_and_camera_fov_bounds`, `kani_preset_slot_index_bounds_exact` |
| `crates/ef-tabletop-3d/src/playmat_and_zoom_bounds.rs` | 2 | `proof_playmat_dimensions_and_zoom_bounds`, `proof_permanent_slot_index_strictly_below_capacity` |
| `crates/ef-ui-catalog/src/catalog_entry_and_contrast_bounds.rs` | 2 | `kani_catalog_entry_cap_and_swatch_channel_bounds`, `kani_integer_luminance_and_contrast_ratio_bounds` |
| `crates/ef-virtual-geometry/src/cluster_lod_and_triangle_budget_bounds.rs` | 2 | `kani_lod_level_and_cluster_index_bounds`, `kani_triangle_budget_clamping_never_exceeds_budget` |
| `crates/elysian-bevy-probe/src/bevy_probe_tick_and_delta_bounds.rs` | 2 | `kani_probe_tick_cap_and_frame_delta_bounds`, `kani_probe_cumulative_runtime_overflow_safe` |
| `crates/elysian-smoke/src/smoke_probe_and_latency_bounds.rs` | 2 | `kani_smoke_probe_cap_and_latency_bounds`, `kani_smoke_outcome_conservation_exact` |
| `crates/m1-accessibility/src/a11y_scale_and_contrast_bounds.rs` | 2 | `kani_font_scale_and_touch_target_bounds`, `kani_integer_contrast_ratio_symmetric_and_threshold_exact` |
| `crates/m1-mobile-lifecycle/src/lifecycle_and_memory_bounds.rs` | 2 | `proof_lifecycle_transitions_fail_closed_and_render_gate`, `proof_memory_pressure_budget_monotonic_and_timeout_bounds` |

## Verification

- `python3 scripts/check_proof_ratchet.py`: PASS before and after bumping `kani_harnesses` to `700`.
- `python3 scripts/check_wall.py`: PASS.
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates: 0`).
