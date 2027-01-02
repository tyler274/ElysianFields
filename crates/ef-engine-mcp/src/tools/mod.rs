//! One hundred sixty-four typed headless MCP and CLI tool handlers for Elysian Fields.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use ef_arena_playable_slice::{
    DEFAULT_PLAYER_NAME, DEFAULT_SLICE_SEED, run_playable_arena_slice_showcase,
};
use ef_arena_table_ux::{
    ArenaTableLayoutFrame, ArrowFilterMode, ArrowKind, Board3dBudget, CameraFocusTarget,
    CastabilityGlow, ClusterSplitRequest, CombatRole, DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
    DEFAULT_MAX_HERO_3D_MODELS, DEFAULT_MAX_TOTAL_3D_ENTITIES, FullControlMode, HandCardInput,
    HoverInspectorInput, ManaPoolSummary, ModelLodTier, PermanentVisualSnapshot, SeatSnapshotInput,
    SfxCue, StackVisualEntry, StaticAbilityBadge, TACTICAL_GHOST_MAX_OPACITY, TableArrow,
    TacticalClarityMode, build_arrow_set, build_battlefield_layout, build_hand_fan,
    build_hover_inspector, build_phase_strip, build_stack_overlay, cluster_permanents,
    format_arrow_label, split_cluster,
};
use ef_arena_telemetry_hud::{
    ColorVisionProfile, WCAG_AA_MIN_CONTRAST_X100, WCAG_AAA_MIN_CONTRAST_X100,
    all_shape_glyphs_unique, build_accessible_mana_palette, run_arena_telemetry_hud_showcase,
};
use ef_asset_baker::{AssetBakeConfig, BakeScope, bake_set_production_assets};
use ef_asset_pipeline::{
    ASSET_PIPELINE_SCHEMA_VERSION, AssetPipelineManifest, AtlasRectInput, AudioStemSpec, BoneDef,
    BossPhaseTransitionEdge, CompressionFormat, DistributionProfile, GltfVrmAssetSpec,
    HosierySidecarSpec, HumanoidSlot, LodBudget, MaterialManifest, PbrChannelKind, PbrChannelSpec,
    StemKind, VertexSkinSample, validate_asset_manifest,
};
use ef_asset_streaming::{
    AsyncPageIoBackend, DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME, FrameUploadBudget,
    MIN_ANISO_BORDER_PX_8X_16X, MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME, OfflinePackArchive,
    PageIoRequest, PageKey, SparsePageTable, StreamingError, UploadPriorityQueue,
    VirtualTextureDesc, all_backend_descriptors, decode_feedback_buffer,
    encode_feedback_word_triple, run_asset_streaming_showcase,
};
use ef_audio_director::{
    AudioAssetLicense, CANONICAL_NARRATOR_FALLBACK_ID, DEFAULT_DUCK_ATTENUATION_DB, MusicCueEvent,
    VoiceSourceKind, audit_commercial_audio_gate, step_audio_director_showcase,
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
    StationAccess, WorldArc, build_parlor_car_hub, canonical_campaign_chapters, find_station,
    fnv1a_state_checksum, load_and_verify_campaign_json, save_campaign_json,
    verify_campaign_spoiler_firewall,
};
use ef_card_assets::{
    CardAssetBuildConfig, CardAssetInput, generate_card_assets_for_inputs, penacony_asset_inputs,
    penacony_mythic_asset_inputs,
};
use ef_card_renderer_core::showcase_card_renderer_core;
use ef_cloth_hair_sim::{
    HairNode, HairStrand, HairSupportZone, HosieryPreset, SimulationArenaBudget,
};
use ef_commander_ai_playtest::{
    TOTAL_BASIS_POINTS as AI_PLAYTEST_TOTAL_BPS, run_commander_ai_playtest_showcase,
};
use ef_commander_chaos_simulator::run_commander_chaos_sim_showcase;
use ef_commander_deck_harvester::run_deck_harvester_showcase;
use ef_commander_dedicated_server::showcase_dedicated_server;
use ef_commander_full_corpus::run_full_card_commander_corpus_showcase;
use ef_commander_lobby::{RoomPhase, simulate_commander_lobby_session};
use ef_commander_permutation_matrix::run_commander_permutation_matrix_showcase;
use ef_commander_smart_bots::showcase_commander_smart_bots;
use ef_corpus_ingestor_bridge::run_corpus_ingestor_bridge_showcase;
use ef_currency_wars_market::run_currency_wars_market_showcase;
use ef_decklist_import::showcase_import_report;
use ef_design_workbench::showcase_design_workbench;
use ef_desktop_wasm_runner::{LaunchProfileKind, run_desktop_wasm_runner_showcase};
use ef_diff_gameplay::{DiffFuzzConfig, run_gameplay_diff_suite};
use ef_diff_gui::run_gui_diff_suite;
use ef_diff_render::{
    CanonicalDiffScene, RenderDiffSuiteConfig, RenderDiffThreshold, RenderMode, compare_frames,
    render_canonical_scene, run_render_diff_suite,
};
use ef_diff_triad_harness::run_diff_triad_harness_showcase;
use ef_divergent_roguelike_session::showcase_divergent_roguelike;
use ef_divergent_universe_equations::run_divergent_universe_showcase;
use ef_draft_sealed_engine::{
    DEFAULT_DRAFT_SEATS, DEFAULT_PACK_SIZE, DEFAULT_PACKS_PER_SEAT, DEFAULT_POD_TOTAL_CARDS,
    SEALED_PACK_COUNT, SEALED_POOL_SIZE, run_draft_sealed_showcase,
};
use ef_ecs_verifier::{
    ConflictKind, DeferredEventKind, ScheduleSpec, SystemAccessSpec,
    build_ef_render_graph_schedule, build_live_client_loop_schedule, run_ecs_verifier_showcase,
    verify_schedule,
};
use ef_formal_proofs::{
    KANI_FV4_HARNESS_COUNT as FORMAL_KANI_FV4_HARNESS_COUNT,
    KANI_FV5_HARNESS_COUNT as FORMAL_KANI_FV5_HARNESS_COUNT,
    KANI_FV6_HARNESS_COUNT as FORMAL_KANI_FV6_HARNESS_COUNT,
    KANI_HARNESS_COUNT as FORMAL_KANI_HARNESS_COUNT, run_formal_proofs_showcase,
};
use ef_gpu_arena_verifier::run_gpu_arena_verifier_showcase;
use ef_gpu_cloth_hair_compute::{
    CLOTH_GRID_HEIGHT, CLOTH_GRID_WIDTH, HAIR_NODES_PER_STRAND, HAIR_STRAND_COUNT,
    SCENE7_FRAME_COUNT, SCENE8_FRAME_COUNT, run_gpu_cloth_hair_showcase,
};
use ef_gpu_ecs_swarms::{
    FRAME_STAT_FLAG_COMPACTED, FRAME_STAT_FLAG_SYNC_BARRIER, FRAME_STAT_GPU_ALIGN,
    FRAME_STAT_GPU_BYTES, FrameStatGpu, FrameStatRing, MAX_CPU_OVERHEAD_BPS, SHOWCASE_SOAK_FRAMES,
    audit_swarm_arena_conservation, run_gpu_ecs_swarm_showcase,
};
use ef_gpu_golden::{
    GOLDEN_MANIFEST_FILENAME, GpuBackendTarget, capture_golden_baseline, verify_against_goldens,
};
use ef_gpu_holo_summon_render::{SCENE11_DEFAULT_SIZE, run_gpu_holo_summon_showcase};
use ef_gpu_offscreen::{
    CANONICAL_CAPTURE_SIZE, HOSIERY_OPTICAL_MIN_PSNR_DB, SWARM_ENTITY_COUNT,
    execute_hosiery_cpu_fallback, execute_swarm_cpu_reference, run_gpu_offscreen_showcase,
};
use ef_gpu_pathtrace_tabletop::{
    SCENE9_DEFAULT_SIZE, SCENE10_DEFAULT_SIZE, run_gpu_pathtrace_tabletop_showcase,
};
use ef_holo_summon_director::run_holo_summon_director_showcase;
use ef_hsr_planar_expansion::{
    CARDS_PER_EXPANSION_SET, ExpansionSetCode, TOTAL_EXPANSION_CARDS,
    run_hsr_planar_expansion_showcase,
};
use ef_hsr_sets::{
    ALL_HSR_RECORDS_SIZE, AMPHOREUS_SET_SIZE, CardRarity, DraftPodReport, HsrCardSpec,
    PENACONY_FACE_COUNT, PENACONY_SET_SIZE, PENACONY_SET2_SIZE, PenaconyCardRecord, PlanarSetId,
    XIANZHOU_LUOFU_SET_SIZE, all_hsr_card_records, amphoreus_set, full_catalog, hss_set,
    jarilo_set, penacony_full_set, penacony_set_stats, penacony_set2, planar_expansion_stats,
    simulate_penacony_draft, xianzhou_luofu_set,
};
use ef_hsr_story_campaign_complete::{
    MAIN_BOOK_COUNT, NOVELLA_COUNT, TOTAL_PLANAR_CARDS, TOTAL_STAGE_PLAY_ACTS,
    run_story_campaign_complete_showcase,
};
use ef_hsr_story_mode_campaign::showcase_hsr_story_campaign;
use ef_hsrmd_stage_compiler::run_hsrmd_stage_compiler_showcase;
use ef_inscryption_genre_bridge::run_inscryption_genre_bridge_showcase;
use ef_interactive_duel::{PlayMode as DuelPlayMode, run_interactive_duel_showcase};
use ef_interactive_tutorial_flow::showcase_interactive_tutorial;
use ef_layer_dependency_solver::run_layer_dependency_solver_showcase;
use ef_lfs_publisher::{
    CDN_PACK_SCHEMA_VERSION, CdnPackIndex, PromoteConfig, build_cdn_pack_index,
    build_lfs_upload_plan, diff_pack_indices, promote_dist_to_lfs_stage, validate_set_slug,
};
use ef_live_ai_director::{DifficultyTier, run_live_ai_director_showcase};
use ef_live_client_loop::{ClientScreen, run_live_client_loop_showcase};
use ef_live_release_gate::run_live_release_gate_showcase;
use ef_live_window_bridge::{BridgeMode, run_live_window_bridge_showcase};
use ef_loom_concurrency::{
    LOOM_ASYNC_FUTURE_COUNT, LOOM_MODEL_COUNT, LOOM_TOTAL_ASYNC_FUTURE_COUNT,
    LOOM_TOTAL_MODEL_COUNT, run_loom_concurrency_showcase,
};
use ef_match_controller::{
    MatchCommand, MatchController, MatchFormatConfig, MatchPhase, evaluate_arena_parity_matrix,
    replay_transcript,
};
use ef_mechanic_explainer::showcase_mechanic_explainer;
use ef_meta_progression::{
    MAX_ASCENSION, RankTier, SAVE_SCHEMA_VERSION_V2, evaluate_meta_progression_showcase,
};
use ef_mtg_bot_ai::{
    BotActionChoice, DeckArchetype, LegalActionFlags, SeatBoardSummary, all_archetypes,
    archetype_profile, build_archetype_deck_blueprint, choose_multiplayer_action,
    evaluate_multiplayer_threats,
};
use ef_mtg_bulk::{
    BulkImportConfig, CoverageRatchetBaseline, archetype_100_atomic_json,
    generate_synthetic_scale_corpus, manual_swarm_pct, run_bulk_atomic_campaign,
};
use ef_mtg_card_factory::{
    CardBlueprintInput, MechanicBindingKind, canonical_showcase_batch, check_engine_binding_health,
    compile_universal_card_batch, prioritize_outliers,
};
use ef_mtg_catalog_scale::{
    CANONICAL_AUDIT_CARD_COUNT, CANONICAL_CHUNK_SIZE, run_28k_catalog_audit_showcase,
};
use ef_mtg_corpus::{
    CorpusRunConfig, DEFAULT_CORPUS_SEED, DEFAULT_GAMES_PER_FORMAT, DEFAULT_MAX_TURNS_PER_GAME,
    fnv1a_64, run_all_judge_scenarios, run_corpus_suite,
};
use ef_mtg_cr::{ComprehensiveRules, RuleEntry, RuleNumber};
use ef_mtg_deckbuilder::{
    CardCatalogSnapshot, CatalogCardEntry, DeckEntry, DeckFormat, DeckList, LandKind,
    LondonMulliganState, Rarity, SideboardSwap, apply_sideboard_swap, compute_deck_analytics,
    export_decklist, parse_decklist, validate_deck_legality,
};
use ef_mtg_full_rules_audit::{MIN_REQUIRED_FIXTURES, run_full_rules_audit_showcase};
use ef_mtg_importer::{
    ImportFormat, audit_lfs_directory, audit_lfs_directory_with_prefix, build_swarm_worklist,
    canonical_gitattributes, generate_rust_set_module, parse_auto_detect, parse_set_import,
    synthesize_set_rules,
};
use ef_mtg_mechanics::run_mechanics_parity_suite;
use ef_mtg_oracle::wild_showcase_catalog;
use ef_mtg_rules::{
    AbilityId, BaseCharacteristics, CardDefId, CardKind, Color, ColorIdentity, CommanderLegality,
    CommanderStatus, EffectModification, FormatRules, GameAction, GameEngine, GameState, Layer,
    ManaCost, ObjectId, ObjectMetadata, PlayerId, PlayerStatus, PtSublayer, SimulationState,
    SpellTiming, StepOrPhase, SummoningSickness, TapState, TargetRequirement,
};
use ef_mtg_scenario_dsl::{ScenarioCategory, run_all_tournament_scenarios};
use ef_mtg_subgames::{
    DependentEffect, OrderReason, ReplacementChoiceOrder, ReplacementEvent, ReplacementEventKind,
    ReplacementKind, ReplacementPriority, ReplacementRule, SubgameConfig, SubgameError,
    SubgameLossPenalty, SubgameSession, evaluate_with_dependencies, resolve_replacement_chain,
};
use ef_mtg_tournament::{
    DEFAULT_BASE_SEED as DEFAULT_TOURNAMENT_SEED,
    DEFAULT_GAMES_PER_FORMAT as DEFAULT_TOURNAMENT_GAMES_PER_FORMAT,
    DEFAULT_MAX_TURNS_PER_GAME as DEFAULT_TOURNAMENT_MAX_TURNS, SwissTournamentConfig,
    TournamentCorpusConfig, TournamentFormat, run_swiss_tournament, run_tournament_corpus,
};
use ef_multiplayer_pod_server::run_multiplayer_pod_server_showcase;
use ef_net_session_sync::run_net_session_sync_showcase;
use ef_net_transport::{
    PROTOCOL_VERSION as NET_TRANSPORT_PROTOCOL_VERSION, run_net_transport_showcase,
};
use ef_neural_render_frontier::{
    BakedFastWeightMlp, COOP_VEC_TILE_WIDTH, CoopVecBrdfInput, CoopVecBrdfMlp,
    DIFFUSION_MANIFEST_SCHEMA_VERSION, DiffusionRelightManifest, DvsmFastWeightConfig,
    ForwardRelightPreset, GbufferChannelKind, MaterialFibreKind, MultiLayerReservoirSplatConfig,
    ReservoirLayerKind, build_lss_from_cloth_hair_budget, build_lss_hosiery_cords,
    evaluate_dvsm_view, intersect_ray_lss, run_neural_frontier_showcase, splat_reservoir_layered,
};
use ef_oracle_rule_compiler::run_oracle_rule_compiler_showcase;
use ef_playable_shell::{LaunchModeId, RenderBudgetTier, run_playable_shell_showcase};
use ef_pvpve_betrayal_engine::{RaidPhase, simulate_pvpve_raccoon_betrayal};
use ef_pvpve_raccoon_mode::showcase_pvpve_raccoon_mode;
use ef_qa_corpus_extended::{
    ExtendedQaSoakReport, SoakAxisKind, compute_release_readiness_scorecard, run_extended_qa_soak,
};
use ef_raccoon_betrayal_director::run_raccoon_betrayal_director_showcase;
use ef_ranked_season_ops::run_ranked_season_ops_showcase;
use ef_recursive_subgame_engine::run_recursive_subgame_showcase;
use ef_release_packager::{
    Platform as ReleasePlatform, WASM_STATIC_MOUNT_PATH, run_release_packager_showcase,
};
use ef_render_pathtrace::{
    BvhTree, CapabilityLevel, FrameTimingSample, GraphicsApiKind, HardwareCapabilities, PathSample,
    Ray, RenderTier, Reservoir, RngState, RtFeatureFlags, TargetProfile, Triangle, Vec3 as PtVec3,
    VramArenaUsage, audit_frame_budget, evaluate_hosiery_ray_bounce,
    select_render_tier as pathtrace_select_tier, update_reservoir,
};
use ef_render_viewport_plan::{
    HosieryWeaveKind, PlatformRenderTarget, adapt_hosiery_spec_for_target,
    plan_all_platform_viewports_showcase, plan_viewport_render_graph, validate_hosiery_spec,
    validate_pass_dag,
};
use ef_replay_theater_format::run_replay_theater_showcase;
use ef_rich_card_text::showcase_rich_card_text;
use ef_rig_anim::{
    HumanoidSkeleton, RetargetConfig, build_stage3d_beat_clip, extract_cloth_collider_capsules,
    retarget_clip, sample_clip,
};
use ef_roguelike_run_engine::{
    ChallengeAction, DEFAULT_SIMULATION_LAYERS, simulate_roguelike_run,
    simulate_roguelike_run_with_ascension, verify_daily_challenge_seed,
};
use ef_scene_studio::{
    DEFAULT_MAX_HISTORY_DEPTH, EfSceneDoc, GizmoAxis, GizmoDragInput, GizmoMode, NodeKind,
    SceneEditCommand, SceneHistoryStack, SceneNode, SceneScriptGraph, ScriptEdge, ScriptNode,
    ScriptNodeKind, SnapMode, SnapSettings, apply_edit, compute_gizmo_edit, compute_scene_digest,
    inspect_scene_hierarchy, undo, validate_scene_doc, validate_script_graph,
};
use ef_set_ingest_cli::run_multi_set_ingest_showcase;
use ef_shader_lab::{
    ShaderId, UNIFIED_PATH_RESERVOIR_BYTES, run_shader_lab_showcase,
    verify_unified_path_reservoir_layout,
};
use ef_solari_lighting::{
    DEFAULT_MANY_LIGHT_THRESHOLD, DEFAULT_PRIMARY_VERTEX_ROUGHNESS_MIN, DIELECTRIC_SPECULAR_FLOOR,
    DualTlasArena, EnvMapCdf2D, PlanetaryArena, PsrMaterialClass, RayRoutingAction, SolariError,
    SolariRestirPolicy, TLAS_ALIGNMENT_BYTES, UPSTREAM_TLAS_INSTANCE_ENTRY_BYTES,
    UPSTREAM_UNIFIED_RESERVOIR_BYTES, VrptTileInput, allocate_vrpt_ray_budget,
    canonical_psr_catalog, map_viewport_plan_to_solari, planetary_lighting_preset,
    policy_for_platform, primary_vertex_eligible_for_restir, route_dielectric_material,
    route_holographic_card_foil, route_hosiery_material, route_metal_material,
    run_solari_lighting_showcase, score_skinned_cluster_priorities,
    specular_lobe_sampling_probability, validate_guide_buffer, validate_policy,
};
use ef_spatial_audio_director::run_spatial_audio_director_showcase;
use ef_spectator_broadcast_ui::{TOTAL_WIN_PROB_BPS, simulate_spectator_broadcast_showcase};
use ef_stage3d_theater_player::{CameraShotKind, MusicState, run_stage3d_theater_showcase};
use ef_story_campaign_ux::run_story_campaign_showcase;
use ef_studio_cli_bridge::{BRIDGED_CRATE_NAMES, run_studio_cli_bridge_showcase};
use ef_swarm_worktree::showcase_worktree_orchestrator;
use ef_tabletop_hud_ux::run_tabletop_hud_ux_showcase;
use ef_tutorial_campaign_coach::run_tutorial_campaign_coach_showcase;
use ef_upscaler_framegen_bridge::{UpscalerBackend, run_upscaler_framegen_showcase};
use ef_vfx_timeline::{
    AnimationPaceMode, ChoreographyKind, compile_choreography, compile_vfx_choreography_showcase,
    validate_choreography,
};
use ef_viewport_wgpu_bridge::{
    BindResourceKind, HOSIERY_UNIFORM_BLOCK_SIZE, HosieryUniformBlock,
    build_wgpu_pass_descriptors_showcase,
};
use ef_virtual_geometry::{
    BoneEnvelope, CLUSTER_PAGE_BYTES, CameraView, ClusterBoneWeight, ClusterResidencyPool,
    DEFAULT_MAX_SSE_PX, MAX_BONES_PER_CLUSTER, MAX_CLUSTER_TRIS, MIN_CLUSTER_TRIS, MeshInput,
    MeshletDag, SkinnedMeshletAssembly, run_virtual_geometry_showcase, select_lod_cut,
};
use ef_voice_cast_bridge::{DEFAULT_FALLBACK_NARRATOR_ID, resolve_voice_cast_cue_showcase};
use ef_vrm_summon_rig_bridge::run_vrm_summon_rig_showcase;
use ef_xmage_log_oracle::run_xmage_log_oracle_showcase_result;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::EngineMcpError;

