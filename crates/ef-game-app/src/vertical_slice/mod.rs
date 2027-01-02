use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use accesskit::Role;

use avian3d::prelude::{Collider, RigidBody};
use bevy::a11y::AccessibilityNode;
use bevy::prelude::{Quat, State, Transform, Vec3, With};
use ef_arena_bevy_gui::run_arena_bevy_gui_showcase;
use ef_arena_board_presets::showcase_arena_board_presets;
use ef_arena_deckbuilder_ui::run_arena_deckbuilder_ui_showcase;
use ef_arena_playable_slice::run_playable_arena_slice_showcase;
use ef_arena_table_ux::{
    ArenaTableLayoutFrame, ArrowFilterMode, ArrowKind, Board3dBudget, CameraFocusTarget,
    CastabilityGlow, ClusterSplitRequest, CombatRole, DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
    FullControlMode, HandCardInput, ManaPoolSummary, ModelLodTier, PermanentVisualSnapshot,
    SeatSnapshotInput, SfxCue, StackVisualEntry, StaticAbilityBadge, TACTICAL_GHOST_MAX_OPACITY,
    TableArrow, TacticalClarityMode, build_arrow_set, build_battlefield_layout, build_hand_fan,
    build_phase_strip, build_stack_overlay, cluster_permanents, format_arrow_label, split_cluster,
};
use ef_arena_telemetry_hud::{
    ColorVisionProfile, WCAG_AA_MIN_CONTRAST_X100, WCAG_AAA_MIN_CONTRAST_X100,
    all_shape_glyphs_unique, build_accessible_mana_palette, run_arena_telemetry_hud_showcase,
};
use ef_arena_ux::{ManaSourceSpec, SourcePriority, auto_tap_for_cost};
use ef_asset_baker::{AssetBakeConfig, BakeScope, bake_set_production_assets};
use ef_asset_streaming::{
    DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME, MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME,
    run_asset_streaming_showcase,
};
use ef_audio_director::{
    CANONICAL_NARRATOR_FALLBACK_ID, DEFAULT_DUCK_ATTENUATION_DB, MusicCueEvent,
    step_audio_director_showcase,
};
use ef_audio_playback_bridge::{
    DEFAULT_BITS_PER_SAMPLE, DEFAULT_CHANNELS, DEFAULT_SAMPLE_RATE_HZ,
    run_audio_playback_bridge_showcase,
};
use ef_audiobook_cast_export::run_audiobook_cast_export_showcase;
use ef_bevy_renderer::{
    ActiveUpscalerKind, DecorrelationConfig, EfRenderNodeKind, HardwareExecutionLabel,
    ReconnectionMode, SHOWCASE_MEASURED_FRAMES, SHOWCASE_WARMUP_FRAMES, run_bevy_renderer_showcase,
};
use ef_bevy_table_3d::{
    BudgetTelemetryResource, ClarityTransitionState, CommanderCameraRig,
    DEFAULT_CLARITY_TRANSITION_SECS, PendingTableFrame, RuntimeTimeStep, SwarmClusterTransform,
    TabletopSyncEvent, VfxTriggerQueue, build_headless_tabletop_3d_app,
};
use ef_board_clarity_governor::run_board_clarity_governor_showcase;
use ef_campaign_meta::{
    CANONICAL_ACT_SLOT_COUNT, CANONICAL_VOLUME_COUNT, CampaignState, ParlorCarStation,
    StationAccess, TrailblazerAspect, WorldArc, advance_chapter, build_parlor_car_hub,
    canonical_campaign_chapters, find_station, load_and_verify_campaign_json, save_campaign_json,
    verify_campaign_spoiler_firewall,
};
use ef_card_renderer_core::showcase_card_renderer_core;
use ef_card_search_filter::showcase_card_search_filter;
use ef_cloth_hair_sim::{
    BodyCapsule, HairNode, HairStrand, HairSupportZone, HosieryPreset, SimulationArenaBudget,
};
use ef_commander_ai_playtest::{
    TOTAL_BASIS_POINTS as AI_PLAYTEST_TOTAL_BPS, run_commander_ai_playtest_showcase,
};
use ef_commander_chaos_simulator::run_commander_chaos_sim_showcase;
use ef_commander_deck_harvester::run_deck_harvester_showcase;
use ef_commander_dedicated_server::showcase_dedicated_server;
use ef_commander_full_corpus::run_full_card_commander_corpus_showcase;
use ef_commander_lobby::{RoomPhase, simulate_commander_lobby_session};
use ef_commander_matchmaker::showcase_commander_matchmaker;
use ef_commander_permutation_matrix::run_commander_permutation_matrix_showcase;
use ef_commander_politics_hud::showcase_commander_politics_hud;
use ef_commander_smart_bots::showcase_commander_smart_bots;
use ef_corpus_ingestor_bridge::run_corpus_ingestor_bridge_showcase;
use ef_cosmetics_playmats::showcase_cosmetics_playmats;
use ef_currency_wars::{
    BondBreakpoint, CurrencyBoard, EconomyWallet, EquipmentComponent, OfferState, RoundOutcome,
    ShopOffer, StarRank, UnitPosition, default_unit_pool, evaluate_bonds, synthesize,
};
use ef_currency_wars_market::run_currency_wars_market_showcase;
use ef_deck_collection_manager::showcase_deck_collection_manager;
use ef_deck_upgrade_advisor::showcase_deck_upgrade_advisor;
use ef_decklist_import::showcase_import_report;
use ef_design_workbench::showcase_design_workbench;
use ef_desktop_wasm_runner::{LaunchProfileKind, run_desktop_wasm_runner_showcase};
use ef_diff_triad_harness::run_diff_triad_harness_showcase;
use ef_divergent_roguelike_session::showcase_divergent_roguelike;
use ef_divergent_universe_equations::run_divergent_universe_showcase;
use ef_draft_sealed_engine::{
    DEFAULT_DRAFT_SEATS, DEFAULT_PACK_SIZE, DEFAULT_PACKS_PER_SEAT, DEFAULT_POD_TOTAL_CARDS,
    SEALED_PACK_COUNT, SEALED_POOL_SIZE, run_draft_sealed_showcase,
};
use ef_draft_sealed_gui_ux::showcase_draft_sealed_gui_ux;
use ef_ecs_verifier::run_ecs_verifier_showcase;
use ef_formal_proofs::{
    KANI_FV4_HARNESS_COUNT as FORMAL_KANI_FV4_HARNESS_COUNT,
    KANI_FV5_HARNESS_COUNT as FORMAL_KANI_FV5_HARNESS_COUNT,
    KANI_FV6_HARNESS_COUNT as FORMAL_KANI_FV6_HARNESS_COUNT,
    KANI_HARNESS_COUNT as FORMAL_KANI_HARNESS_COUNT, run_formal_proofs_showcase,
};
use ef_game_shell::{
    ActiveModeSummary, DORMANT_CLINIC_STATUS_NOTE, GameModeState, HsrCatalogResource,
    RulesEngineResource, ShellCommand, ShellErrorLog, ShellRootNode, TutorialDirectorResource,
    build_headless_shell_app,
};
use ef_gpu_arena_verifier::run_gpu_arena_verifier_showcase;
use ef_gpu_cloth_hair_compute::{
    CLOTH_GRID_HEIGHT, CLOTH_GRID_WIDTH, HAIR_NODES_PER_STRAND, HAIR_STRAND_COUNT,
    SCENE7_FRAME_COUNT, SCENE8_FRAME_COUNT, run_gpu_cloth_hair_showcase,
};
use ef_gpu_ecs_swarms::{
    FRAME_STAT_GPU_BYTES, MAX_CPU_OVERHEAD_BPS, SHOWCASE_SOAK_FRAMES, run_gpu_ecs_swarm_showcase,
};
use ef_gpu_golden::{GpuBackendTarget, capture_golden_baseline, verify_against_goldens};
use ef_gpu_holo_summon_render::{SCENE11_DEFAULT_SIZE, run_gpu_holo_summon_showcase};
use ef_gpu_offscreen::{CANONICAL_CAPTURE_SIZE, run_gpu_offscreen_showcase};
use ef_gpu_pathtrace_tabletop::{
    SCENE9_DEFAULT_SIZE, SCENE10_DEFAULT_SIZE, run_gpu_pathtrace_tabletop_showcase,
};
use ef_holo_summon_director::run_holo_summon_director_showcase;
use ef_hsr_planar_expansion::{
    CARDS_PER_EXPANSION_SET, ExpansionSetCode, TOTAL_EXPANSION_CARDS,
    run_hsr_planar_expansion_showcase,
};
use ef_hsr_set_dfc_sagas::showcase_hsr_dfc_sagas;
use ef_hsr_sets::{
    ALL_HSR_RECORDS_SIZE, AMPHOREUS_SET_SIZE, BossPhaseSaga, BossPhaseSpec, ElementalType,
    PENACONY_SET_SIZE, PENACONY_SET2_SIZE, PathIdentity, PlanarSetId, XIANZHOU_LUOFU_SET_SIZE,
    all_hsr_card_records, planar_expansion_stats, simulate_penacony_draft,
};
use ef_hsr_story_campaign_complete::{
    MAIN_BOOK_COUNT, NOVELLA_COUNT, TOTAL_PLANAR_CARDS, TOTAL_STAGE_PLAY_ACTS,
    run_story_campaign_complete_showcase,
};
use ef_hsr_story_mode_campaign::showcase_hsr_story_campaign;
use ef_hsrmd_stage_compiler::run_hsrmd_stage_compiler_showcase;
use ef_inscryption_genre_bridge::run_inscryption_genre_bridge_showcase;
use ef_interactive_duel::{
    DEFAULT_SESSION_SEED, InteractiveSession, PlayMode as DuelPlayMode,
    run_interactive_duel_showcase,
};
use ef_interactive_tutorial_flow::showcase_interactive_tutorial;
use ef_layer_dependency_solver::run_layer_dependency_solver_showcase;
use ef_lfs_publisher::{
    CDN_PACK_SCHEMA_VERSION, CdnPackIndex, PromoteConfig, build_cdn_pack_index,
    build_lfs_upload_plan, diff_pack_indices, promote_dist_to_lfs_stage,
};
use ef_live_ai_director::{DifficultyTier, run_live_ai_director_showcase};
use ef_live_client_loop::{ClientScreen, run_live_client_loop_showcase};
use ef_live_match_spectator_hud::showcase_live_match_spectator_hud;
use ef_live_release_gate::run_live_release_gate_showcase;
use ef_live_window_bridge::{
    BridgeMode, bridge_frame_from_session, run_live_window_bridge_showcase,
};
use ef_loom_concurrency::{
    LOOM_ASYNC_FUTURE_COUNT, LOOM_MODEL_COUNT, LOOM_TOTAL_ASYNC_FUTURE_COUNT,
    LOOM_TOTAL_MODEL_COUNT, run_loom_concurrency_showcase,
};
use ef_match_controller::{
    MatchCommand, MatchController, MatchFormatConfig, MatchPhase, evaluate_arena_parity_matrix,
    replay_transcript,
};
use ef_mechanic_explainer::showcase_mechanic_explainer;
use ef_meta_progression::{RankTier, SAVE_SCHEMA_VERSION_V2, evaluate_meta_progression_showcase};
use ef_mobile_touch_shell::showcase_mobile_touch_shell;
use ef_mtg_bulk::{
    BulkImportConfig, CoverageRatchetBaseline, archetype_100_atomic_json, enforce_ratchet,
    generate_synthetic_scale_corpus, manual_swarm_pct, run_bulk_atomic_campaign,
};
use ef_mtg_card_factory::{
    MechanicBindingKind, check_engine_binding_health, compile_universal_card_batch_showcase,
    prioritize_outliers,
};
use ef_mtg_catalog_scale::{
    CANONICAL_AUDIT_CARD_COUNT, CANONICAL_CHUNK_SIZE, run_28k_catalog_audit_showcase,
};
use ef_mtg_corpus::{fnv1a_64, run_all_judge_scenarios};
use ef_mtg_deckbuilder::{
    CardCatalogSnapshot, CatalogCardEntry, DeckFormat, LandKind, LondonMulliganState, Rarity,
    SideboardSwap, apply_sideboard_swap, export_decklist, parse_decklist, validate_deck_legality,
};
use ef_mtg_full_rules_audit::{MIN_REQUIRED_FIXTURES, run_full_rules_audit_showcase};
use ef_mtg_mechanics::run_mechanics_parity_suite;
use ef_mtg_oracle::{ingest_atomic_cards_json, wild_showcase_catalog};
use ef_mtg_politics::RedactedZoneView;
use ef_mtg_rules::{
    AbilityId, BaseCharacteristics, CardDefId, CardKind, Color, ColorIdentity, CommanderLegality,
    CommanderStatus, EffectModification, FormatRules, GameAction, GameEngine, GameState, Layer,
    ManaCost, ManaSymbol, ObjectId, ObjectMetadata, PlayerId, PlayerStatus, SpellTiming,
    StepOrPhase, SummoningSickness, TapState, TargetRequirement, ZoneKind,
};
use ef_mtg_subgames::{
    DependentEffect, OrderReason, ReplacementChoiceOrder, ReplacementEvent, ReplacementEventKind,
    ReplacementKind, ReplacementPriority, ReplacementRule, SubgameConfig, SubgameError,
    SubgameLossPenalty, SubgameSession, evaluate_with_dependencies, resolve_replacement_chain,
};
use ef_mtg_tutorial::GuidanceLevel;
use ef_multiplayer_pod_server::run_multiplayer_pod_server_showcase;
use ef_net_commander::{
    AuthoritativeServerState, CommanderNetCommand, NetCommandError, PublicTableEntity,
    PublicTableState, SeatPrivateSnapshot, build_headless_net_app,
};
use ef_net_session_sync::run_net_session_sync_showcase;
use ef_net_transport::{
    PROTOCOL_VERSION as NET_TRANSPORT_PROTOCOL_VERSION, run_net_transport_showcase,
};
use ef_neural_render_frontier::{
    BakedFastWeightMlp, COOP_VEC_TILE_WIDTH, CoopVecBrdfInput, CoopVecBrdfMlp,
    DiffusionRelightManifest, DvsmFastWeightConfig, ForwardRelightPreset, GbufferChannelKind,
    MaterialFibreKind, MultiLayerReservoirSplatConfig, ReservoirLayerKind,
    build_lss_from_cloth_hair_budget, build_lss_hosiery_cords, evaluate_dvsm_view,
    intersect_ray_lss, run_neural_frontier_showcase, splat_reservoir_layered,
};
use ef_oracle_rule_compiler::run_oracle_rule_compiler_showcase;
use ef_playable_shell::{LaunchModeId, RenderBudgetTier, run_playable_shell_showcase};
use ef_pvpve_betrayal_engine::{RaidPhase, simulate_pvpve_raccoon_betrayal};
use ef_pvpve_raccoon_mode::showcase_pvpve_raccoon_mode;
use ef_qa_corpus_extended::{
    SoakAxisKind, compute_release_readiness_scorecard, run_extended_qa_soak,
};
use ef_quests_mastery_pass::showcase_quests_mastery_pass;
use ef_raccoon_betrayal_director::run_raccoon_betrayal_director_showcase;
use ef_ranked_season_ops::run_ranked_season_ops_showcase;
use ef_recursive_subgame_engine::run_recursive_subgame_showcase;
use ef_release_packager::{
    Platform as ReleasePlatform, WASM_STATIC_MOUNT_PATH, run_release_packager_showcase,
};
use ef_render_pathtrace::{
    BvhTree, CapabilityLevel, FrameGenSupport, FrameTimingSample, GraphicsApiKind,
    HardwareCapabilities, PathSample, Ray, RenderTier, Reservoir, RngState, RtFeatureFlags,
    TargetProfile, Triangle, Vec3 as PtVec3, VramArenaUsage, audit_frame_budget,
    evaluate_hosiery_ray_bounce, select_render_tier, update_reservoir,
};
use ef_render_viewport_plan::{
    HosieryWeaveKind, PlatformRenderTarget, adapt_hosiery_spec_for_target,
    plan_all_platform_viewports_showcase, validate_hosiery_spec, validate_pass_dag,
};
use ef_replay_theater_format::run_replay_theater_showcase;
use ef_rich_card_text::showcase_rich_card_text;
use ef_rig_anim::{
    HumanoidSkeleton, RetargetConfig, build_stage3d_beat_clip, extract_cloth_collider_capsules,
    retarget_clip,
};
use ef_roguelike_core::{ExpeditionMode, RoguelikeRunState, ThresholdProtocol};
use ef_roguelike_pvpve::{
    BETRAYAL_STINGER_CUE, BetrayalLobbyRule, BetrayalMode, DEFAULT_EXTRACTION_STASH_TARGET,
    PvPvERaidState, RaccoonAction, RedactedAllegianceView, redact_pvpve_for_seat,
};
use ef_roguelike_run_engine::{
    ChallengeAction, DEFAULT_SIMULATION_LAYERS, simulate_roguelike_run, verify_daily_challenge_seed,
};
use ef_scene_studio::{
    AssetFileSnapshot, EfSceneDoc, GizmoAxis, GizmoDragInput, GizmoMode, HotReloadEventKind,
    HotReloadTracker, NodeKind, SceneHistoryStack, SceneNode, SnapMode, SnapSettings, apply_edit,
    compute_gizmo_edit, compute_scene_digest, inspect_scene_hierarchy, reconcile_asset_snapshots,
    undo,
};
use ef_set_ingest_cli::run_multi_set_ingest_showcase;
use ef_shader_lab::{
    ShaderId, UNIFIED_PATH_RESERVOIR_BYTES, run_shader_lab_showcase,
    verify_unified_path_reservoir_layout,
};
use ef_sideboard_bo3_ux::showcase_sideboard_bo3_ux;
use ef_solari_lighting::{
    DEFAULT_MANY_LIGHT_THRESHOLD, DIELECTRIC_SPECULAR_FLOOR, PlanetaryArena, SolariError,
    SolariRestirPolicy, planetary_lighting_preset, policy_for_platform,
    run_solari_lighting_showcase, specular_lobe_sampling_probability, validate_policy,
};
use ef_spatial_audio_director::run_spatial_audio_director_showcase;
use ef_spectator_broadcast_ui::{TOTAL_WIN_PROB_BPS, simulate_spectator_broadcast_showcase};
use ef_stack_trigger_ux::showcase_stack_trigger_ux;
use ef_stage3d_core::{CameraShot, Stage3dAct, map_beat_to_vrm_pose};
use ef_stage3d_theater_player::{CameraShotKind, MusicState, run_stage3d_theater_showcase};
use ef_story_campaign_ux::run_story_campaign_showcase;
use ef_studio_cli_bridge::{BRIDGED_CRATE_NAMES, run_studio_cli_bridge_showcase};
use ef_swarm_worktree::showcase_worktree_orchestrator;
use ef_tabletop_3d::{
    CardPoseState, TabletopCard, TutorialHighlightPulse, build_headless_tabletop_app,
    spawn_card_slab,
};
use ef_tabletop_hud_ux::run_tabletop_hud_ux_showcase;
use ef_tutorial_campaign_coach::run_tutorial_campaign_coach_showcase;
use ef_upscaler_framegen_bridge::{UpscalerBackend, run_upscaler_framegen_showcase};
use ef_vfx_summon::{
    ActiveSummons, BossPhaseAudioDirector, SummonSequence, advance_summons_by,
    build_headless_vfx_app,
};
use ef_vfx_timeline::{
    AnimationPaceMode, ChoreographyKind, compile_choreography, compile_vfx_choreography_showcase,
    validate_choreography,
};
use ef_viewport_wgpu_bridge::{
    BindResourceKind, HOSIERY_UNIFORM_BLOCK_SIZE, HosieryUniformBlock,
    build_wgpu_pass_descriptors_showcase,
};
use ef_virtual_geometry::{CLUSTER_PAGE_BYTES, DEFAULT_MAX_SSE_PX, run_virtual_geometry_showcase};
use ef_voice_cast_bridge::{DEFAULT_FALLBACK_NARRATOR_ID, resolve_voice_cast_cue_showcase};
use ef_voice_emote_director::showcase_voice_emote_director;
use ef_vrm_stage::{
    SpeakingState, StageActorRig, StageCameraRig, StagePlaybackMode, StageTheaterController,
    VoiceboxEndpoint, build_headless_stage_app,
};
use ef_vrm_summon_rig_bridge::run_vrm_summon_rig_showcase;
use ef_ws_multiplayer_gateway::showcase_ws_multiplayer_gateway;
use ef_xmage_log_oracle::run_xmage_log_oracle_showcase_result;
use serde::{Deserialize, Serialize};
use thiserror::Error;

mod pillars_early;
mod pillars_late;
mod pillars_mid;
mod runner;
mod types;

use pillars_early::*;
use pillars_late::*;
use pillars_mid::*;
use runner::*;

pub use runner::run_headless_vertical_slice;
pub use types::*;
