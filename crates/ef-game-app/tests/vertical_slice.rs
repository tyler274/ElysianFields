//! Integration tests verifying the library and CLI vertical-slice contract.

use std::process::Command;

use ef_game_app::{PillarStatus, VerticalSliceReport, run_headless_vertical_slice};
use ef_game_shell::GameModeState;
use ef_mtg_tutorial::GuidanceLevel;
use ef_roguelike_pvpve::BETRAYAL_STINGER_CUE;

#[test]
fn library_vertical_slice_passes_all_twenty_pillars() {
    let report = run_headless_vertical_slice().expect("vertical slice should succeed");
    assert!(report.all_pillars_passed);
    assert_eq!(report.catalog_card_count, 37);

    // Pillar 1: Act 0 guided tutorial
    assert_eq!(report.act0_tutorial.status, PillarStatus::Passed);
    assert_eq!(report.act0_tutorial.mode, GameModeState::GuidedTutorial);
    assert_eq!(report.act0_tutorial.guidance_level, GuidanceLevel::HandHeld);
    assert!(report.act0_tutorial.locked_source_preserved);
    assert!(report.act0_tutorial.card_slab_entity_spawned);
    assert!(report.act0_tutorial.phase2_stinger_cue_id.is_some());

    // Pillar 2: 4-player Commander skirmish & fog-of-war redaction
    assert_eq!(report.commander_skirmish.status, PillarStatus::Passed);
    assert_eq!(report.commander_skirmish.seat_count, 4);
    assert_ne!(
        report.commander_skirmish.initial_priority_seat,
        report.commander_skirmish.updated_priority_seat
    );
    assert!(report.commander_skirmish.unauthorized_cross_seat_rejected);
    assert_eq!(
        report
            .commander_skirmish
            .fog_of_war_redaction
            .leaked_opponent_hand_ids,
        0
    );
    assert_eq!(
        report
            .commander_skirmish
            .fog_of_war_redaction
            .leaked_library_ids,
        0
    );

    // Pillar 3: Divergent Universe + Currency Wars + Trashy Raccoon PvPvE
    assert_eq!(report.roguelike_pvpve.status, PillarStatus::Passed);
    assert_eq!(report.roguelike_pvpve.plane_count, 3);
    assert!(
        report
            .roguelike_pvpve
            .covert_allegiance_redacted_before_betrayal
    );
    assert!(report.roguelike_pvpve.betrayal_stinger_fired);
    assert_eq!(
        report.roguelike_pvpve.betrayal_stinger_cue_id,
        BETRAYAL_STINGER_CUE
    );
    assert!(report.roguelike_pvpve.overt_betrayal_public_after_reveal);

    // Pillar 4: Stage3D theater
    assert_eq!(report.stage3d_theater.status, PillarStatus::Passed);
    assert_eq!(report.stage3d_theater.beats_played, 2);
    assert!(report.stage3d_theater.playback_completed);
    assert_eq!(report.stage3d_theater.voicebox_endpoint_host, "127.0.0.1");

    // Pillar 5: Dormant clinic cartridge
    assert_eq!(report.dormant_clinic.status, PillarStatus::Passed);
    assert_eq!(
        report.dormant_clinic.mode,
        GameModeState::DormantClinicCartridge
    );
    assert_eq!(report.dormant_clinic.cartridge_state, "inactive_decoupled");
    assert_eq!(report.dormant_clinic.shell_error_count, 0);

    // Pillar 6: Universal MTG subgames/layers, Oracle showcase, Judge Scenarios, Penacony/Planar catalogs
    let p6 = &report.universal_mtg_and_penacony;
    assert_eq!(p6.status, PillarStatus::Passed);
    assert!(p6.passed);
    assert_eq!(p6.subgame_max_depth_reached, 2);
    assert!(p6.subgame_max_depth_guard_rejected);
    assert_eq!(p6.subgame_returned_library_cards, 4);
    assert!(p6.layer_dependency_order_verified);
    assert_eq!(p6.layer_dependency_trace_len, 2);
    assert_eq!(p6.showcase_card_count, 26);
    assert!(p6.showcase_avg_coverage_pct >= 80.0);
    assert_eq!(p6.judge_scenarios_total, 20);
    assert_eq!(p6.judge_scenarios_passed, 20);
    assert_eq!(p6.total_hsr_card_records, 356);
    assert_eq!(p6.penacony_set1_count, 246);
    assert_eq!(p6.penacony_set2_count, 30);
    assert_eq!(p6.xianzhou_luofu_count, 20);
    assert_eq!(p6.amphoreus_count, 20);
    assert_eq!(p6.draft_total_drafted_cards, 240);
    assert_eq!(p6.draft_seat_count, 4);
    assert_eq!(p6.draft_legal_decks_count, 4);

    // Pillar 7: Path-tracing, 19-bone rig retargeting + cloth capsules, Scene Studio
    let p7 = &report.pathtrace_rig_and_studio;
    assert_eq!(p7.status, PillarStatus::Passed);
    assert!(p7.passed);
    assert!(p7.pathtrace.bvh_ray_hit);
    assert!(p7.pathtrace.hosiery_energy_conserved);
    assert!(p7.pathtrace.hosiery_energy_sum <= 1.0 + 1e-5);
    assert!(p7.pathtrace.desktop_120hz_budget_passed);
    assert_eq!(p7.rig_retarget.bone_count, 19);
    assert!(p7.rig_retarget.max_quat_norm_err < 1e-4);
    assert_eq!(p7.rig_retarget.exported_cloth_capsule_count, 8);
    assert!(p7.scene_studio.undo_restored_digest);
    assert_eq!(
        p7.scene_studio.scene_digest_before_edit,
        p7.scene_studio.scene_digest_after_undo
    );
    assert_ne!(
        p7.scene_studio.scene_digest_before_edit,
        p7.scene_studio.scene_digest_after_edit
    );
    assert!(p7.scene_studio.inspector_valid);
    assert_eq!(p7.scene_studio.hot_reload_added_events, 1);
    assert_eq!(p7.scene_studio.hot_reload_modified_events, 1);

    // Pillar 8: Campaign meta, asset baker, bulk MTG ratchet, LFS publisher, GPU golden
    let p8 = &report.campaign_meta_and_production_ops;
    assert_eq!(p8.status, PillarStatus::Passed);
    assert!(p8.passed);
    assert!(p8.temp_dirs_cleaned);
    assert_eq!(p8.campaign_meta.world_count, 6);
    assert_eq!(p8.campaign_meta.volume_count, 23);
    assert_eq!(p8.campaign_meta.stage3d_act_slot_count, 51);
    assert!(p8.campaign_meta.spoiler_firewall_passed);
    assert_eq!(
        p8.campaign_meta.dormant_clinic_slot_access,
        "dormant_decoupled"
    );
    assert!(p8.campaign_meta.destruction_aspect_unlocked);
    assert!(p8.campaign_meta.save_round_trip_verified);
    assert_eq!(p8.campaign_meta.advanced_current_world, "Jarilo-VI");
    assert_eq!(p8.campaign_meta.unlocked_stage3d_acts, 2);
    assert!(p8.asset_bake.passed);
    assert!(p8.asset_bake.vrm_glbs_validated >= 1);
    assert!(p8.asset_bake.key_art_pngs >= 1);
    assert!(p8.asset_bake.total_bytes > 0);
    assert_eq!(p8.mtg_bulk.archetype_cards_parsed, 100);
    assert_eq!(p8.mtg_bulk.total_cards, 100);
    assert!(p8.mtg_bulk.ratchet_passed);
    assert!(p8.lfs_publish.files_copied > 0);
    assert!(p8.lfs_publish.lfs_tracked_files > 0);
    assert!(p8.lfs_publish.noop_dry_run_only);
    assert!(p8.lfs_publish.argv_only_git_verified);
    assert!(p8.gpu_golden.passed);
    assert!(p8.gpu_golden.lfs_audit_passed);
    assert_eq!(p8.gpu_golden.resolution, 16);
    assert_eq!(p8.gpu_golden.captured_count, 4);

    // Pillar 9: Beyond-Arena 3D models, swarm clarity, deckbuilder, mulligan, replay parity & 6-axis matrix
    let p9 = &report.beyond_arena_and_interactive_match;
    assert_eq!(p9.status, PillarStatus::Passed);
    assert!(p9.passed);
    assert!(p9.deck_round_trip_lossless);
    assert!(p9.standard_legality_passed);
    assert_eq!(p9.mulligan_free_first_required_bottom, 0);
    assert!(p9.sideboard_pool_conserved);
    assert!(p9.budget_3d_respected);
    assert_eq!(p9.stress_permanent_count, 1028);
    assert!(p9.cluster_split_conserved);
    assert_eq!(p9.stack_raw_triggers, 40);
    assert_eq!(p9.stack_cluster_count, 1);
    assert!(p9.combo_loop_banner_count >= 1);
    assert!(p9.arrow_auto_filtered);
    assert!(p9.tactical_flat_ghost_ok);
    assert!(p9.clarity_whoosh_emitted);
    assert!(p9.concede_cleanup_verified);
    assert!(p9.replay_digest_match);
    assert_eq!(p9.parity_axes_total, 6);
    assert_eq!(p9.parity_axes_passed, 6);

    // Pillar 10: Bevy 3D tabletop runtime, extended MTG mechanics, Commander lobby & 5-world story campaign
    let p10 = &report.bevy_3d_mechanics_lobby_story;
    assert_eq!(p10.status, PillarStatus::Passed);
    assert!(p10.passed);
    assert!(p10.bevy_3d_budget_ok);
    assert_eq!(p10.bevy_3d_total_tokens_represented, 1_048);
    assert!(p10.bevy_3d_clarity_converged_150ms);
    assert!(p10.bevy_3d_camera_pan_ok);
    assert_eq!(p10.mechanics_checks_total, 7);
    assert_eq!(p10.mechanics_checks_passed, 7);
    assert_eq!(p10.lobby_player_count, 4);
    assert!(p10.lobby_rule0_consensus);
    assert!(p10.lobby_redaction_verified);
    assert_eq!(p10.lobby_emote_deliveries, 2);
    assert!(p10.lobby_reconnect_missed_events >= 1);
    assert!(p10.lobby_spectator_delay_ok);
    assert_eq!(p10.story_encounters_completed, 5);
    assert_eq!(p10.story_worlds_covered, 5);
    assert_eq!(p10.story_boss_phase2_triggers, 5);
    assert_eq!(p10.story_hsr_catalog_cards, 356);
    assert!(p10.story_total_xp_awarded > 0);
    assert!(p10.story_total_cards_unlocked > 0);

    // Pillar 11: Audio director, offline voice cast bridge & synchronized VFX choreography
    let p11 = &report.audio_voice_vfx_choreography;
    assert_eq!(p11.status, PillarStatus::Passed);
    assert!(p11.passed);
    assert!(p11.boss_phase_stinger_emitted);
    assert!((p11.ducked_music_gain_db - (-6.0)).abs() < 1e-4);
    assert!(p11.recovered_music_gain_db.abs() < 1e-4);
    assert!(p11.commercial_blocked_fail_closed);
    assert!(p11.commercial_resolved_passed);
    assert!(p11.non_commercial_attribution_ok);
    assert_eq!(p11.voice_canonical_profile_count, 9);
    assert!(p11.voice_commercial_fallback_count >= 1);
    assert!(p11.voice_lexicon_term_count >= 7);
    assert!(p11.voice_timeline_monotonic);
    assert!(p11.voice_timeline_end_ms > 0);
    assert_eq!(p11.vfx_total_entries, 15);
    assert!(p11.vfx_total_keyframes >= 60);
    assert!(p11.vfx_all_sorted_chronologically);
    assert!(p11.vfx_all_skip_modes_non_blocking);
    assert!(p11.vfx_turbo_faster_than_cinematic);
    assert!(p11.vfx_skip_zero_blocking_ms);

    // Pillar 12: Roguelike run engine, PvPvE betrayal & meta-progression
    let p12 = &report.roguelike_pvpve_and_meta_progression;
    assert_eq!(p12.status, PillarStatus::Passed);
    assert!(p12.passed);
    assert!(p12.roguelike_boss_defeated);
    assert_eq!(p12.roguelike_total_layers, 10);
    assert_eq!(p12.roguelike_nodes_cleared, 10);
    assert!(p12.roguelike_score > 0);
    assert!(p12.roguelike_deterministic);
    assert!(p12.daily_seed_verified);
    assert!(p12.daily_rejects_bad_logs);
    assert_eq!(p12.pvpve_branches_verified, 3);
    assert!(p12.pvpve_economy_conserved_all);
    assert!(p12.pvpve_deterministic);
    assert_eq!(p12.meta_max_ascension_unlocked, 3);
    assert!(p12.meta_mythic_percent.is_some());
    assert_eq!(p12.meta_unlocked_cosmetics_count, 1);
    assert!(p12.meta_wildcard_total > 0);
    assert_eq!(p12.meta_save_schema_version, 2);
    assert!(p12.meta_save_roundtrip_verified);
    assert!(p12.meta_deterministic);

    // Pillar 13: Universal card factory, multi-platform render viewport plan & 11-axis extended QA soak
    let p13 = &report.card_factory_render_and_extended_qa;
    assert_eq!(p13.status, PillarStatus::Passed);
    assert!(p13.passed);
    assert_eq!(p13.card_factory_total_cards, 12);
    assert_eq!(p13.card_factory_covered_families, 12);
    assert!(p13.card_factory_outlier_tasks > 0);
    assert!(p13.card_factory_engine_health_ok);
    assert!(p13.card_factory_deterministic);
    assert!(p13.render_all_budgets_ok);
    assert!(p13.render_hosiery_shader_valid);
    assert_eq!(p13.render_desktop_passes, 10);
    assert_eq!(p13.render_mobile_passes, 8);
    assert_eq!(p13.render_webgpu_passes, 7);
    assert!(p13.render_desktop_hosiery_active);
    assert!(p13.render_deterministic);
    assert_eq!(p13.soak_total_axes, 11);
    assert_eq!(p13.soak_passed_axes, 11);
    assert_eq!(p13.soak_total_violations, 0);
    assert!(p13.soak_all_passed);
    assert!((p13.scorecard_overall_score_pct - 100.0).abs() < f64::EPSILON);
    assert!(p13.scorecard_ready_for_playtest);
    assert_eq!(p13.scorecard_blocking_issues_count, 0);

    // Pillar 14: Pass-descriptor bridge, resumable multi-set ingest & delayed spectator broadcast
    let p14 = &report.wgpu_bridge_ingest_and_broadcast;
    assert_eq!(p14.status, PillarStatus::Passed);
    assert!(p14.passed);
    assert_eq!(p14.bridge_desktop_passes, 10);
    assert_eq!(p14.bridge_mobile_passes, 8);
    assert_eq!(p14.bridge_webgpu_passes, 7);
    assert!(p14.bridge_all_webgpu_checks_passed);
    assert!(p14.bridge_webgpu_zero_accel_structs);
    assert_eq!(p14.bridge_hosiery_uniform_bytes, 48);
    assert!(p14.bridge_hosiery_uniform_aligned_16b);
    assert!(p14.bridge_deterministic);
    assert_eq!(p14.ingest_completed_sets, 3);
    assert_eq!(p14.ingest_total_sets, 3);
    assert_eq!(p14.ingest_total_cards_processed, 38);
    assert!(p14.ingest_lfs_delta_verified);
    assert_eq!(p14.ingest_lfs_unchanged_oids, 2);
    assert!(p14.ingest_deterministic);
    assert!(p14.broadcast_redaction_gate_verified);
    assert!(p14.broadcast_caster_reveal_verified);
    assert!(p14.broadcast_zero_live_leak_verified);
    assert_eq!(p14.broadcast_win_prob_total_bps, 10_000);
    assert!(p14.broadcast_win_prob_balanced);
    assert!(p14.broadcast_clip_bookmark_count >= 1);
    assert!(p14.broadcast_deterministic);

    // Pillar 15: Live 10-screen client loop, Stage3D theater player & 24-pod Commander AI playtest
    let p15 = &report.playable_client_theater_and_playtest;
    assert_eq!(p15.status, PillarStatus::Passed);
    assert!(p15.passed);
    assert_eq!(p15.client_screens_visited, 10);
    assert_eq!(p15.client_expected_screens, 10);
    assert!(p15.client_total_frames >= 10);
    assert!(p15.client_pause_resume_verified);
    assert!(p15.client_disconnect_reconnect_verified);
    assert!(p15.client_all_modes_verified);
    assert!(p15.client_smoke_all_verified);
    assert!(p15.client_deterministic);
    assert_eq!(p15.theater_frame_count, 5);
    assert_eq!(p15.theater_camera_shots_count, 5);
    assert!(p15.theater_all_frames_spoiler_safe);
    assert!(p15.theater_commercial_gate_passed);
    assert_eq!(p15.theater_commercial_fallback_count, 3);
    assert_eq!(p15.theater_skip_duration_ms, 0);
    assert_eq!(p15.theater_skip_blocking_ms, 0);
    assert!(p15.theater_boss_phase_music_visited);
    assert!(p15.theater_deterministic);
    assert_eq!(p15.playtest_pods_played, 24);
    assert!(p15.playtest_bps_conserved);
    assert_eq!(p15.playtest_hidden_info_leaks, 0);
    assert!(p15.playtest_replay_determinism_ok);
    assert!(p15.playtest_deterministic);

    // Pillar 16: HSR +60 planar expansion, net session sync & Arena telemetry HUD
    let p16 = &report.hsr_expansion_sync_and_hud;
    assert_eq!(p16.status, PillarStatus::Passed);
    assert!(p16.passed);
    assert_eq!(p16.expansion_card_count, 60);
    assert_eq!(p16.expansion_base_catalog_count, 356);
    assert_eq!(p16.expansion_combined_unique_count, 416);
    assert_eq!(p16.expansion_duplicate_id_count, 0);
    assert!(p16.expansion_all_sets_exact);
    assert!(p16.expansion_spoiler_firewall_clean);
    assert!(p16.expansion_all_oracle_compiled_ok);
    assert_eq!(p16.expansion_factory_outlier_count, 0);
    assert!(p16.expansion_factory_health_ok);
    assert!(p16.expansion_deterministic);
    assert_eq!(p16.sync_player_count, 4);
    assert!(p16.sync_spectator_count >= 1);
    assert!(p16.sync_per_seat_redacted);
    assert!(p16.sync_zero_opponent_leaks);
    assert!(p16.sync_spectator_delay_gated);
    assert!(p16.sync_monotonic_seq);
    assert!(p16.sync_reconnect_converged);
    assert!(p16.sync_desync_recovered);
    assert!(p16.sync_deterministic);
    assert_eq!(p16.hud_profiles_checked, 5);
    assert!(p16.hud_all_profiles_wcag_ok);
    assert!(p16.hud_all_profiles_glyphs_unique);
    assert!(p16.hud_global_min_contrast_x100 >= 450);
    assert_eq!(p16.hud_token_count, 1_000);
    assert!(p16.hud_lod_budget_ok);
    assert!(p16.hud_ecs_budget_ok);
    assert!(p16.hud_hesitation_hints_count > 0);
    assert!(p16.hud_narration_event_count > 0);
    assert!(p16.hud_deterministic);

    // Pillar 17: GPU arena lifecycle verifier, formal invariant suite & Loom async concurrency audit
    let p17 = &report.gpu_arena_formal_and_loom;
    assert_eq!(p17.status, PillarStatus::Passed);
    assert!(p17.passed);
    assert_eq!(p17.gpu_platform_count, 3);
    assert!(p17.gpu_all_platforms_budget_ok);
    assert_eq!(p17.gpu_hosiery_block_size_bytes, 48);
    assert!(p17.gpu_hosiery_aligned_16b);
    assert!(p17.gpu_hosiery_padding_zeroed);
    assert_eq!(p17.gpu_soak_frame_count, 300);
    assert_eq!(p17.gpu_soak_high_water_growth_bytes, 0);
    assert_eq!(p17.gpu_soak_end_live_bytes, 0);
    assert!(p17.gpu_soak_zero_leak_verified);
    assert!(p17.gpu_deterministic);
    assert_eq!(p17.formal_passed_count, 10);
    assert_eq!(p17.formal_total_count, 10);
    assert!(p17.formal_kani_harness_count >= 10);
    assert!(p17.formal_all_models_verified);
    assert!(p17.formal_deterministic);
    assert!(p17.loom_model_count >= 10);
    assert!(p17.loom_async_future_count >= 5);
    assert_eq!(p17.loom_unsafe_blocks, 0);
    assert!(p17.loom_all_invariants_passed);
    assert_eq!(p17.loom_gpu_in_flight_permits, 0);
    assert_eq!(p17.loom_asset_stale_rejections, 1);
    assert_eq!(p17.loom_ui_transitions_rolled_back, 1);
    assert!(p17.loom_deterministic);

    // Pillar 18: WGSL shader lab, Bevy 0.20.1 RenderGraph/RTXDI 3.0 & offscreen GPU capture
    let p18 = &report.live_renderer_shader_lab_and_offscreen;
    assert_eq!(p18.status, PillarStatus::Passed);
    assert!(p18.passed);
    assert_eq!(p18.shader_total_count, 9);
    assert_eq!(p18.shader_existing_count, 4);
    assert_eq!(p18.shader_lab_count, 5);
    assert!(p18.shader_all_valid);
    assert_eq!(p18.shader_hosiery_uniform_bytes, Some(48));
    assert!(p18.shader_hosiery_layout_matches_bridge);
    assert_eq!(p18.shader_unified_reservoir_bytes, Some(64));
    assert!(p18.shader_unified_reservoir_matches_64b);
    assert!(p18.shader_deterministic);
    assert_eq!(p18.renderer_node_count, 6);
    assert_eq!(p18.renderer_measured_frames, 300);
    assert!(p18.renderer_zero_capacity_growth);
    assert!(p18.renderer_arena_audit_passed);
    assert!(p18.renderer_all_passes_passed);
    assert_eq!(p18.renderer_reconnection_mode, "footprint");
    assert!(p18.renderer_unified_di_gi_reservoir);
    assert!(p18.renderer_reciprocal_neighbor_pairing);
    assert!(p18.renderer_dlss_rr_auto_decorrelation);
    assert_eq!(p18.renderer_hosiery_block_size_bytes, 48);
    assert!(p18.renderer_deterministic);
    assert_eq!(p18.offscreen_width, 512);
    assert_eq!(p18.offscreen_height, 512);
    assert_eq!(p18.offscreen_scene_count, 4);
    assert_eq!(p18.offscreen_total_leaked_bytes, 0);
    assert!(p18.offscreen_all_passed);

    // Pillar 19: Neural rendering frontier (DVSM, DiffusionRenderer, LSS, coop-vec BRDF & reservoir splat)
    let p19 = &report.neural_rendering_frontier;
    assert_eq!(p19.status, PillarStatus::Passed);
    assert!(p19.passed);
    assert_eq!(p19.dvsm_kv_cache_bytes, 0);
    assert!(p19.dvsm_flops_per_ray > 0);
    assert!(p19.dvsm_deterministic);
    assert_eq!(p19.diffusion_channel_count, 5);
    assert_eq!(p19.diffusion_relight_pass_count, 4);
    assert!(p19.diffusion_deterministic);
    assert!(p19.lss_segment_count >= 6);
    assert!(p19.lss_hit_detected);
    assert_eq!(p19.coop_vec_tile_width, 8);
    assert!(p19.all_materials_bounded);
    assert!(!p19.reservoir_fg_disoccluded);
    assert!(p19.reservoir_bg_disoccluded);
    assert!(p19.reservoir_ok);
    assert!(p19.showcase_deterministic);

    // Pillar 20: Virtual geometry & asset streaming
    let p20 = &report.virtual_geometry_and_streaming;
    assert_eq!(p20.status, PillarStatus::Passed);
    assert!(p20.passed);
    assert!(p20.dag_cluster_count > 1);
    assert!(p20.dag_level_count >= 2);
    assert!(p20.max_selected_sse_px <= 1.0 + 1.0e-5);
    assert!(p20.skinned_envelopes_sound);
    assert_eq!(p20.far_field_kv_cache_bytes, 0);
    assert_eq!(p20.cluster_page_bytes, 65_536);
    assert!(p20.pool_conservation_ok);
    assert_eq!(p20.backend_count, 5);
    assert!(p20.aniso_16x_border_valid);
    assert_eq!(p20.decoded_feedback_pages, 3);
    assert_eq!(p20.desktop_upload_cap_bytes, 4 * 1024 * 1024);
    assert!(p20.desktop_uploaded_bytes <= p20.desktop_upload_cap_bytes);
    assert_eq!(p20.mobile_webgpu_upload_cap_bytes, 1536 * 1024);
    assert!(p20.mobile_webgpu_uploaded_bytes <= p20.mobile_webgpu_upload_cap_bytes);
    assert_eq!(p20.archive_verified_pages, 1);
    assert!(p20.eviction_safety_verified);
    assert!(p20.fv_hooks_all_passed);
    assert!(p20.vgeom_deterministic);
    assert!(p20.streaming_deterministic);

    // Pillar 21: Solari 0.20 lighting & PSR policy
    let p21 = &report.solari_020_lighting;
    assert_eq!(p21.status, PillarStatus::Passed);
    assert!(p21.passed);
    assert!(p21.upstream_bevy_light_reused);
    assert_eq!(p21.desktop_default_policy, "off_with_dlss_rr_45");
    assert_eq!(p21.desktop_many_light_policy, "unified_opt_in");
    assert_eq!(p21.webgpu_policy, "disabled_mobile_webgpu");
    assert!(p21.spatial_radius_halving_banned);
    assert!(p21.dielectric_specular_boost_verified);
    assert!(p21.dual_tlas_swapped_cleanly);
    assert!(p21.dual_tlas_zero_leak);
    assert!(p21.dual_tlas_conservation_ok);
    assert_eq!(p21.dual_tlas_hook_count, 3);
    assert!(p21.hosiery_psr_rule_count > 0);
    assert_eq!(p21.psr_rule_count, 3 + p21.hosiery_psr_rule_count);
    assert_eq!(p21.arena_cdfs_verified, 4);
    assert!(p21.vrpt_exact_conservation_ok);
    assert_eq!(p21.vrpt_total_allocated_rays, 1_024);
    assert!(p21.vrpt_hero_to_smooth_ratio > 1.0);
    assert!(p21.showcase_deterministic);

    // Pillar 22: Formal ECS verifier & GPU-resident sub-ECS swarms
    let p22 = &report.formal_ecs_and_gpu_swarms;
    assert_eq!(p22.status, PillarStatus::Passed);
    assert!(p22.passed);
    assert!(p22.ecs_all_production_audits_sound);
    assert!(p22.ecs_residual_detector_verified);
    assert_eq!(p22.ecs_render_graph_systems, 6);
    assert_eq!(p22.ecs_live_client_loop_systems, 10);
    assert_eq!(p22.ecs_remaining_dirty_markers, 0);
    assert!(p22.ecs_deterministic);
    assert_eq!(p22.swarm_soak_frames, 120);
    assert!(p22.swarm_peak_tokens >= 1_024);
    assert!(p22.swarm_peak_vfx_particles >= 2_048);
    assert_eq!(p22.swarm_compaction_cycles, 120);
    assert_eq!(p22.swarm_sync_barrier_count, 12);
    assert!(p22.swarm_cpu_overhead_under_5pct);
    assert_eq!(p22.swarm_frame_stat_record_bytes, 48);
    assert_eq!(p22.swarm_bulk_readback_calls, 1);
    assert!(p22.swarm_arena_conservation_ok);
    assert_eq!(p22.swarm_arena_leaked_bytes, 0);
    assert!(p22.swarm_deterministic);

    // Pillar 23: Full rules parity, playable arena slice & complete HSR story campaign
    let p23 = &report.full_rules_playable_and_campaign;
    assert_eq!(p23.status, PillarStatus::Passed);
    assert!(p23.passed);
    assert!(p23.rules_layers_and_replacements_passed);
    assert!(p23.rules_subgames_passed);
    assert_eq!(p23.rules_fixtures_total, 112);
    assert_eq!(p23.rules_fixtures_passed, 112);
    assert!(p23.rules_deterministic);
    assert!(p23.slice_tutorial_complete);
    assert!(p23.slice_all_client_modes_verified);
    assert!(p23.slice_rematch_reset_distinct);
    assert_eq!(p23.slice_seeded_tokens, 1_000);
    assert!(p23.slice_wcag_profiles_passed);
    assert!(p23.slice_cpu_overhead_under_5pct);
    assert_eq!(p23.slice_frame_stat_record_bytes, 48);
    assert_eq!(p23.slice_arena_leaked_bytes, 0);
    assert!(p23.slice_schedules_conflict_free);
    assert!(p23.slice_hazard_detector_verified);
    assert!(p23.slice_deterministic);
    assert_eq!(p23.campaign_main_books, 7);
    assert_eq!(p23.campaign_novellas, 16);
    assert_eq!(p23.campaign_main_acts, 35);
    assert_eq!(p23.campaign_novella_acts, 16);
    assert_eq!(p23.campaign_total_acts, 51);
    assert_eq!(p23.campaign_total_cards, 416);
    assert_eq!(p23.campaign_acts_completed, 51);
    assert!(p23.campaign_spoiler_firewall_passed);
    assert_eq!(p23.campaign_spoiler_firewall_violations, 0);
    assert!(p23.campaign_commercial_gate_passed);
    assert!(p23.campaign_unbacked_clone_blocked_fail_closed);
    let p24 = &report.playable_shell_and_exact_dag;
    assert_eq!(p24.status, PillarStatus::Passed);
    assert!(p24.passed);
    assert!(p24.shell_save_corruption_recovered);
    assert!(p24.shell_keyboard_parity_ok);
    assert!(p24.shell_instant_skip_zero_ms);
    assert_eq!(p24.shell_launched_mode_count, 6);
    assert_eq!(p24.exact_dag_amount_3_max, Some(8));
    assert_eq!(p24.exact_dag_amount_3_min, Some(7));
    assert!(p24.formal_kani_harness_count >= 15);
    assert_eq!(p24.loom_model_count, 12);
    assert_eq!(p24.loom_async_future_count, 7);
    assert!(p23.campaign_all_boss_skip_modes_zero_ms);
    assert!(p23.campaign_theater_baseline_ok);
    assert!(p23.campaign_all_boss_phase_two_music_wired);
    assert!(p23.campaign_deterministic);

    // Pillar 24: Playable shell, exact CR 616 replacement DAG & G35 formal expansion
    let p24 = &report.playable_shell_and_exact_dag;
    assert_eq!(p24.status, PillarStatus::Passed);
    assert!(p24.passed);
    assert_eq!(p24.shell_save_schema_version, 1);
    assert!(p24.shell_save_corruption_recovered);
    assert!(p24.shell_oversized_payload_rejected);
    assert!(p24.shell_schema_mismatch_rejected);
    assert!(p24.shell_keyboard_parity_ok);
    assert!(p24.shell_instant_skip_zero_ms);
    assert!(p24.shell_desktop_budget_ok);
    assert!(p24.shell_mobile_webgpu_budget_ok);
    assert_eq!(p24.shell_launched_mode_count, 6);
    assert!(p24.shell_meta_save_verified);
    assert!(p24.shell_theater_spoiler_block_verified);
    assert!(p24.shell_deterministic);
    assert_eq!(p24.exact_dag_amount_3_max, Some(8));
    assert_eq!(p24.exact_dag_amount_3_min, Some(7));
    assert_eq!(p24.exact_dag_amount_1_max, Some(4));
    assert_eq!(p24.exact_dag_amount_1_min, Some(3));
    assert!(p24.exact_dag_deterministic);
    assert!(p24.formal_kani_harness_count >= 15);
    assert_eq!(p24.loom_model_count, 12);
    assert_eq!(p24.loom_async_future_count, 7);

    // Pillar 25: Interactive playable build, live window bridge & 6-scene GPU offscreen compute
    let p25 = &report.interactive_playable_and_gpu_compute;
    assert_eq!(p25.status, PillarStatus::Passed);
    assert!(p25.passed);
    assert_eq!(p25.duel_modes_exercised, 6);
    assert!(p25.duel_guidance_toggle_verified);
    assert!(p25.duel_all_replays_deterministic);
    assert!(p25.duel_all_saves_verified);
    assert_eq!(p25.duel_adapter_modes_verified, 6);
    assert_eq!(p25.bridge_frames_executed, 6);
    assert_eq!(p25.bridge_exercised_device_count, 5);
    assert_eq!(p25.bridge_max_skip_latency_ms, 0);
    assert!(p25.bridge_keyboard_parity_ok);
    assert!(p25.bridge_tabletop_plugin_mounted);
    assert!(p25.bridge_renderer_plugin_mounted);
    assert!(p25.bridge_deterministic);
    assert_eq!(p25.gpu_total_scene_count, 6);
    assert_eq!(p25.gpu_scene5_entity_count, 1_024);
    assert_eq!(p25.gpu_scene5_frame_stat_bytes, 48);
    assert!(p25.gpu_scene5_passed);
    assert!(p25.gpu_scene6_passed);
    assert_eq!(p25.gpu_total_arena_live_bytes_after_free, 0);

    // Pillar 26: Live multiplayer transport, offline audio playback bridge & Formal Proof Ratchet III
    let p26 = &report.live_multiplayer_audio_and_fv_r3;
    assert_eq!(p26.status, PillarStatus::Passed);
    assert!(p26.passed);
    assert_eq!(p26.net_commander_players, 4);
    assert!(p26.net_commander_converged_zero_leaks);
    assert!(p26.net_pvpve_zero_hidden_info_leaks);
    assert!(p26.net_pvpve_economy_conserved);
    assert!(p26.net_reconnect_exact_digest_parity);
    assert!(p26.net_chaos_all_converged);
    assert!(p26.net_deterministic);
    assert_eq!(p26.audio_wav_byte_count, 288_044);
    assert_eq!(p26.audio_wav_sample_rate_hz, 24_000);
    assert_eq!(p26.audio_wav_channels, 2);
    assert_eq!(p26.audio_wav_bits_per_sample, 16);
    assert_eq!(p26.audio_fallback_count, 3);
    assert_eq!(p26.audio_clipped_samples, 0);
    assert_eq!(p26.audio_nan_or_inf_samples, 0);
    assert!(p26.audio_all_invariants_passed);
    assert!(p26.audio_deterministic);
    assert_eq!(p26.fv3_formal_kani_harness_count, 19);
    assert_eq!(p26.fv3_workspace_kani_harness_count, 26);
    assert_eq!(p26.fv3_verus_proof_fn_count, 44);
    assert_eq!(p26.fv3_verus_vc_count, 72);
    assert_eq!(p26.fv3_lean_theorem_count, 67);

    // Pillar 27: 28,000-card catalog scale audit, 4-platform release packager & desktop/Wasm runner
    let p27 = &report.catalog_28k_packaging_and_runner;
    assert_eq!(p27.status, PillarStatus::Passed);
    assert!(p27.passed);
    assert_eq!(p27.catalog_total_cards_audited, 28_000);
    assert_eq!(p27.catalog_layouts_covered, 23);
    assert_eq!(p27.catalog_families_covered, 12);
    assert!(p27.catalog_clean_parse_bps >= 8335);
    assert!(p27.catalog_synthesized_bps >= 8663);
    assert!(p27.catalog_ratchet_passed);
    assert!(p27.catalog_deterministic);
    assert_eq!(p27.packager_platform_count, 4);
    assert!(p27.packager_sbom_component_count > 0);
    assert!(p27.packager_sbom_compliant);
    assert!(p27.packager_nist_sha256_vectors_ok);
    assert_eq!(p27.packager_wasm_mount_path, "/elysianfields");
    assert!(p27.packager_deterministic);
    assert_eq!(p27.runner_profiles_exercised, 5);
    assert!(p27.runner_invalid_flag_rejected);
    assert!(p27.runner_unsafe_subpath_rejected);
    assert!(p27.runner_oversized_resolution_rejected);
    assert!(p27.runner_excessive_frame_budget_rejected);
    assert!(p27.runner_nonzero_skip_rejected);
    assert!(p27.runner_deterministic);

    // Pillar 28: Live AI director, 8-player Booster Draft / 6-pack Sealed Pool & ranked season ops
    let p28 = &report.live_ai_draft_and_ranked_ops;
    assert_eq!(p28.status, PillarStatus::Passed);
    assert!(p28.passed);
    assert_eq!(p28.ai_tiers_evaluated, 5);
    assert!(p28.ai_budgets_respected);
    assert!(p28.ai_total_nodes_expanded > 0);
    assert!(p28.ai_interactive_actions_applied > 0);
    assert_eq!(p28.ai_playtest_pods_played, 4);
    assert!(p28.ai_deterministic);
    assert_eq!(p28.draft_total_pod_cards, 360);
    assert_eq!(p28.draft_seat_count, 8);
    assert_eq!(p28.draft_unique_uid_count, 360);
    assert_eq!(p28.draft_duplicate_uid_count, 0);
    assert!(p28.draft_all_seats_legal);
    assert_eq!(p28.sealed_pack_count, 6);
    assert_eq!(p28.sealed_pool_size, 90);
    assert!(p28.sealed_deck_size >= 40);
    assert!(p28.sealed_deck_legal);
    assert_eq!(p28.hsr_planar_draft_cards, 360);
    assert!(p28.hsr_planar_all_legal);
    assert!(p28.draft_deterministic);
    assert!(p28.ranked_matches_1v1_simulated > 0);
    assert_eq!(p28.ranked_commander_zero_sum_total, 0);
    assert!(p28.ranked_promotion_shield_verified);
    assert!(p28.ranked_reward_shards_first_claim > 0);
    assert_eq!(p28.ranked_reward_shards_duplicate_claim, 0);
    assert_eq!(p28.ranked_queue_matches_formed, 1);
    assert!(p28.ranked_telemetry_healthy);
    assert!(p28.ranked_deterministic);

    // Pillar 29: RTX 4090 / CPU fallback cloth & hair compute, Asset Studio CLI bridge & FV4
    let p29 = &report.gpu_cloth_hair_studio_and_fv4;
    assert_eq!(p29.status, PillarStatus::Passed);
    assert!(p29.passed);
    assert_eq!(p29.gpu_shader_count, 2);
    assert!(p29.gpu_shaders_all_valid);
    assert!(p29.gpu_scene7_passed);
    assert_eq!(p29.gpu_scene7_vertices, 256);
    assert_eq!(p29.gpu_scene7_frames, 30);
    assert!(p29.gpu_scene8_passed);
    assert_eq!(p29.gpu_scene8_total_nodes, 256);
    assert_eq!(p29.gpu_scene8_frames, 30);
    assert_eq!(p29.gpu_total_non_finite_count, 0);
    assert_eq!(p29.gpu_total_leaked_bytes, 0);
    assert!(p29.gpu_deterministic);
    assert_eq!(p29.studio_subcommand_count, 7);
    assert_eq!(p29.studio_bridged_crate_count, 7);
    assert!(p29.studio_scene_valid);
    assert!(p29.studio_rig_valid);
    assert!(p29.studio_cards_checked > 0);
    assert!(p29.studio_baked_artifact_count > 0);
    assert!(p29.studio_vfx_all_skip_non_blocking);
    assert!(p29.studio_commercial_unbacked_blocked);
    assert!(p29.studio_commercial_resolved_passed);
    assert_eq!(p29.studio_workflow_stages_completed, 6);
    assert!(p29.studio_workflow_verified_pass);
    assert!(p29.studio_deterministic);
    assert!(p29.fv4_formal_kani_harness_count >= 23);
    assert!(p29.fv4_ratchet_kani_harnesses >= 30);
    assert!(p29.fv4_ratchet_verus_proof_fns >= 54);
    assert!(p29.fv4_ratchet_lean_theorems >= 84);
    assert!(p29.fv4_all_models_verified);

    // Pillar 30: Full-card Commander corpus, deck harvester & XMage/log differential oracles
    let p30 = &report.full_card_commander_corpus_and_oracles;
    assert_eq!(p30.status, PillarStatus::Passed);
    assert!(p30.passed);
    assert_eq!(p30.harvester_decks_harvested, 4);
    assert_eq!(p30.harvester_sources_covered, 4);
    assert!(p30.harvester_spellbook_variants_loaded > 0);
    assert!(p30.harvester_total_combos_linked > 0);
    assert_eq!(p30.harvester_total_cards_bridged, 400);
    assert!(!p30.harvester_report_provenance_sha.is_empty());
    assert!(p30.harvester_deterministic);
    assert_eq!(p30.oracle_fixtures_parsed, 6);
    assert!(p30.oracle_total_events > 0);
    assert_eq!(p30.oracle_xmage_scenarios_transpiled, 2);
    assert!(p30.oracle_cross_log_parity_passed);
    assert!(p30.oracle_divergence_detection_verified);
    assert_ne!(p30.oracle_report_digest, 0);
    assert!(p30.oracle_deterministic);
    assert!(p30.corpus_total_catalog_cards >= 28_000);
    assert_eq!(
        p30.corpus_total_unique_cards_covered,
        p30.corpus_total_catalog_cards
    );
    assert_eq!(p30.corpus_unique_coverage_bps, 10_000);
    assert!(p30.corpus_pods_generated > 0);
    assert_eq!(p30.corpus_singleton_violations, 0);
    assert_eq!(p30.corpus_color_identity_violations, 0);
    assert_eq!(p30.corpus_deck_size_violations, 0);
    assert_eq!(p30.corpus_pod_seat_violations, 0);
    assert_eq!(p30.corpus_uncovered_outliers, 0);
    assert!(p30.corpus_layouts_covered >= 23);
    assert!(p30.corpus_families_covered >= 12);
    assert_eq!(
        p30.corpus_pairwise_pairs_covered,
        p30.corpus_pairwise_pairs_total
    );
    assert!(p30.corpus_pairwise_pairs_total >= 364);
    assert_eq!(p30.corpus_pairwise_coverage_bps, 10_000);
    assert!(p30.corpus_ratchet_passed);
    assert!(p30.corpus_deterministic);

    // Pillar 31: Authoritative 4-6p Commander pod server, 3D spatial audio director & replay theater format
    let p31 = &report.multiplayer_pod_spatial_audio_and_replay;
    assert_eq!(p31.status, PillarStatus::Passed);
    assert!(p31.passed);
    assert_eq!(p31.pod_count, 2);
    assert!(p31.pod_4p_framed_packets > 0);
    assert!(p31.pod_4p_framed_bytes > 0);
    assert!(p31.pod_catchup_verified);
    assert!(p31.pod_grace_expiry_verified);
    assert!(p31.pod_malformed_token_rejected);
    assert!(p31.pod_auto_pass_verified);
    assert!(p31.pod_elimination_verified);
    assert!(p31.pod_pause_verified);
    assert!(p31.pod_zero_hidden_info_leaks);
    assert!(p31.pod_spectator_redaction_verified);
    assert!(p31.pod_politics_and_duel_bridged);
    assert_ne!(p31.pod_directory_audit_digest, 0);
    assert!(p31.pod_deterministic);
    assert!(p31.audio_all_invariants_passed);
    assert!(p31.audio_invariant_check_count >= 7);
    assert_eq!(p31.audio_fallback_count, 3);
    assert_eq!(p31.audio_stereo_wav_sample_rate_hz, 24_000);
    assert!(p31.audio_stereo_wav_byte_count > 0);
    assert_eq!(p31.audio_stereo_clipped_samples, 0);
    assert_eq!(p31.audio_surround_clipped_samples, 0);
    assert_eq!(p31.audio_nan_or_inf_samples, 0);
    assert_ne!(p31.audio_spatial_digest, 0);
    assert!(p31.audio_deterministic);
    assert!(p31.replay_round_trip_verified);
    assert!(p31.replay_corruption_rejected);
    assert!(p31.replay_forward_schema_rejected);
    assert!(p31.replay_backward_schema_rejected);
    assert!(p31.replay_seek_parity_verified);
    assert!(p31.replay_spectator_redaction_verified);
    assert!(p31.replay_seat_redaction_verified);
    assert!(p31.replay_judge_audit_verified);
    assert_eq!(p31.replay_broadcast_frames_bridged, 2);
    assert_eq!(p31.replay_playback_skip_ms, 0);
    assert!(p31.replay_playback_turbo_ms < p31.replay_playback_normal_ms);
    assert_ne!(p31.replay_deterministic_digest, 0);
    assert!(p31.replay_deterministic);

    // Pillar 32: RTX 4090 / CPU fallback Scenes 9 & 10, upscaler/framegen bridge & VRM summon rig bridge
    let p32 = &report.pathtrace_tabletop_upscaler_and_vrm_summons;
    assert_eq!(p32.status, PillarStatus::Passed);
    assert!(p32.passed);
    assert!(p32.scene9_passed);
    assert!(p32.scene9_solari_foil_psr_routed);
    assert!(p32.scene10_passed);
    assert!(p32.scene10_solari_hosiery_psr_routed);
    assert!(p32.scene10_spec_masked_out_pixel_count > 0);
    assert_eq!(p32.pathtrace_total_nan_pixels, 0);
    assert_eq!(p32.pathtrace_total_leaked_bytes, 0);
    assert_ne!(p32.pathtrace_report_digest, 0);
    assert!(p32.pathtrace_deterministic);
    assert!(p32.upscaler_all_budgets_ok);
    assert_eq!(p32.upscaler_capability_matrix_count, 7);
    assert!(p32.upscaler_mobile_fallback_applied);
    assert!(p32.upscaler_webgpu_fallback_applied);
    assert!(p32.upscaler_desktop_jitter_phases > 0);
    assert!(!p32.upscaler_dlss_rr_restir_enabled);
    assert_eq!(p32.upscaler_neural_dvsm_kv_cache_bytes, 0);
    assert_ne!(p32.upscaler_report_digest, 0);
    assert!(p32.upscaler_deterministic);
    assert!(p32.vrm_all_invariants_passed);
    assert_eq!(p32.vrm_binding_count, 2);
    assert!(p32.vrm_spring_chain_count > 0);
    assert!(p32.vrm_spring_node_count > 0);
    assert!(p32.vrm_collider_capsule_count > 0);
    assert!(p32.vrm_hair_sim_all_finite);
    assert_eq!(p32.vrm_hosiery_preset_count, 7);
    assert_eq!(p32.vrm_card_foil_finish_count, 4);
    assert!(p32.vrm_choreography_plan_count > 0);
    assert!(p32.vrm_total_emitted_events > 0);
    assert!(p32.vrm_all_skip_modes_zero_ms);
    assert_ne!(p32.vrm_digest, 0);
    assert!(p32.vrm_deterministic);
    assert_ne!(p32.pillar_digest, 0);

    // Pillar 33: Oracle rule compiler, 1,000-pod Commander chaos sim & Formal Proof Ratchet V
    let p33 = &report.oracle_compiler_chaos_sim_and_fv5;
    assert_eq!(p33.status, PillarStatus::Passed);
    assert!(p33.passed);
    assert!(p33.oracle_total_cards > 0);
    assert!(p33.oracle_total_clauses > 0);
    assert!(p33.oracle_clause_compiled_bps >= 8_000);
    assert!(p33.oracle_showcase_clean_count > 0);
    assert!(!p33.oracle_digest_hex.is_empty());
    assert!(p33.oracle_deterministic);
    assert_eq!(p33.chaos_total_pods, 1_000);
    assert_eq!(p33.chaos_total_violations, 0);
    assert!(p33.chaos_all_bridges_ok);
    assert_ne!(p33.chaos_report_digest, 0);
    assert!(p33.chaos_deterministic);
    assert!(p33.fv5_all_models_verified);
    assert!(p33.fv5_formal_kani_harness_count >= 27);
    assert!(p33.fv5_ratchet_kani_harnesses >= 34);
    assert!(p33.fv5_ratchet_verus_proof_fns >= 66);
    assert!(p33.fv5_ratchet_lean_theorems >= 105);
    assert!(p33.fv5_deterministic);
    assert_ne!(p33.pillar_digest, 0);

    // Pillar 34: Tabletop HUD UX, tutorial campaign coach & 5-source offline corpus bridge
    let p34 = &report.tabletop_hud_coach_and_corpus_bridge;
    assert_eq!(p34.status, PillarStatus::Passed);
    assert!(p34.passed);
    assert_eq!(p34.hud_token_count_tested, 1_024);
    assert_eq!(p34.hud_grouping_stack_count, 1);
    assert_eq!(p34.hud_grouping_sub_bucket_count, 4);
    assert!(p34.hud_all_member_ids_preserved);
    assert_eq!(p34.hud_autotap_life_cost, 0);
    assert!(p34.hud_autotap_utility_preserved);
    assert!(p34.hud_autotap_override_and_undo_verified);
    assert!(p34.hud_stack_top_resolves_first);
    assert!(p34.hud_priority_holder_marked);
    assert!(p34.hud_telemetry_budget_ok);
    assert_ne!(p34.hud_digest, 0);
    assert!(p34.hud_deterministic);
    assert_eq!(p34.coach_lessons_completed, 5);
    assert_eq!(p34.coach_total_steps_completed, 20);
    assert!(p34.coach_overall_mastery_pct >= 90);
    assert!(p34.coach_hint_escalation_verified);
    assert!(p34.coach_undo_parity_verified);
    assert!(p34.coach_save_profile_verified);
    assert_ne!(p34.coach_report_digest, 0);
    assert!(p34.coach_deterministic);
    assert_eq!(p34.corpus_sources_present, 5);
    assert_eq!(p34.corpus_passed_checks, p34.corpus_total_checks);
    assert!(p34.corpus_all_five_sources_verified);
    assert!(p34.corpus_tamper_and_network_rejected);
    assert!(p34.corpus_regression_rejected);
    assert!(p34.corpus_diff_monotonic_passed);
    assert!(!p34.corpus_bundle_sha256.is_empty());
    assert!(p34.corpus_deterministic);
    assert_ne!(p34.pillar_digest, 0);

    // Pillar 35: Dual-format HSR-MD Stage3D compiler, audiobook cast export & Inscryption genre bridge
    let p35 = &report.hsrmd_stage3d_audiobook_and_genre_bridge;
    assert_eq!(p35.status, PillarStatus::Passed);
    assert!(p35.passed);
    assert_eq!(p35.hsrmd_act_id, "book-01-act-05");
    assert_eq!(p35.hsrmd_campaign_total_acts, 51);
    assert_eq!(p35.hsrmd_direction_cues_parsed, 5);
    assert!(p35.hsrmd_omnivoice_tags_extracted >= 5);
    assert_eq!(p35.hsrmd_boss_phase_transitions, 1);
    assert_eq!(p35.hsrmd_skip_blocking_ms, 0);
    assert!(p35.hsrmd_spoiler_firewall_passed);
    assert!(p35.hsrmd_early_leak_blocked_fail_closed);
    assert!(p35.hsrmd_commercial_gate_passed);
    assert_ne!(p35.hsrmd_normal_digest, 0);
    assert!(p35.hsrmd_deterministic);
    assert_eq!(
        p35.audio_narrator_voice_id,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert!(p35.audio_commercial_gate_passed);
    assert!(p35.audio_commercial_blocked_probe_passed);
    assert_eq!(p35.audio_commercial_fallback_count, 3);
    assert_eq!(p35.audio_non_commercial_cloned_count, 3);
    assert!(p35.audio_pronunciation_lexicon_passed);
    assert!(p35.audio_sha256_nist_vectors_passed);
    assert!(!p35.audio_manifest_sha256_commercial.is_empty());
    assert!(p35.audio_deterministic);
    assert_eq!(p35.genre_total_nodes, 6);
    assert_eq!(p35.genre_live_nodes, 5);
    assert_eq!(p35.genre_legal_transition_edges, 16);
    assert_eq!(p35.genre_blocked_transition_edges, 20);
    assert!(p35.genre_zero_ms_skip_verified);
    assert!(p35.genre_context_preserved_verified);
    assert!(p35.genre_rollback_verified);
    assert!(p35.genre_snapshot_restore_verified);
    assert!(p35.genre_dormant_clinic_isolated);
    assert!(p35.genre_roguelike_boss_defeated);
    assert!(p35.genre_pvpve_economy_conserved);
    assert_ne!(p35.genre_report_digest, 0);
    assert!(p35.genre_deterministic);
    assert_ne!(p35.pillar_digest, 0);

    // Pillar 36: Holographic summon director, Scene 11 GPU render & dynamic board clarity governor
    let p36 = &report.holo_summon_scene11_and_board_clarity;
    assert_eq!(p36.status, PillarStatus::Passed);
    assert!(p36.passed);
    assert_eq!(p36.director_total_entries, 15);
    assert_eq!(p36.director_tier_count, 5);
    assert_eq!(p36.director_pace_mode_count, 3);
    assert!(p36.director_total_keyframes > 0);
    assert!(p36.director_all_skip_modes_zero_ms);
    assert!(p36.director_all_safe_zones_clear);
    assert!(p36.director_all_budgets_within_cap);
    assert!(p36.director_all_final_board_digests_match);
    assert!(p36.director_boss_phase2_verified);
    assert!(p36.director_aeon_epiphany_verified);
    assert!(p36.director_rejected_clipping_verified);
    assert_ne!(p36.director_suite_digest, 0);
    assert!(p36.director_deterministic);
    assert!(p36.gpu_scene11_passed);
    assert_eq!(p36.gpu_total_nan_pixels, 0);
    assert_eq!(p36.gpu_total_leaked_bytes, 0);
    assert!(p36.gpu_scene11_holo_silhouette_pixel_count > 0);
    assert!(p36.gpu_scene11_hosiery_spec_active_pixel_count > 0);
    assert!(p36.gpu_scene11_hosiery_spec_masked_pixel_count > 0);
    assert!(p36.gpu_scene11_foil_card_pixel_count > 0);
    assert_ne!(p36.gpu_report_digest, 0);
    assert!(p36.gpu_deterministic);
    assert!(p36.clarity_swarm_token_count >= 1_024);
    assert!(p36.clarity_hitboxes_ok);
    assert_eq!(p36.clarity_color_vision_profiles_audited, 5);
    assert!(p36.clarity_contrast_halos_ok);
    assert!(p36.clarity_arrows_visible_count <= p36.clarity_arrows_budget_cap);
    assert!(p36.clarity_arrows_ok);
    assert!(p36.clarity_occlusion_ok);
    assert!(p36.clarity_storm_animated_duration_ms <= 600);
    assert_eq!(p36.clarity_storm_skip_duration_ms, 0);
    assert!(p36.clarity_storm_parity_ok);
    assert!(p36.clarity_upstream_gpu_swarm_peak_tokens >= 1_024);
    assert_eq!(p36.clarity_upstream_gpu_swarm_leaked_bytes, 0);
    assert_ne!(p36.clarity_digest, 0);
    assert!(p36.clarity_deterministic);
    assert_ne!(p36.pillar_digest, 0);

    // Full serde_json round-trip
    let encoded = serde_json::to_string(&report).expect("report should serialize to JSON");
    let decoded: VerticalSliceReport =
        serde_json::from_str(&encoded).expect("report should deserialize back from JSON");
    assert_eq!(decoded, report);
}

#[test]
fn cli_headless_vertical_slice_emits_valid_json_report() {
    let output = Command::new(env!("CARGO_BIN_EXE_ef-game-app"))
        .arg("--headless-vertical-slice")
        .output()
        .expect("ef-game-app binary should execute");

    assert!(
        output.status.success(),
        "expected exit 0, got {:?}; stderr={}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8(output.stdout).expect("stdout must be UTF-8");
    let report: VerticalSliceReport =
        serde_json::from_str(&stdout).expect("stdout must deserialize into VerticalSliceReport");
    assert!(report.all_pillars_passed);
    assert_eq!(report.catalog_card_count, 37);
    assert!(report.roguelike_pvpve.betrayal_stinger_fired);
    assert_eq!(
        report
            .commander_skirmish
            .fog_of_war_redaction
            .leaked_opponent_hand_ids,
        0
    );
    assert_eq!(
        report
            .commander_skirmish
            .fog_of_war_redaction
            .leaked_library_ids,
        0
    );
    assert_eq!(report.dormant_clinic.cartridge_state, "inactive_decoupled");
    assert!(report.universal_mtg_and_penacony.passed);
    assert_eq!(
        report.universal_mtg_and_penacony.total_hsr_card_records,
        356
    );
    assert_eq!(report.universal_mtg_and_penacony.judge_scenarios_passed, 20);
    assert!(report.pathtrace_rig_and_studio.passed);
    assert_eq!(report.pathtrace_rig_and_studio.rig_retarget.bone_count, 19);
    assert_eq!(
        report
            .pathtrace_rig_and_studio
            .rig_retarget
            .exported_cloth_capsule_count,
        8
    );
    assert!(
        report
            .pathtrace_rig_and_studio
            .scene_studio
            .undo_restored_digest
    );
    let p8 = &report.campaign_meta_and_production_ops;
    assert_eq!(p8.status, PillarStatus::Passed);
    assert!(p8.passed);
    assert!(p8.temp_dirs_cleaned);
    assert_eq!(p8.campaign_meta.world_count, 6);
    assert_eq!(p8.campaign_meta.volume_count, 23);
    assert_eq!(p8.campaign_meta.stage3d_act_slot_count, 51);
    assert!(p8.asset_bake.passed);
    assert!(p8.mtg_bulk.ratchet_passed);
    assert_eq!(p8.mtg_bulk.total_cards, 100);
    assert!(p8.lfs_publish.argv_only_git_verified);
    assert!(p8.gpu_golden.passed);
    assert!(p8.gpu_golden.lfs_audit_passed);
    let p9 = &report.beyond_arena_and_interactive_match;
    assert_eq!(p9.status, PillarStatus::Passed);
    assert!(p9.passed);
    assert!(p9.replay_digest_match);
    assert_eq!(p9.parity_axes_total, 6);
    assert_eq!(p9.parity_axes_passed, 6);
    let p10 = &report.bevy_3d_mechanics_lobby_story;
    assert_eq!(p10.status, PillarStatus::Passed);
    assert!(p10.passed);
    assert!(p10.bevy_3d_clarity_converged_150ms);
    assert!(p10.bevy_3d_camera_pan_ok);
    assert_eq!(p10.mechanics_checks_passed, 7);
    assert!(p10.lobby_redaction_verified);
    assert_eq!(p10.story_encounters_completed, 5);
    assert_eq!(p10.story_hsr_catalog_cards, 356);
    let p11 = &report.audio_voice_vfx_choreography;
    assert_eq!(p11.status, PillarStatus::Passed);
    assert!(p11.passed);
    assert!(p11.boss_phase_stinger_emitted);
    assert!(p11.commercial_blocked_fail_closed);
    assert_eq!(p11.voice_canonical_profile_count, 9);
    assert!(p11.voice_timeline_monotonic);
    assert_eq!(p11.vfx_total_entries, 15);
    assert!(p11.vfx_all_skip_modes_non_blocking);
    let p12 = &report.roguelike_pvpve_and_meta_progression;
    assert_eq!(p12.status, PillarStatus::Passed);
    assert!(p12.passed);
    assert!(p12.roguelike_boss_defeated);
    assert!(p12.daily_seed_verified);
    assert_eq!(p12.pvpve_branches_verified, 3);
    assert!(p12.pvpve_economy_conserved_all);
    assert!(p12.meta_save_roundtrip_verified);
    let p13 = &report.card_factory_render_and_extended_qa;
    assert_eq!(p13.status, PillarStatus::Passed);
    assert!(p13.passed);
    assert_eq!(p13.card_factory_covered_families, 12);
    assert!(p13.render_all_budgets_ok);
    assert!(p13.render_desktop_hosiery_active);
    assert_eq!(p13.soak_passed_axes, 11);
    assert_eq!(p13.soak_total_axes, 11);
    assert!(p13.scorecard_ready_for_playtest);
    let p14 = &report.wgpu_bridge_ingest_and_broadcast;
    assert_eq!(p14.status, PillarStatus::Passed);
    assert!(p14.passed);
    assert_eq!(p14.bridge_hosiery_uniform_bytes, 48);
    assert!(p14.bridge_hosiery_uniform_aligned_16b);
    assert_eq!(p14.ingest_completed_sets, 3);
    assert_eq!(p14.ingest_lfs_unchanged_oids, 2);
    assert!(p14.broadcast_redaction_gate_verified);
    assert!(p14.broadcast_win_prob_balanced);
    let p15 = &report.playable_client_theater_and_playtest;
    assert_eq!(p15.status, PillarStatus::Passed);
    assert!(p15.passed);
    assert_eq!(p15.client_screens_visited, 10);
    assert!(p15.client_pause_resume_verified);
    assert!(p15.client_disconnect_reconnect_verified);
    assert!(p15.theater_all_frames_spoiler_safe);
    assert!(p15.theater_commercial_gate_passed);
    assert_eq!(p15.theater_skip_blocking_ms, 0);
    assert_eq!(p15.playtest_pods_played, 24);
    assert!(p15.playtest_bps_conserved);
    assert_eq!(p15.playtest_hidden_info_leaks, 0);
    assert!(p15.playtest_replay_determinism_ok);
    let p16 = &report.hsr_expansion_sync_and_hud;
    assert_eq!(p16.status, PillarStatus::Passed);
    assert!(p16.passed);
    assert_eq!(p16.expansion_card_count, 60);
    assert_eq!(p16.expansion_combined_unique_count, 416);
    assert!(p16.expansion_spoiler_firewall_clean);
    assert!(p16.sync_zero_opponent_leaks);
    assert!(p16.sync_reconnect_converged);
    assert!(p16.sync_desync_recovered);
    assert_eq!(p16.hud_profiles_checked, 5);
    assert!(p16.hud_all_profiles_wcag_ok);
    assert!(p16.hud_all_profiles_glyphs_unique);
    assert!(p16.hud_lod_budget_ok);
    let p17 = &report.gpu_arena_formal_and_loom;
    assert_eq!(p17.status, PillarStatus::Passed);
    assert!(p17.passed);
    assert_eq!(p17.gpu_platform_count, 3);
    assert_eq!(p17.gpu_soak_frame_count, 300);
    assert!(p17.gpu_soak_zero_leak_verified);
    assert_eq!(p17.formal_passed_count, 10);
    assert_eq!(p17.formal_total_count, 10);
    assert!(p17.loom_model_count >= 10);
    assert!(p17.loom_async_future_count >= 5);
    assert_eq!(p17.loom_unsafe_blocks, 0);
    assert!(p17.loom_all_invariants_passed);
    let p18 = &report.live_renderer_shader_lab_and_offscreen;
    assert_eq!(p18.status, PillarStatus::Passed);
    assert!(p18.passed);
    assert_eq!(p18.shader_total_count, 9);
    assert_eq!(p18.shader_unified_reservoir_bytes, Some(64));
    assert_eq!(p18.renderer_node_count, 6);
    assert_eq!(p18.renderer_measured_frames, 300);
    assert!(p18.renderer_dlss_rr_auto_decorrelation);
    assert_eq!(p18.offscreen_scene_count, 4);
    assert_eq!(p18.offscreen_total_leaked_bytes, 0);
    assert!(p18.offscreen_all_passed);
    let p19 = &report.neural_rendering_frontier;
    assert_eq!(p19.status, PillarStatus::Passed);
    assert!(p19.passed);
    assert_eq!(p19.dvsm_kv_cache_bytes, 0);
    assert_eq!(p19.diffusion_channel_count, 5);
    assert_eq!(p19.diffusion_relight_pass_count, 4);
    assert!(p19.lss_hit_detected);
    assert_eq!(p19.coop_vec_tile_width, 8);
    assert!(p19.reservoir_ok);
    assert!(p19.showcase_deterministic);
    let p20 = &report.virtual_geometry_and_streaming;
    assert_eq!(p20.status, PillarStatus::Passed);
    assert!(p20.passed);
    assert_eq!(p20.cluster_page_bytes, 65_536);
    assert!(p20.pool_conservation_ok);
    assert_eq!(p20.backend_count, 5);
    assert!(p20.eviction_safety_verified);
    assert!(p20.fv_hooks_all_passed);
    assert!(p20.vgeom_deterministic);
    assert!(p20.streaming_deterministic);
    let p21 = &report.solari_020_lighting;
    assert_eq!(p21.status, PillarStatus::Passed);
    assert!(p21.passed);
    assert!(p21.upstream_bevy_light_reused);
    assert_eq!(p21.desktop_default_policy, "off_with_dlss_rr_45");
    assert_eq!(p21.desktop_many_light_policy, "unified_opt_in");
    assert_eq!(p21.webgpu_policy, "disabled_mobile_webgpu");
    assert!(p21.spatial_radius_halving_banned);
    assert!(p21.dielectric_specular_boost_verified);
    assert!(p21.dual_tlas_zero_leak);
    assert_eq!(p21.arena_cdfs_verified, 4);
    assert!(p21.vrpt_exact_conservation_ok);
    assert_eq!(p21.vrpt_total_allocated_rays, 1_024);
    assert!(p21.showcase_deterministic);
    let p22 = &report.formal_ecs_and_gpu_swarms;
    assert_eq!(p22.status, PillarStatus::Passed);
    assert!(p22.passed);
    assert!(p22.ecs_all_production_audits_sound);
    assert!(p22.ecs_residual_detector_verified);
    assert_eq!(p22.ecs_render_graph_systems, 6);
    assert_eq!(p22.ecs_live_client_loop_systems, 10);
    assert_eq!(p22.ecs_remaining_dirty_markers, 0);
    assert_eq!(p22.swarm_soak_frames, 120);
    assert!(p22.swarm_peak_tokens >= 1_024);
    assert!(p22.swarm_peak_vfx_particles >= 2_048);
    assert!(p22.swarm_cpu_overhead_under_5pct);
    assert_eq!(p22.swarm_frame_stat_record_bytes, 48);
    assert!(p22.swarm_arena_conservation_ok);
    assert_eq!(p22.swarm_arena_leaked_bytes, 0);

    let p23 = &report.full_rules_playable_and_campaign;
    assert_eq!(p23.status, PillarStatus::Passed);
    assert!(p23.passed);
    assert!(p23.rules_layers_and_replacements_passed);
    assert!(p23.rules_subgames_passed);
    assert_eq!(p23.rules_fixtures_total, 112);
    assert_eq!(p23.rules_fixtures_passed, 112);
    assert!(p23.slice_tutorial_complete);
    assert_eq!(p23.slice_seeded_tokens, 1_000);
    assert!(p23.slice_wcag_profiles_passed);
    assert!(p23.slice_schedules_conflict_free);
    assert_eq!(p23.slice_arena_leaked_bytes, 0);
    assert_eq!(p23.campaign_main_books, 7);
    assert_eq!(p23.campaign_novellas, 16);
    assert_eq!(p23.campaign_total_acts, 51);
    assert_eq!(p23.campaign_total_cards, 416);
    assert!(p23.campaign_spoiler_firewall_passed);
    assert!(p23.campaign_commercial_gate_passed);
    assert!(p23.campaign_unbacked_clone_blocked_fail_closed);
    let p24 = &report.playable_shell_and_exact_dag;
    assert_eq!(p24.status, PillarStatus::Passed);
    assert!(p24.passed);
    assert!(p24.shell_save_corruption_recovered);
    assert!(p24.shell_keyboard_parity_ok);
    assert!(p24.shell_instant_skip_zero_ms);
    assert_eq!(p24.shell_launched_mode_count, 6);
    assert_eq!(p24.exact_dag_amount_3_max, Some(8));
    assert_eq!(p24.exact_dag_amount_3_min, Some(7));
    assert!(p24.formal_kani_harness_count >= 15);
    assert_eq!(p24.loom_model_count, 12);
    assert_eq!(p24.loom_async_future_count, 7);
    let p25 = &report.interactive_playable_and_gpu_compute;
    assert_eq!(p25.status, PillarStatus::Passed);
    assert!(p25.passed);
    assert_eq!(p25.duel_modes_exercised, 6);
    assert_eq!(p25.duel_adapter_modes_verified, 6);
    assert_eq!(p25.bridge_frames_executed, 6);
    assert_eq!(p25.bridge_exercised_device_count, 5);
    assert_eq!(p25.bridge_max_skip_latency_ms, 0);
    assert!(p25.bridge_deterministic);
    assert_eq!(p25.gpu_total_scene_count, 6);
    assert!(p25.gpu_scene5_passed);
    assert!(p25.gpu_scene6_passed);
    assert_eq!(p25.gpu_total_arena_live_bytes_after_free, 0);
    let p26 = &report.live_multiplayer_audio_and_fv_r3;
    assert_eq!(p26.status, PillarStatus::Passed);
    assert!(p26.passed);
    assert_eq!(p26.net_commander_players, 4);
    assert!(p26.net_commander_converged_zero_leaks);
    assert!(p26.net_pvpve_zero_hidden_info_leaks);
    assert!(p26.net_pvpve_economy_conserved);
    assert!(p26.net_reconnect_exact_digest_parity);
    assert!(p26.net_chaos_all_converged);
    assert!(p26.net_deterministic);
    assert_eq!(p26.audio_wav_byte_count, 288_044);
    assert_eq!(p26.audio_fallback_count, 3);
    assert!(p26.audio_all_invariants_passed);
    assert!(p26.audio_deterministic);
    assert_eq!(p26.fv3_formal_kani_harness_count, 19);
    assert_eq!(p26.fv3_workspace_kani_harness_count, 26);
    assert_eq!(p26.fv3_verus_proof_fn_count, 44);
    assert_eq!(p26.fv3_verus_vc_count, 72);
    assert_eq!(p26.fv3_lean_theorem_count, 67);
    let p27 = &report.catalog_28k_packaging_and_runner;
    assert_eq!(p27.status, PillarStatus::Passed);
    assert!(p27.passed);
    assert_eq!(p27.catalog_total_cards_audited, 28_000);
    assert_eq!(p27.catalog_layouts_covered, 23);
    assert_eq!(p27.catalog_families_covered, 12);
    assert!(p27.catalog_ratchet_passed);
    assert!(p27.catalog_deterministic);
    assert_eq!(p27.packager_platform_count, 4);
    assert!(p27.packager_sbom_compliant);
    assert!(p27.packager_nist_sha256_vectors_ok);
    assert_eq!(p27.packager_wasm_mount_path, "/elysianfields");
    assert!(p27.packager_deterministic);
    assert_eq!(p27.runner_profiles_exercised, 5);
    assert!(p27.runner_invalid_flag_rejected);
    assert!(p27.runner_unsafe_subpath_rejected);
    assert!(p27.runner_oversized_resolution_rejected);
    assert!(p27.runner_excessive_frame_budget_rejected);
    assert!(p27.runner_nonzero_skip_rejected);
    assert!(p27.runner_deterministic);
    let p28 = &report.live_ai_draft_and_ranked_ops;
    assert_eq!(p28.status, PillarStatus::Passed);
    assert!(p28.passed);
    assert_eq!(p28.ai_tiers_evaluated, 5);
    assert!(p28.ai_budgets_respected);
    assert!(p28.ai_deterministic);
    assert_eq!(p28.draft_total_pod_cards, 360);
    assert_eq!(p28.draft_duplicate_uid_count, 0);
    assert!(p28.draft_all_seats_legal);
    assert!(p28.sealed_deck_legal);
    assert!(p28.hsr_planar_all_legal);
    assert!(p28.draft_deterministic);
    assert_eq!(p28.ranked_commander_zero_sum_total, 0);
    assert!(p28.ranked_promotion_shield_verified);
    assert_eq!(p28.ranked_reward_shards_duplicate_claim, 0);
    assert!(p28.ranked_telemetry_healthy);
    assert!(p28.ranked_deterministic);
    let p29 = &report.gpu_cloth_hair_studio_and_fv4;
    assert_eq!(p29.status, PillarStatus::Passed);
    assert!(p29.passed);
    assert_eq!(p29.gpu_shader_count, 2);
    assert!(p29.gpu_scene7_passed);
    assert!(p29.gpu_scene8_passed);
    assert_eq!(p29.gpu_total_non_finite_count, 0);
    assert_eq!(p29.gpu_total_leaked_bytes, 0);
    assert!(p29.gpu_deterministic);
    assert_eq!(p29.studio_subcommand_count, 7);
    assert_eq!(p29.studio_bridged_crate_count, 7);
    assert!(p29.studio_workflow_verified_pass);
    assert!(p29.studio_deterministic);
    assert!(p29.fv4_ratchet_kani_harnesses >= 30);
    assert!(p29.fv4_ratchet_verus_proof_fns >= 54);
    assert!(p29.fv4_ratchet_lean_theorems >= 84);
    assert!(p29.fv4_all_models_verified);
    let p30 = &report.full_card_commander_corpus_and_oracles;
    assert_eq!(p30.status, PillarStatus::Passed);
    assert!(p30.passed);
    assert_eq!(p30.harvester_decks_harvested, 4);
    assert_eq!(p30.harvester_sources_covered, 4);
    assert_eq!(p30.harvester_total_cards_bridged, 400);
    assert!(p30.harvester_deterministic);
    assert_eq!(p30.oracle_fixtures_parsed, 6);
    assert_eq!(p30.oracle_xmage_scenarios_transpiled, 2);
    assert!(p30.oracle_cross_log_parity_passed);
    assert!(p30.oracle_divergence_detection_verified);
    assert!(p30.oracle_deterministic);
    assert!(p30.corpus_total_catalog_cards >= 28_000);
    assert_eq!(
        p30.corpus_total_unique_cards_covered,
        p30.corpus_total_catalog_cards
    );
    assert_eq!(p30.corpus_unique_coverage_bps, 10_000);
    assert_eq!(p30.corpus_singleton_violations, 0);
    assert_eq!(p30.corpus_color_identity_violations, 0);
    assert_eq!(p30.corpus_deck_size_violations, 0);
    assert_eq!(p30.corpus_pod_seat_violations, 0);
    assert_eq!(p30.corpus_uncovered_outliers, 0);
    assert!(p30.corpus_layouts_covered >= 23);
    assert!(p30.corpus_families_covered >= 12);
    assert!(p30.corpus_pairwise_pairs_total >= 364);
    assert_eq!(
        p30.corpus_pairwise_pairs_covered,
        p30.corpus_pairwise_pairs_total
    );
    assert_eq!(p30.corpus_pairwise_coverage_bps, 10_000);
    assert!(p30.corpus_ratchet_passed);
    assert!(p30.corpus_deterministic);
    let p31 = &report.multiplayer_pod_spatial_audio_and_replay;
    assert_eq!(p31.status, PillarStatus::Passed);
    assert!(p31.passed);
    assert_eq!(p31.pod_count, 2);
    assert!(p31.pod_zero_hidden_info_leaks);
    assert!(p31.pod_deterministic);
    assert!(p31.audio_all_invariants_passed);
    assert_eq!(p31.audio_fallback_count, 3);
    assert_eq!(p31.audio_stereo_clipped_samples, 0);
    assert_eq!(p31.audio_nan_or_inf_samples, 0);
    assert!(p31.audio_deterministic);
    assert!(p31.replay_seek_parity_verified);
    assert!(p31.replay_spectator_redaction_verified);
    assert_eq!(p31.replay_playback_skip_ms, 0);
    assert!(p31.replay_deterministic);
    let p32 = &report.pathtrace_tabletop_upscaler_and_vrm_summons;
    assert_eq!(p32.status, PillarStatus::Passed);
    assert!(p32.passed);
    assert!(p32.scene9_passed);
    assert!(p32.scene10_passed);
    assert_eq!(p32.pathtrace_total_nan_pixels, 0);
    assert_eq!(p32.pathtrace_total_leaked_bytes, 0);
    assert!(p32.pathtrace_deterministic);
    assert!(p32.upscaler_all_budgets_ok);
    assert_eq!(p32.upscaler_capability_matrix_count, 7);
    assert!(!p32.upscaler_dlss_rr_restir_enabled);
    assert_eq!(p32.upscaler_neural_dvsm_kv_cache_bytes, 0);
    assert!(p32.upscaler_deterministic);
    assert!(p32.vrm_all_invariants_passed);
    assert_eq!(p32.vrm_hosiery_preset_count, 7);
    assert_eq!(p32.vrm_card_foil_finish_count, 4);
    assert!(p32.vrm_all_skip_modes_zero_ms);
    assert!(p32.vrm_deterministic);
    let p33 = &report.oracle_compiler_chaos_sim_and_fv5;
    assert_eq!(p33.status, PillarStatus::Passed);
    assert!(p33.passed);
    assert!(p33.oracle_total_cards > 0);
    assert!(p33.oracle_clause_compiled_bps >= 8_000);
    assert!(p33.oracle_deterministic);
    assert_eq!(p33.chaos_total_pods, 1_000);
    assert_eq!(p33.chaos_total_violations, 0);
    assert!(p33.chaos_all_bridges_ok);
    assert!(p33.chaos_deterministic);
    assert!(p33.fv5_ratchet_kani_harnesses >= 34);
    assert!(p33.fv5_ratchet_verus_proof_fns >= 66);
    assert!(p33.fv5_ratchet_lean_theorems >= 105);
    assert!(p33.fv5_deterministic);
    let p34 = &report.tabletop_hud_coach_and_corpus_bridge;
    assert_eq!(p34.status, PillarStatus::Passed);
    assert!(p34.passed);
    assert_eq!(p34.hud_token_count_tested, 1_024);
    assert!(p34.hud_all_member_ids_preserved);
    assert!(p34.hud_deterministic);
    assert_eq!(p34.coach_lessons_completed, 5);
    assert_eq!(p34.coach_total_steps_completed, 20);
    assert!(p34.coach_overall_mastery_pct >= 90);
    assert!(p34.coach_deterministic);
    assert_eq!(p34.corpus_sources_present, 5);
    assert!(p34.corpus_all_five_sources_verified);
    assert!(p34.corpus_diff_monotonic_passed);
    assert!(p34.corpus_deterministic);
    let p35 = &report.hsrmd_stage3d_audiobook_and_genre_bridge;
    assert_eq!(p35.status, PillarStatus::Passed);
    assert!(p35.passed);
    assert_eq!(p35.hsrmd_skip_blocking_ms, 0);
    assert!(p35.hsrmd_spoiler_firewall_passed);
    assert!(p35.hsrmd_deterministic);
    assert!(p35.audio_commercial_gate_passed);
    assert!(p35.audio_sha256_nist_vectors_passed);
    assert!(p35.audio_deterministic);
    assert_eq!(p35.genre_total_nodes, 6);
    assert!(p35.genre_dormant_clinic_isolated);
    assert!(p35.genre_deterministic);
    let p36 = &report.holo_summon_scene11_and_board_clarity;
    assert_eq!(p36.status, PillarStatus::Passed);
    assert!(p36.passed);
    assert!(p36.director_all_skip_modes_zero_ms);
    assert!(p36.director_deterministic);
    assert!(p36.gpu_scene11_passed);
    assert_eq!(p36.gpu_total_nan_pixels, 0);
    assert_eq!(p36.gpu_total_leaked_bytes, 0);
    assert!(p36.gpu_deterministic);
    assert!(p36.clarity_swarm_token_count >= 1_024);
    assert!(p36.clarity_storm_parity_ok);
    assert_eq!(p36.clarity_storm_skip_duration_ms, 0);
    assert!(p36.clarity_deterministic);
    let p37 = &report.recursive_subgames_layers_and_permutations;
    assert_eq!(p37.status, PillarStatus::Passed);
    assert!(p37.passed);
    assert_eq!(p37.subgame_max_depth_cap, 4);
    assert_eq!(p37.subgame_max_depth_reached, 4);
    assert!(p37.subgame_depth_5_rejected_fail_closed);
    assert!(p37.subgame_all_parent_digests_exact);
    assert!(p37.subgame_all_commander_scopes_isolated);
    assert!(p37.subgame_sideboard_boundary_enforced);
    assert_eq!(p37.subgame_unwound_frame_count, 4);
    assert!(p37.subgame_deterministic);
    assert_eq!(p37.layer_fixtures_run, 15);
    assert!(p37.layer_total_cycles_broken >= 3);
    assert!(p37.layer_all_invariants_passed);
    assert!(p37.layer_deterministic);
    assert_eq!(p37.perm_axes_covered, 12);
    assert_eq!(p37.perm_unordered_t2_pairs_covered, 66);
    assert_eq!(p37.perm_ordered_t2_pairs_covered, 132);
    assert_eq!(p37.perm_politics_submodes_covered, 4);
    assert_eq!(p37.perm_targeted_t3_triples_covered, 24);
    assert_eq!(p37.perm_oracle_engines_verified, 3);
    assert_eq!(p37.perm_unverified_mismatches, 0);
    assert!(p37.perm_corpus_bridge_complete);
    assert!(p37.perm_xmage_cross_log_parity_passed);
    assert!(p37.perm_ratchet_passed);
    assert!(p37.perm_deterministic);
    let p38 = &report.divergent_currency_and_raccoon_betrayal;
    assert_eq!(p38.status, PillarStatus::Passed);
    assert!(p38.passed);
    assert_eq!(p38.divergent_path_count, 12);
    assert!(p38.divergent_equation_catalog_count > 0);
    assert!(p38.divergent_peak_active_equations > 0);
    assert!(p38.divergent_replay_parity_verified);
    assert!(p38.divergent_deterministic);
    assert_ne!(p38.divergent_primary_digest_hex, "0000000000000000");
    assert_eq!(p38.market_seat_count, 4);
    assert_eq!(p38.market_rounds_simulated, 4);
    assert!(p38.market_transactions_recorded > 0);
    assert_eq!(p38.market_interest_tiers_verified, 6);
    assert_eq!(p38.market_shop_levels_verified, 8);
    assert!(p38.market_cascade_merge_verified);
    assert_eq!(p38.market_cascade_merge_events, 4);
    assert!(p38.market_all_bonds_verified);
    assert_eq!(p38.market_auction_lots_settled, 2);
    assert!(p38.market_auction_tie_break_verified);
    assert!(p38.market_ledger_conserved_every_tx);
    assert!(p38.market_zero_floats_guaranteed);
    assert!(p38.market_deterministic);
    assert_ne!(p38.market_report_digest, 0);
    assert_eq!(p38.raccoon_music_cue_count, 3);
    assert!(p38.raccoon_sample_conservation_verified);
    assert_eq!(p38.raccoon_sample_redaction_violations, 0);
    assert_eq!(p38.raccoon_soak_raid_count, 200);
    assert_eq!(
        p38.raccoon_soak_coop_wins
            + p38.raccoon_soak_traitor_heist_wins
            + p38.raccoon_soak_double_losses,
        200
    );
    assert_eq!(p38.raccoon_soak_conservation_violations, 0);
    assert_eq!(p38.raccoon_soak_redaction_violations, 0);
    assert!(p38.raccoon_deterministic);
    assert_ne!(p38.raccoon_fnv1a_digest, 0);
    assert_ne!(p38.pillar_digest, 0);
    let p39 = &report.formal_ratchet_vi_triad_and_release_gate;
    assert_eq!(p39.status, PillarStatus::Passed);
    assert!(p39.passed);
    assert_eq!(p39.fv6_formal_kani_fv6_harness_count, 4);
    assert!(p39.fv6_workspace_kani_harness_count >= 38);
    assert!(p39.fv6_ratchet_kani_harnesses >= 34);
    assert!(p39.fv6_ratchet_verus_proof_fns >= 66);
    assert!(p39.fv6_ratchet_lean_theorems >= 105);
    assert!(p39.fv6_loom_total_model_count >= 15);
    assert!(p39.fv6_loom_total_async_future_count >= 10);
    assert!(p39.fv6_all_models_verified);
    assert!(p39.fv6_deterministic);
    assert!(p39.triad_all_domains_passed);
    assert_eq!(p39.triad_total_regression_deltas, 0);
    assert_eq!(p39.triad_domain_count, 3);
    assert_eq!(p39.triad_render_arena_leaked_bytes, 0);
    assert_eq!(p39.triad_gameplay_total_divergences, 0);
    assert_eq!(p39.triad_gui_total_a11y_violations, 0);
    assert_eq!(p39.triad_gui_max_skip_latency_ms, 0);
    assert!(p39.triad_deterministic);
    assert_ne!(p39.triad_digest, 0);
    assert!(p39.gate_approved);
    assert_eq!(p39.gate_blocker_count, 0);
    assert!(p39.gate_all_domains_passed);
    assert!(p39.gate_digest_verified);
    assert!(p39.gate_pillars >= 39);
    assert!(p39.gate_mcp_tools >= 158);
    assert!(p39.gate_ci_gates >= 137);
    assert!(p39.gate_kani_harnesses >= 38);
    assert!(p39.gate_verus_proof_fns >= 76);
    assert!(p39.gate_lean_theorems >= 123);
    assert!(p39.gate_loom_models >= 15);
    assert_eq!(p39.gate_proof_escapes, 0);
    assert!(p39.gate_corpus_cards_audited >= 28_000);
    assert!(p39.gate_packaging_passed);
    assert!(p39.gate_voice_licensing_passed);
    assert!(p39.gate_deterministic);
    assert!(!p39.gate_signature_fnv1a64_hex.is_empty());
    assert_ne!(p39.pillar_digest, 0);
}

#[test]
fn cli_render_offscreen_emits_valid_json_report() {
    let output = Command::new(env!("CARGO_BIN_EXE_ef-game-app"))
        .arg("--render-offscreen")
        .output()
        .expect("ef-game-app --render-offscreen should execute");

    assert!(
        output.status.success(),
        "expected exit 0, got {:?}; stderr={}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8(output.stdout).expect("stdout must be UTF-8");
    let json: serde_json::Value = serde_json::from_str(&stdout).expect("stdout must be valid JSON");
    assert_eq!(json["all_passed"].as_bool(), Some(true));
    assert_eq!(json["width"].as_u64(), Some(512));
    assert_eq!(json["height"].as_u64(), Some(512));
    assert_eq!(json["results"].as_array().map(Vec::len), Some(4));
    assert_eq!(json["total_scene_count"].as_u64(), Some(6));
    assert_eq!(json["total_arena_live_bytes_after_free"].as_u64(), Some(0));
}

#[test]
fn cli_rejects_unknown_flag() {
    let output = Command::new(env!("CARGO_BIN_EXE_ef-game-app"))
        .arg("--unknown-flag")
        .output()
        .expect("ef-game-app binary should execute");

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unrecognized arguments"));
}