/// Relative path from the workspace root to the official checked-in Comprehensive Rules.
pub const DEFAULT_CR_RELATIVE_PATH: &str = "assets/rules/MagicCompRules-20261106.txt";

/// Pinned SHA-256 hex digest of `assets/rules/MagicCompRules-20261106.txt`.
pub const EXPECTED_CR_SHA256: &str =
    "524f5195a1e5f54bb13c735edf399ac717a4458e2713f398d1a3e6877186b829";

/// Minimum required average clause compilation coverage across the 26 wild showcase cards.
pub const MIN_SHOWCASE_COVERAGE_PCT: f32 = 80.0;

/// Expected number of wild showcase cards in `ef-mtg-oracle`.
pub const EXPECTED_SHOWCASE_CARD_COUNT: usize = 26;

/// Expected number of Judge Scenarios in `ef-mtg-corpus`.
pub const EXPECTED_JUDGE_SCENARIO_COUNT: usize = 20;

/// Expected number of Penacony (`PEN`) unique cards.
pub const EXPECTED_PENACONY_CARD_COUNT: usize = PENACONY_SET_SIZE;

/// Expected number of Penacony (`PEN`) total faces including DFC back faces.
pub const EXPECTED_PENACONY_FACE_COUNT: usize = PENACONY_FACE_COUNT;

