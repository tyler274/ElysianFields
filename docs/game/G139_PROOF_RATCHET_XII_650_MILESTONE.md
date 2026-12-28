# G139 Proof Ratchet XII Sweep (650+ Zero-Escape Kani Milestone)

Baseline commit: `2b29e945` (`614` harnesses)
Target commit: `d4ff8288` (`652` harnesses, `+38` across `19` modules)

## Ratchet Totals

| Metric | Previous | Current | Delta |
| --- | --- | --- | --- |
| `kani_harnesses` | 614 | 652 | +38 |
| `verus_proof_fns` | 76 | 76 | 0 |
| `lean_theorems` | 123 | 123 | 0 |
| `forbid_unsafe_game_crates` | 190 | 192 | +2 |

All `19` audited modules added in `2b29e945..d4ff8288` contain **0** proof-escape primitives.

## Audited Modules and Harnesses (19 modules, 38 harnesses)

| Module | Count | Harnesses |
| --- | --- | --- |
| `crates/ef-arena-playable-slice/src/slice_turn_and_legal_action_bounds.rs` | 2 | `kani_slice_turn_cap_and_legal_action_bounds`, `kani_slice_life_total_and_hand_size_clamping` |
| `crates/ef-ecs-verifier/src/archetype_and_invariant_bounds.rs` | 2 | `kani_archetype_capacity_and_generation_wrap_safety`, `kani_invariant_check_accounting_exact_conservation` |
| `crates/ef-gpu-compute-kernels/src/compute_dispatch_and_buffer_bounds.rs` | 2 | `proof_workgroup_dispatch_and_buffer_bytes_bounded`, `proof_tile_partition_range_in_bounds_and_conserved` |
| `crates/ef-gpu-holo-summon-render/src/holo_pass_budget_and_layer_bounds.rs` | 2 | `kani_holo_pass_budget_and_layer_cap_bounds`, `kani_opacity_bps_clamp_and_source_over_bounded` |
| `crates/ef-net-session-sync/src/session_sequence_and_delta_bounds.rs` | 2 | `kani_session_sequence_strictly_monotonic_and_overflow_safe`, `kani_delta_bytes_clamp_and_packet_conservation` |
| `crates/ef-perf-bench-suite/src/percentile_and_regression_bounds.rs` | 2 | `kani_percentile_triple_ordering_exact`, `kani_regression_bps_overflow_safe_and_fail_closed` |
| `crates/ef-qa-soak/src/soak_duration_and_conservation_bounds.rs` | 2 | `proof_soak_ticks_clamp_and_validate_exact`, `proof_soak_outcome_conservation_and_zero_crash_gate` |
| `crates/ef-roguelike-bevy-screens/src/screen_transition_and_depth_bounds.rs` | 2 | `kani_map_depth_clamp_and_screen_transition_matrix`, `kani_screen_history_cap_and_depth_symmetry` |
| `crates/ef-spatial-audio-director/src/emitter_and_thunder_delay_bounds.rs` | 2 | `kani_emitter_cap_and_attenuation_gain_bps_bounds`, `kani_thunder_delay_ms_monotonic_and_overflow_safe` |
| `crates/ef-stage3d-core/src/stage_timeline_and_stem_bounds.rs` | 2 | `kani_stage_cue_window_and_timeline_monotonic`, `kani_stem_gain_clamp_and_polyphony_cap_bounds` |
| `crates/ef-stem-mixer-hud/src/stem_volume_and_mute_mask_bounds.rs` | 2 | `proof_stem_volume_and_channel_index_bounds`, `proof_stem_solo_mute_effective_gain_exact` |
| `crates/ef-swarm-worktree/src/worktree_lease_and_path_bounds.rs` | 2 | `kani_worktree_lease_cap_and_exact_conservation`, `kani_relative_path_sanitation_fail_closed` |
| `crates/ef-tabletop-hud-ux/src/hud_layout_and_containment_bounds.rs` | 2 | `kani_hud_safe_area_and_scale_bps_bounds`, `kani_panel_containment_overflow_safe_exact` |
| `crates/ef-targeting-arrow-ux/src/bezier_and_arrow_cap_bounds.rs` | 2 | `kani_bezier_control_points_clamp_within_viewport`, `kani_segment_tessellation_and_arrow_cap_bounds` |
| `crates/ef-vfx-timeline/src/vfx_keyframe_and_duration_bounds.rs` | 2 | `proof_vfx_keyframe_monotonic_and_duration_bounds`, `proof_vfx_active_cap_and_opacity_bps_bounds` |
| `crates/ef-viewport-wgpu-bridge/src/surface_and_frame_pacing_bounds.rs` | 2 | `proof_surface_dims_and_pixel_count_bounded`, `proof_frame_pacing_fps_and_us_budget_monotonic` |
| `crates/ef-vrm-stage/src/stage_camera_and_light_bounds.rs` | 2 | `kani_stage_camera_distance_and_fov_clamping`, `kani_stage_light_cap_and_pool_bounds` |
| `crates/ef-vrm-summon-rig-bridge/src/bone_index_and_spring_chain_bounds.rs` | 2 | `kani_vrm_bone_index_and_rig_cap_bounds`, `kani_spring_damping_bps_and_velocity_decay_bounded` |
| `crates/ef-xmage-log-oracle/src/log_turn_order_and_action_bounds.rs` | 2 | `kani_turn_order_monotonic_and_action_cap_bounds`, `kani_log_action_conservation_exact` |

## Verification

- `python3 scripts/check_proof_ratchet.py`: PASS before and after bumping `kani_harnesses` to `652`.
- `python3 scripts/check_wall.py`: PASS.
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS.