/// Expected number of Penacony (`PEN`) designated commanders.
pub const EXPECTED_PENACONY_COMMANDER_COUNT: usize = 5;

/// Expected number of Penacony (`PEN`) drafted cards across 4 seats.
pub const EXPECTED_PENACONY_DRAFTED_COUNT: usize = 240;

/// Expected number of Penacony (`PEN`) Mythic cards.
pub const EXPECTED_PENACONY_MYTHIC_COUNT: usize = 16;

/// Default regression threshold percentage for `perf-baseline.json` comparisons.
pub(super) const DEFAULT_MAX_REGRESSION_PCT: f64 = 10.0;

/// Relative path from the workspace root to the checked-in `.gitattributes` policy.
pub const DEFAULT_GITATTRIBUTES_RELATIVE_PATH: &str = ".gitattributes";

/// Default fail-closed byte threshold for untracked non-LFS binary files (`100 KiB`).
pub const DEFAULT_MAX_NON_LFS_BYTES: u64 = 102_400;

/// Default base seed for differential gameplay fuzzing.
pub(super) const DEFAULT_GAMEPLAY_DIFF_BASE_SEED: u64 = 0xD1FF_F022;

/// Expected number of independent oracles in `ef-diff-gameplay`.
pub(super) const EXPECTED_GAMEPLAY_ORACLE_COUNT: usize = 5;

/// Default parallel lane count for swarm rule worklist sharding.
pub(super) const DEFAULT_SWARM_LANE_COUNT: usize = 4;

/// Default batch size for chunked bulk MTGJSON campaigns.
pub(super) const DEFAULT_BULK_BATCH_SIZE: usize = 25;

/// Default square resolution for GPU golden baseline ratchet verification.
pub(super) const DEFAULT_GPU_GOLDEN_RESOLUTION: u32 = 16;

/// Expected number of executable tournament & judge scenarios in `ef-mtg-scenario-dsl`.
pub(super) const EXPECTED_TOURNAMENT_SCENARIO_COUNT: usize = 40;

/// Expected number of bot AI deck archetypes in `ef-mtg-bot-ai`.
pub(super) const EXPECTED_ARCHETYPE_COUNT: usize = 10;

/// Expected number of tournament formats in `ef-mtg-tournament`.
pub(super) const EXPECTED_TOURNAMENT_FORMAT_COUNT: usize = 14;

/// Default games per format for the fast `run_multiplayer_corpus` MCP call and CI gate #20.
pub(super) const CI_TOURNAMENT_GAMES_PER_FORMAT: usize = 5;

/// Default representative pod seat count for `evaluate_table_threats`.
pub(super) const DEFAULT_THREAT_POD_SEATS: usize = 4;

/// Default player count for `run_swiss_tournament`.
pub(super) const DEFAULT_SWISS_PLAYERS: usize = 8;

/// Default seed for `simulate_roguelike_run` and CI gate #31.
pub(super) const DEFAULT_ROGUELIKE_SIM_SEED: u64 = 2026_1225;

/// Default seed for `simulate_pvpve_raccoon_betrayal` and CI gate #32.
pub(super) const DEFAULT_PVPVE_SIM_SEED: u64 = 0;

/// Default daily challenge key for `verify_daily_challenge_seed`.
pub(super) const DEFAULT_DAILY_CHALLENGE_KEY: &str = "daily:2026-12-25";

/// Default seed for `run_extended_qa_soak`, `check_release_readiness_scorecard`, and CI gate #36.
pub(super) const DEFAULT_EXTENDED_SOAK_SEED: u64 = 2026_1225;

/// Default round count for `run_swiss_tournament`.
pub(super) const DEFAULT_SWISS_ROUNDS: usize = 3;

/// Honest baseline ratchet for the built-in 100-card MTG archetype benchmark corpus.
pub(super) const ARCHETYPE_100_BASELINE: CoverageRatchetBaseline = CoverageRatchetBaseline {
    min_avg_ir_coverage_pct: 47.0,
    min_auto_synthesis_pct: 40.0,
    max_manual_swarm_pct: 50.0,
};

/// Honest baseline ratchet for synthetic scale benchmark corpora (`count >= 10`).
pub(super) const SYNTHETIC_SCALE_BASELINE: CoverageRatchetBaseline = CoverageRatchetBaseline {
    min_avg_ir_coverage_pct: 50.0,
    min_auto_synthesis_pct: 50.0,
    max_manual_swarm_pct: 35.0,
};

/// MCP tool descriptor emitted by `tools/list` and `ef-cli mcp list-tools`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolDefinition {
    /// Stable tool identifier.
    pub name: &'static str,
    /// Human-readable description of the tool.
    pub description: &'static str,
    /// JSON Schema describing accepted `arguments`.
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
}

/// Resolves the local Comprehensive Rules path without touching the network.
#[must_use]
pub fn resolve_default_cr_path() -> PathBuf {
    let cwd_candidate = PathBuf::from(DEFAULT_CR_RELATIVE_PATH);
    if cwd_candidate.is_file() {
        return cwd_candidate;
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(DEFAULT_CR_RELATIVE_PATH)
}

/// Resolves the local `.gitattributes` path if present on disk.
#[must_use]
pub fn resolve_default_gitattributes_path() -> Option<PathBuf> {
    let cwd_candidate = PathBuf::from(DEFAULT_GITATTRIBUTES_RELATIVE_PATH);
    if cwd_candidate.is_file() {
        return Some(cwd_candidate);
    }
    let root_candidate = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(DEFAULT_GITATTRIBUTES_RELATIVE_PATH);
    root_candidate.is_file().then_some(root_candidate)
}

mod definitions;
mod dispatch;
mod handlers_core;
mod handlers_gameplay;
mod handlers_rendering;
mod handlers_showcases_a;
mod handlers_showcases_b;

use dispatch::*;
use handlers_core::*;
use handlers_gameplay::*;
use handlers_rendering::*;
use handlers_showcases_a::*;
use handlers_showcases_b::*;

pub use definitions::list_tool_definitions;
pub use dispatch::call_tool;
pub use handlers_showcases_b::sha256_hex;
