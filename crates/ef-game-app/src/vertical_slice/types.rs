use super::*;

/// Schema version stamped onto every serialized [`VerticalSliceReport`].
pub const VERTICAL_SLICE_SCHEMA_VERSION: &str = "1.0";

/// Default deterministic seed used for the Plane 1 Divergent Universe run.
pub(super) const VERTICAL_SLICE_RUN_SEED: u64 = 0xE175_1A4F;

/// Default loopback-only Voicebox base endpoint validated in Pillar 4.
pub(super) const LOOPBACK_VOICEBOX_ENDPOINT: &str = "http://127.0.0.1:17493";

/// Repository `.gitattributes` rules embedded for offline LFS auditing in Pillar 8.
pub(super) const REPO_GITATTRIBUTES: &str = include_str!("../../../../.gitattributes");

/// Non-LFS binary guard ceiling matching repository `.gitattributes` policy (100 KiB).
pub(super) const MAX_NON_LFS_BYTES: u64 = 100 * 1024;

/// Monotonic counter keeping Pillar 8 temp directories unique within a process.
pub(super) static PILLAR8_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Embedded early-arc (`book-01`) Stage3D v1.0 fixture used for Pillar 4 verification.
pub(super) const EMBEDDED_STAGE3D_ACT_JSON: &str = r#"{
  "schema_version": "1.0",
  "volume_id": "book-01",
  "book_title": "Astral Overture",
  "act_number": 1,
  "act_title": "Quiet Before the Flare",
  "narrator_persona": "aeon_aha",
  "narrator_voice_id": "00613a3b-6460-4b4c-81df-13b06418310e",
  "distribution_profile": "non_commercial",
  "cast": [
    {
      "id": "narrator",
      "voice_id": "00613a3b-6460-4b4c-81df-13b06418310e",
      "voicebox_zip": "voices/narrator.zip",
      "avatar_path": "avatars/narrator.vrm",
      "baseline": "measured",
      "style": "wry cosmic storyteller",
      "non_commercial_only": false,
      "default_stage_zone": "offstage_narrator"
    },
    {
      "id": "stelle",
      "voice_id": "stelle-voice-002",
      "voicebox_zip": "voices/stelle.zip",
      "avatar_path": "avatars/stelle.vrm",
      "baseline": "low",
      "style": "grounded deadpan warmth",
      "non_commercial_only": true,
      "default_stage_zone": "stage_left"
    }
  ],
  "scenes": [
    {
      "scene_id": "sc-01-01",
      "chapter_id": "ch-01",
      "title": "Observation Deck",
      "pov": "stelle",
      "location": "Express Parlor Car",
      "lighting_mood": "starlight_cool",
      "participants": ["narrator", "stelle"]
    }
  ],
  "beats": [
    {
      "audio_cue_id": "b1-a1-0001",
      "chapter_id": "ch-01",
      "scene_id": "sc-01-01",
      "speaker": "narrator",
      "is_frame_narrator": true,
      "kind": "narration",
      "stage_zone": "offstage_narrator",
      "stereo_pan": 0.0,
      "camera_shot": "narrator_overlook",
      "lighting_mood": "starlight_cool",
      "mood": "relief",
      "intensity": 1,
      "pace": "slow",
      "pause_ms": 450,
      "nv_tags": ["[exhale]"],
      "facial_expression": "calm_smile",
      "blendshape_hint": {
        "mouthSmileLeft": 0.25,
        "mouthSmileRight": 0.25
      },
      "vocal_fx": "aeon_resonance",
      "text": "The rails gleamed between two stubborn constellations.",
      "omnivoice_performance_text": "[exhale] The rails gleamed between two stubborn constellations.",
      "qwen_performance_text": "The rails gleamed between two stubborn constellations.",
      "qwen_instruct": "measured, dry amusement"
    },
    {
      "audio_cue_id": "b1-a1-0002",
      "chapter_id": "ch-01",
      "scene_id": "sc-01-01",
      "speaker": "stelle",
      "is_frame_narrator": false,
      "kind": "dialogue",
      "stage_zone": "center",
      "stereo_pan": -0.15,
      "camera_shot": "closeup_dialogue",
      "lighting_mood": "warm_lamp",
      "mood": "joy",
      "intensity": 2,
      "pace": "normal",
      "pause_ms": 300,
      "nv_tags": ["[chuckle]"],
      "facial_expression": "dry_grin",
      "blendshape_hint": {
        "mouthSmileLeft": 0.7,
        "mouthSmileRight": 0.7,
        "jawOpen": 0.2
      },
      "vocal_fx": "radio_comm",
      "text": "Coffee first. Crisis second."
    }
  ],
  "sound_events": []
}"#;

/// Typed errors emitted when any pillar of the headless vertical slice fails its invariants.
#[derive(Debug, Error)]
pub enum VerticalSliceError {
    /// Pillar 1 (Act 0 Guided Tutorial) invariant failed.
    #[error("pillar 1 (act 0 tutorial) failed: {0}")]
    Act0Tutorial(String),
    /// Pillar 2 (4-player Commander Skirmish) invariant failed.
    #[error("pillar 2 (commander skirmish) failed: {0}")]
    CommanderSkirmish(String),
    /// Pillar 3 (Roguelike + Currency Wars + Trashy Raccoon PvPvE) invariant failed.
    #[error("pillar 3 (roguelike & pvpve) failed: {0}")]
    RoguelikePvPvE(String),
    /// Pillar 4 (Stage3D Theater) invariant failed.
    #[error("pillar 4 (stage3d theater) failed: {0}")]
    Stage3dTheater(String),
    /// Pillar 5 (Dormant Clinic Cartridge) invariant failed.
    #[error("pillar 5 (dormant clinic cartridge) failed: {0}")]
    DormantClinic(String),
    /// Pillar 6 (Universal MTG & Penacony) invariant failed.
    #[error("pillar 6 (universal mtg & penacony) failed: {0}")]
    UniversalMtgPenacony(String),
    /// Pillar 7 (Path-Tracing, Rig Retargeting & Scene Studio) invariant failed.
    #[error("pillar 7 (pathtrace, rig & studio) failed: {0}")]
    PathTraceRigStudio(String),
    /// Pillar 8 (Campaign Meta & Production Ops) invariant failed.
    #[error("pillar 8 (campaign meta & production ops) failed: {0}")]
    CampaignAndProductionOps(String),
    /// Pillar 10 (Bevy 3D Tabletop, Mechanics, Commander Lobby & Story Campaign) invariant failed.
    #[error("pillar 10 (bevy 3d, mechanics, lobby & story) failed: {0}")]
    Bevy3dMechanicsLobbyStory(String),
    /// Pillar 11 (Audio Director, Voice Cast Bridge & VFX Choreography) invariant failed.
    #[error("pillar 11 (audio, voice & vfx choreography) failed: {0}")]
    AudioVoiceVfxChoreography(String),
    /// Pillar 12 (Roguelike Run Engine, PvPvE Betrayal & Meta-Progression) invariant failed.
    #[error("pillar 12 (roguelike, pvpve & meta-progression) failed: {0}")]
    RoguelikePvpveAndMetaProgression(String),
    /// Pillar 13 (Universal Card Factory, Multi-Platform Render Plan & Extended QA Soak) invariant failed.
    #[error("pillar 13 (card factory, render viewport plan & extended qa soak) failed: {0}")]
    CardFactoryRenderAndExtendedQa(String),
    /// Pillar 14 (Pass-Descriptor Bridge, Multi-Set Ingest & Spectator Broadcast) invariant failed.
    #[error("pillar 14 (pass descriptors, multi-set ingest & spectator broadcast) failed: {0}")]
    WgpuBridgeIngestAndBroadcast(String),
    /// Pillar 15 (Live Client Loop, Stage3D Theater Player & 4p Commander AI Playtest) invariant failed.
    #[error("pillar 15 (live client loop, stage3d theater & commander ai playtest) failed: {0}")]
    ClientLoopTheaterAndPlaytest(String),
    /// Pillar 16 (HSR Planar Expansion, Net Session Sync & Arena Telemetry HUD) invariant failed.
    #[error("pillar 16 (hsr planar expansion, net session sync & arena telemetry hud) failed: {0}")]
    HsrExpansionSyncAndHud(String),
    /// Pillar 17 (GPU Arena Lifecycle, Formal Proofs & Loom Concurrency Audit) invariant failed.
    #[error("pillar 17 (gpu arena lifecycle, formal proofs & loom concurrency) failed: {0}")]
    GpuArenaFormalAndLoom(String),
    /// Pillar 18 (Shader Lab, Bevy 0.20.1 RenderGraph & Offscreen GPU Capture) invariant failed.
    #[error("pillar 18 (shader lab, bevy renderer & offscreen gpu capture) failed: {0}")]
    LiveRendererShaderLabAndOffscreen(String),
    /// Pillar 19 (Neural Rendering Frontier: DVSM, DiffusionRenderer, LSS, coop-vec BRDF & Reservoir Splat) invariant failed.
    #[error("pillar 19 (neural rendering frontier) failed: {0}")]
    NeuralRenderingFrontier(String),
    /// Pillar 20 (Virtual Geometry & Asset Streaming: meshlet DAG, LOD cut, skinned pool, VT & fence-pinned LRU) invariant failed.
    #[error("pillar 20 (virtual geometry and streaming) failed: {0}")]
    VirtualGeometryAndStreaming(String),
    /// Pillar 21 (Solari 0.20 Lighting & PSR: policy, dual-TLAS audit, PSR/hosiery, 2D CDF NEE & VRPT conservation) invariant failed.
    #[error("pillar 21 (solari 0.20 lighting) failed: {0}")]
    Solari020Lighting(String),
    /// Pillar 22 (Formal ECS Verifier & GPU-Resident Sub-ECS Swarms) invariant failed.
    #[error("pillar 22 (formal ecs and gpu swarms) failed: {0}")]
    FormalEcsAndGpuSwarms(String),
    /// Pillar 23 (Full Rules Parity, Playable Arena Slice & Complete HSR Story Campaign) invariant failed.
    #[error("pillar 23 (full rules, playable slice and campaign) failed: {0}")]
    FullRulesPlayableAndCampaign(String),
    /// Pillar 24 (Playable Shell, Exact CR 616 Replacement DAG & G35 Formal Expansion) invariant failed.
    #[error("pillar 24 (playable shell and exact dag) failed: {0}")]
    PlayableShellAndExactDag(String),
    /// Pillar 25 (Interactive Playable Build, Live Window Bridge & 6-Scene GPU Compute) invariant failed.
    #[error("pillar 25 (interactive playable and gpu compute) failed: {0}")]
    InteractivePlayableAndGpuCompute(String),
    /// Pillar 26 (Live Multiplayer Transport, Offline Audio Playback Bridge & Formal Proof Ratchet III) invariant failed.
    #[error("pillar 26 (live multiplayer audio and fv r3) failed: {0}")]
    LiveMultiplayerAudioAndFvR3(String),
    /// Pillar 27 (28k Catalog Scale Audit, 4-Platform Release Packager & Desktop/Wasm Runner) invariant failed.
    #[error("pillar 27 (catalog 28k packaging and runner) failed: {0}")]
    Catalog28kPackagingAndRunner(String),

    /// Pillar 28 (Live AI Director, 8p Draft/Sealed & Ranked Season Ops) invariant failed.
    #[error("pillar 28 (live AI, draft/sealed and ranked season ops) failed: {0}")]
    LiveAiDraftAndRankedOps(String),

    /// Pillar 29 (RTX 4090 Cloth/Hair Compute, Asset Studio CLI Bridge & Formal Proof Ratchet IV) invariant failed.
    #[error("pillar 29 (gpu cloth/hair compute, studio cli bridge and fv4) failed: {0}")]
    GpuClothHairStudioAndFv4(String),

    /// Pillar 30 (Full-Card Commander Corpus, Deck Harvester & XMage/Log Differential Oracles) invariant failed.
    #[error("pillar 30 (full-card commander corpus and log oracles) failed: {0}")]
    FullCardCommanderCorpusAndOracles(String),

    /// Pillar 31 (Multiplayer Pod Server, 3D Spatial Audio Director & Replay Theater Format) invariant failed.
    #[error("pillar 31 (multiplayer pod, spatial audio and replay) failed: {0}")]
    MultiplayerPodSpatialAudioAndReplay(String),

    /// Pillar 32 (RTX 4090 Path-Traced Tabletop/Hosiery Optics II, Upscaler/Frame-Gen Bridge & VRM Summon Rig Bridge) invariant failed.
    #[error("pillar 32 (pathtrace tabletop, upscaler/framegen and vrm summon rig) failed: {0}")]
    PathtraceTabletopUpscalerAndVrmSummons(String),

    /// Pillar 33 (Oracle Rule Compiler, 1,000-Pod Commander Chaos Simulator & Formal Proof Ratchet V) invariant failed.
    #[error("pillar 33 (oracle compiler, chaos sim and fv5) failed: {0}")]
    OracleCompilerChaosSimAndFv5(String),

    /// Pillar 34 (Tabletop HUD UX, Tutorial Campaign Coach & Offline Corpus Ingestor Bridge) invariant failed.
    #[error("pillar 34 (tabletop hud ux, tutorial coach and corpus bridge) failed: {0}")]
    TabletopHudCoachAndCorpusBridge(String),

    /// Pillar 35 (HSR-MD Stage3D Compiler, Audiobook Cast Export & Inscryption Genre Bridge) invariant failed.
    #[error(
        "pillar 35 (hsrmd stage3d compiler, audiobook cast export and genre bridge) failed: {0}"
    )]
    HsrmdStage3dAudiobookAndGenreBridge(String),

    /// Pillar 36 (Holographic Summon Director, Scene 11 GPU Render & Board Clarity Governor) invariant failed.
    #[error(
        "pillar 36 (holo summon director, scene 11 gpu render and board clarity governor) failed: {0}"
    )]
    HoloSummonScene11AndBoardClarity(String),
    /// Pillar 37 (Recursive Subgame Engine, Layer Dependency Solver & Commander Permutation Matrix) invariant failed.
    #[error(
        "pillar 37 (recursive subgames, layer dependency solver and commander permutation matrix) failed: {0}"
    )]
    RecursiveSubgamesLayersAndPermutations(String),
    /// Pillar 38 (Divergent Universe Equations, Currency Wars Market & Trashy Raccoon 1v3 Director) invariant failed.
    #[error(
        "pillar 38 (divergent universe equations, currency wars market and raccoon betrayal director) failed: {0}"
    )]
    DivergentCurrencyAndRaccoonBetrayal(String),
    /// Pillar 39 (Formal Proof Ratchet VI, Differential Triad Harness & Live Release Gate) invariant failed.
    #[error("pillar 39 (formal ratchet vi, diff triad harness and live release gate) failed: {0}")]
    FormalRatchetViTriadAndReleaseGate(String),
    /// Pillar 40 (Multiplayer Commander Dedicated Server, Deckbuilder UI & Decklist Import) invariant failed.
    #[error("pillar 40 (multiplayer commander, deckbuilder and decklist import) failed: {0}")]
    MultiplayerCommanderAndDeckbuilder(String),
    /// Pillar 41 (Story, Divergent Roguelike, Raccoon Betrayal, Smart Bots & Tutorial Hub) invariant failed.
    #[error("pillar 41 (story, roguelike, betrayal, smart bots and tutorial hub) failed: {0}")]
    StoryRoguelikeBetrayalAndTutorialHub(String),
    /// Pillar 42 (Card Renderer Core, Rich Card Text & Mechanic Explainer) invariant failed.
    #[error("pillar 42 (card renderer, rich card text and mechanic explainer) failed: {0}")]
    CardRendererAndMechanicExplainer(String),
    /// Pillar 43 (Browser WASM WebSocket Gateway & Arena Bevy GUI Showcase) invariant failed.
    #[error("pillar 43 (browser wasm gateway and arena bevy gui) failed: {0}")]
    BrowserWasmGatewayAndArenaGui(String),
    /// Pillar 44 (Parallel Worktree Orchestrator & Design Workbench) invariant failed.
    #[error("pillar 44 (worktree orchestrator and design workbench) failed: {0}")]
    WorktreeOrchestratorAndDesignWorkbench(String),
    /// Pillar 45 (Deck Collection Manager, Deck Upgrade Advisor & Card Search Filter) invariant failed.
    #[error("pillar 45 (deck collection, upgrade advisor and card search) failed: {0}")]
    DeckCollectionUpgradeAndSearch(String),
    /// Pillar 46 (HSR DFC Sagas, Draft/Sealed GUI UX & Bo3 Sideboard UX) invariant failed.
    #[error("pillar 46 (hsr dfc sagas, limited gui and sideboard bo3) failed: {0}")]
    HsrDfcSagasLimitedAndSideboard(String),
    /// Pillar 47 (Commander Politics HUD, Stack/Trigger UX & Arena Board Presets) invariant failed.
    #[error("pillar 47 (commander politics hud, stack trigger ux and board presets) failed: {0}")]
    CommanderPoliticsStackAndBoardPresets(String),
    /// Pillar 48 (Commander Matchmaker, Quests/Mastery Pass & Cosmetics/Playmats) invariant failed.
    #[error("pillar 48 (commander matchmaker, quests mastery and cosmetics) failed: {0}")]
    MatchmakerQuestsAndCosmetics(String),
    /// Pillar 49 (Mobile Touch Shell, Voice/Emote Director & Live Match Spectator HUD) invariant failed.
    #[error("pillar 49 (mobile touch, voice emote and spectator hud) failed: {0}")]
    MobileTouchVoiceEmoteAndSpectatorHud(String),
}

/// Pass/fail status shared across pillar telemetry sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PillarStatus {
    Passed,
    Failed,
}

/// Telemetry captured for Pillar 1: Act 0 Herta Space Station Guided Tutorial.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Act0TutorialReport {
    pub status: PillarStatus,
    pub mode: GameModeState,
    pub guidance_level: GuidanceLevel,
    pub prompt_title: String,
    pub auto_tapped_source_ids: Vec<u64>,
    pub locked_source_preserved: bool,
    pub card_slab_entity_spawned: bool,
    pub summon_sequence_id: String,
    pub summon_phase_reached: String,
    pub hologram_progress: f32,
    pub phase2_music_track: String,
    pub phase2_stinger_cue_id: Option<String>,
}

/// Telemetry captured for Pillar 2: 4-Player Commander Skirmish.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderSkirmishReport {
    pub status: PillarStatus,
    pub seat_count: usize,
    pub initial_priority_seat: u32,
    pub updated_priority_seat: u32,
    pub unauthorized_cross_seat_rejected: bool,
    pub fog_of_war_redaction: FogOfWarAudit,
}

/// Redaction audit summary proving zero opponent hand or library ID leakage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FogOfWarAudit {
    pub seats_verified: usize,
    pub leaked_opponent_hand_ids: usize,
    pub leaked_library_ids: usize,
}

/// Telemetry captured for Pillar 3: Plane 1 Divergent Universe + Currency Wars + Trashy Raccoon PvPvE.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoguelikePvPvEReport {
    pub status: PillarStatus,
    pub seed: u64,
    pub threshold_protocol: u8,
    pub plane_count: usize,
    pub plane1_node_count: usize,
    pub moved_to_node_id: u32,
    pub round_income_total: u32,
    pub merged_unit_id: String,
    pub merged_star_rank: StarRank,
    pub active_bonds_count: usize,
    pub synthesized_equipment_name: String,
    pub covert_allegiance_redacted_before_betrayal: bool,
    pub betrayal_stinger_fired: bool,
    pub betrayal_stinger_cue_id: String,
    pub overt_betrayal_public_after_reveal: bool,
}

/// Telemetry captured for Pillar 4: Stage3D Animated Play Theater.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stage3dTheaterReport {
    pub status: PillarStatus,
    pub volume_id: String,
    pub act_title: String,
    pub actor_count: usize,
    pub beats_played: usize,
    pub narrator_pose_happy: f32,
    pub stelle_pose_happy: f32,
    pub final_camera_shot: String,
    pub playback_completed: bool,
    pub voicebox_endpoint_host: String,
    pub emitted_voice_cue_ids: Vec<String>,
}

/// Telemetry captured for Pillar 5: Dormant Clinic Cartridge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DormantClinicReport {
    pub status: PillarStatus,
    pub mode: GameModeState,
    pub cartridge_state: String,
    pub accesskit_role: String,
    pub accesskit_label: String,
    pub shell_error_count: usize,
}

/// Telemetry captured for Pillar 6: Universal MTG Rules, Judge Scenarios, and Penacony/Planar Catalogs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UniversalMtgPenaconyReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub subgame_max_depth_reached: usize,
    pub subgame_max_depth_guard_rejected: bool,
    pub subgame_returned_library_cards: usize,
    pub layer_dependency_order_verified: bool,
    pub layer_dependency_trace_len: usize,
    pub showcase_card_count: usize,
    pub showcase_avg_coverage_pct: f32,
    pub judge_scenarios_passed: usize,
    pub judge_scenarios_total: usize,
    pub judge_corpus_hash: u64,
    pub total_hsr_card_records: usize,
    pub penacony_set1_count: usize,
    pub penacony_set2_count: usize,
    pub xianzhou_luofu_count: usize,
    pub amphoreus_count: usize,
    pub draft_seed: u64,
    pub draft_total_drafted_cards: usize,
    pub draft_legal_decks_count: usize,
    pub draft_seat_count: usize,
    pub draft_hash: u64,
}

/// Path-tracing, BVH ray query, hosiery bounce, and budget telemetry for Pillar 7.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathTraceAudit {
    pub desktop_render_tier: String,
    pub mobile_render_tier: String,
    pub bvh_triangle_count: usize,
    pub bvh_ray_hit: bool,
    pub hosiery_energy_sum: f32,
    pub hosiery_energy_conserved: bool,
    pub desktop_120hz_budget_passed: bool,
    pub desktop_120hz_observed_ms: f32,
}

/// 19-bone humanoid retargeting and cloth-collider capsule export telemetry for Pillar 7.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RigRetargetAudit {
    pub source_scale: f32,
    pub target_scale: f32,
    pub bone_count: usize,
    pub hip_scale_ratio: f32,
    pub max_quat_norm_err: f32,
    pub exported_cloth_capsule_count: usize,
}

/// Scene Studio gizmo, undo digest, inspector, and hot-reload telemetry for Pillar 7.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneStudioAudit {
    pub scene_digest_before_edit: u64,
    pub scene_digest_after_edit: u64,
    pub scene_digest_after_undo: u64,
    pub undo_restored_digest: bool,
    pub inspector_node_count: usize,
    pub inspector_valid: bool,
    pub hot_reload_added_events: usize,
    pub hot_reload_modified_events: usize,
}

/// Telemetry captured for Pillar 7: Path-Tracing, Humanoid Rig Retargeting, and Scene Studio.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathTraceRigStudioReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub pathtrace: PathTraceAudit,
    pub rig_retarget: RigRetargetAudit,
    pub scene_studio: SceneStudioAudit,
    pub pillar_digest: u64,
}

/// Meta-campaign DAG, spoiler firewall, Parlor Car hub, and save round-trip telemetry for Pillar 8.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignMetaAudit {
    pub world_count: usize,
    pub volume_count: usize,
    pub stage3d_act_slot_count: usize,
    pub spoiler_firewall_passed: bool,
    pub dormant_clinic_slot_access: String,
    pub destruction_aspect_unlocked: bool,
    pub advanced_current_world: String,
    pub unlocked_stage3d_acts: usize,
    pub save_round_trip_verified: bool,
}

/// Sample production asset-bake telemetry for Pillar 8.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetBakeAudit {
    pub set_code: String,
    pub cards_baked: usize,
    pub key_art_pngs: usize,
    pub vrm_glbs_validated: usize,
    pub voicebox_cues: usize,
    pub hosiery_sidecars: usize,
    pub total_bytes: u64,
    pub bake_hash: u64,
    pub passed: bool,
}

/// Bulk MTGJSON corpus parsing and coverage ratchet telemetry for Pillar 8.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MtgBulkAudit {
    pub archetype_cards_parsed: usize,
    pub total_cards: usize,
    pub batches_processed: usize,
    pub auto_complete_count: usize,
    pub partial_assist_count: usize,
    pub manual_swarm_count: usize,
    pub avg_ir_coverage_pct: f32,
    pub auto_synthesis_pct: f32,
    pub manual_swarm_pct: f32,
    pub ratchet_passed: bool,
    pub campaign_hash: u64,
}

/// Git-LFS promotion, CDN pack-index diff, and argv-only upload plan telemetry for Pillar 8.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LfsPublishAudit {
    pub set_slug: String,
    pub files_copied: usize,
    pub lfs_tracked_files: usize,
    pub plain_text_files: usize,
    pub added_oids_count: usize,
    pub bytes_to_upload: u64,
    pub pack_index_hash: u64,
    pub upload_step_count: usize,
    pub noop_dry_run_only: bool,
    pub argv_only_git_verified: bool,
}

/// Software-reference GPU golden capture and verification telemetry for Pillar 8.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuGoldenAudit {
    pub backend: String,
    pub resolution: u32,
    pub captured_count: usize,
    pub manifest_hash: u64,
    pub report_hash: u64,
    pub lfs_audit_passed: bool,
    pub passed: bool,
}

/// Telemetry captured for Pillar 8: Campaign Meta and Production Operations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CampaignAndProductionOpsReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub campaign_meta: CampaignMetaAudit,
    pub asset_bake: AssetBakeAudit,
    pub mtg_bulk: MtgBulkAudit,
    pub lfs_publish: LfsPublishAudit,
    pub gpu_golden: GpuGoldenAudit,
    pub temp_dirs_cleaned: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 9: Beyond-Arena 3D Models, Swarm Clarity, Deckbuilder & Match Replay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 9 JSON telemetry report."
)]
pub struct BeyondArenaAndMatchReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub deck_round_trip_lossless: bool,
    pub standard_legality_passed: bool,
    pub mulligan_free_first_required_bottom: usize,
    pub sideboard_pool_conserved: bool,
    pub hero_3d_count: usize,
    pub total_3d_entities: usize,
    pub budget_3d_respected: bool,
    pub stress_permanent_count: u64,
    pub stress_cluster_count: usize,
    pub cluster_split_conserved: bool,
    pub stack_raw_triggers: usize,
    pub stack_cluster_count: usize,
    pub combo_loop_banner_count: usize,
    pub arrow_auto_filtered: bool,
    pub tactical_flat_ghost_ok: bool,
    pub clarity_whoosh_emitted: bool,
    pub concede_cleanup_verified: bool,
    pub replay_digest_match: bool,
    pub parity_axes_passed: usize,
    pub parity_axes_total: usize,
    pub parity_overall_score_pct: f32,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 10: Bevy 3D Tabletop Runtime, Extended MTG Mechanics,
/// Commander Lobby & 5-World HSR Story Campaign.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 10 JSON telemetry report."
)]
pub struct Bevy3dMechanicsLobbyStoryReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub bevy_3d_active_entities: usize,
    pub bevy_3d_hero_count: usize,
    pub bevy_3d_total_tokens_represented: u64,
    pub bevy_3d_budget_ok: bool,
    pub bevy_3d_clarity_converged_150ms: bool,
    pub bevy_3d_camera_pan_ok: bool,
    pub mechanics_checks_total: usize,
    pub mechanics_checks_passed: usize,
    pub lobby_player_count: usize,
    pub lobby_rule0_consensus: bool,
    pub lobby_redaction_verified: bool,
    pub lobby_emote_deliveries: usize,
    pub lobby_reconnect_missed_events: usize,
    pub lobby_spectator_delay_ok: bool,
    pub story_encounters_completed: usize,
    pub story_worlds_covered: usize,
    pub story_boss_phase2_triggers: usize,
    pub story_hsr_catalog_cards: usize,
    pub story_total_xp_awarded: u32,
    pub story_total_cards_unlocked: usize,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 11: Audio Director, Voice Cast Bridge & VFX Choreography.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 11 JSON telemetry report."
)]
pub struct AudioVoiceVfxChoreographyReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub world_key: String,
    pub emitted_cue_count: usize,
    pub boss_phase_stinger_emitted: bool,
    pub ducked_music_gain_db: f32,
    pub recovered_music_gain_db: f32,
    pub commercial_blocked_fail_closed: bool,
    pub commercial_resolved_passed: bool,
    pub non_commercial_attribution_ok: bool,
    pub voice_canonical_profile_count: usize,
    pub voice_commercial_fallback_count: usize,
    pub voice_lexicon_term_count: usize,
    pub voice_subtitle_span_count: usize,
    pub voice_timeline_monotonic: bool,
    pub voice_timeline_end_ms: u64,
    pub vfx_total_entries: usize,
    pub vfx_total_keyframes: usize,
    pub vfx_all_sorted_chronologically: bool,
    pub vfx_all_skip_modes_non_blocking: bool,
    pub vfx_turbo_faster_than_cinematic: bool,
    pub vfx_skip_zero_blocking_ms: bool,
    pub vfx_suite_digest: u64,
    pub pillar_digest: u64,
}

/// Structured report emitted by [`run_headless_vertical_slice`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VerticalSliceReport {
    pub schema_version: String,
    pub catalog_card_count: usize,
    pub act0_tutorial: Act0TutorialReport,
    pub commander_skirmish: CommanderSkirmishReport,
    pub roguelike_pvpve: RoguelikePvPvEReport,
    pub stage3d_theater: Stage3dTheaterReport,
    pub dormant_clinic: DormantClinicReport,
    pub universal_mtg_and_penacony: UniversalMtgPenaconyReport,
    pub pathtrace_rig_and_studio: PathTraceRigStudioReport,
    pub campaign_meta_and_production_ops: CampaignAndProductionOpsReport,
    pub beyond_arena_and_interactive_match: BeyondArenaAndMatchReport,
    pub bevy_3d_mechanics_lobby_story: Bevy3dMechanicsLobbyStoryReport,
    pub audio_voice_vfx_choreography: AudioVoiceVfxChoreographyReport,
    pub roguelike_pvpve_and_meta_progression: RoguelikePvpveAndMetaReport,
    pub card_factory_render_and_extended_qa: CardFactoryRenderAndExtendedQaReport,
    pub wgpu_bridge_ingest_and_broadcast: WgpuBridgeIngestAndBroadcastReport,
    pub playable_client_theater_and_playtest: PlayableClientTheaterAndPlaytestReport,
    pub hsr_expansion_sync_and_hud: HsrExpansionSyncAndHudReport,
    pub gpu_arena_formal_and_loom: GpuArenaFormalAndLoomReport,
    pub live_renderer_shader_lab_and_offscreen: LiveRendererShaderLabAndOffscreenReport,
    pub neural_rendering_frontier: NeuralRenderingFrontierReport,
    pub virtual_geometry_and_streaming: VirtualGeometryAndStreamingReport,
    pub solari_020_lighting: Solari020LightingReport,
    pub formal_ecs_and_gpu_swarms: FormalEcsAndGpuSwarmsReport,
    pub full_rules_playable_and_campaign: FullRulesPlayableAndCampaignReport,
    pub playable_shell_and_exact_dag: PlayableShellAndExactDagReport,
    pub interactive_playable_and_gpu_compute: InteractivePlayableAndGpuComputeReport,
    pub live_multiplayer_audio_and_fv_r3: LiveMultiplayerAudioAndFvR3Report,
    pub catalog_28k_packaging_and_runner: Catalog28kPackagingAndRunnerReport,
    pub live_ai_draft_and_ranked_ops: LiveAiDraftAndRankedOpsReport,
    pub gpu_cloth_hair_studio_and_fv4: GpuClothHairStudioAndFv4Report,
    pub full_card_commander_corpus_and_oracles: FullCardCommanderCorpusAndOraclesReport,
    pub multiplayer_pod_spatial_audio_and_replay: MultiplayerPodSpatialAudioAndReplayReport,
    pub pathtrace_tabletop_upscaler_and_vrm_summons: PathtraceTabletopUpscalerAndVrmSummonsReport,
    pub oracle_compiler_chaos_sim_and_fv5: OracleCompilerChaosSimAndFv5Report,
    pub tabletop_hud_coach_and_corpus_bridge: TabletopHudCoachAndCorpusBridgeReport,
    pub hsrmd_stage3d_audiobook_and_genre_bridge: HsrmdStage3dAudiobookAndGenreBridgeReport,
    pub holo_summon_scene11_and_board_clarity: HoloSummonScene11AndBoardClarityReport,
    pub recursive_subgames_layers_and_permutations: RecursiveSubgamesLayersAndPermutationsReport,
    pub divergent_currency_and_raccoon_betrayal: DivergentCurrencyAndRaccoonBetrayalReport,
    pub formal_ratchet_vi_triad_and_release_gate: FormalRatchetViTriadAndReleaseGateReport,
    pub multiplayer_commander_and_deckbuilder: MultiplayerCommanderAndDeckbuilderReport,
    pub story_roguelike_betrayal_and_tutorial_hub: StoryRoguelikeBetrayalAndTutorialHubReport,
    pub card_renderer_and_mechanic_explainer: CardRendererAndMechanicExplainerReport,
    pub browser_wasm_gateway_and_arena_gui: BrowserWasmGatewayAndArenaGuiReport,
    pub worktree_orchestrator_and_design_workbench: WorktreeOrchestratorAndDesignWorkbenchReport,
    pub deck_collection_upgrade_and_search: DeckCollectionUpgradeAndSearchReport,
    pub hsr_dfc_sagas_limited_and_sideboard: HsrDfcSagasLimitedAndSideboardReport,
    pub commander_politics_stack_and_board_presets: CommanderPoliticsStackAndBoardPresetsReport,
    pub matchmaker_quests_and_cosmetics: MatchmakerQuestsAndCosmeticsReport,
    pub mobile_touch_voice_emote_and_spectator_hud: MobileTouchVoiceEmoteAndSpectatorHudReport,
    pub all_pillars_passed: bool,
}

/// Telemetry captured for Pillar 40: Dedicated Multiplayer Commander Server,
/// Arena Deckbuilder UI & 13-Format Decklist Importer.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MultiplayerCommanderAndDeckbuilderReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub server_rooms_created: usize,
    pub server_pod_seats: usize,
    pub server_spectator_redaction_verified: bool,
    pub server_reconnect_catchup_verified: bool,
    pub server_replay_verified: bool,
    pub deckbuilder_catalog_card_count: usize,
    pub deckbuilder_all_checks_passed: bool,
    pub import_formats_tested: usize,
    pub import_all_roundtrips_ok: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 41: Playable HSR Story Campaign, Divergent
/// Roguelike, Trashy Raccoon 1v3 Mode, Smart Commander Bots & Interactive Tutorial.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryRoguelikeBetrayalAndTutorialHubReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub story_chapter_count: usize,
    pub story_total_cards: usize,
    pub story_validation_passed: bool,
    pub roguelike_nodes_cleared: usize,
    pub roguelike_invariants_verified: bool,
    pub raccoon_turn_one_betrayal_blocked: bool,
    pub raccoon_conserved: bool,
    pub smart_bot_personality_count: usize,
    pub tutorial_chapters_completed: usize,
    pub tutorial_completion_percent: u8,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 42: Card Renderer Core, Rich Card Text &
/// Mechanic Explainer.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardRendererAndMechanicExplainerReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub renderer_lod_count: usize,
    pub renderer_total_svg_bytes: usize,
    pub renderer_all_clean: bool,
    pub rich_text_verbose_card_fits: bool,
    pub rich_text_saga_card_fits: bool,
    pub explainer_total_mechanics: usize,
    pub explainer_rejection_code_count: usize,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 43: Browser WASM WebSocket Gateway &
/// Arena Bevy GUI Showcase.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserWasmGatewayAndArenaGuiReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub gateway_healthz_verified: bool,
    pub gateway_ws_handshake_verified: bool,
    pub gateway_efnt_relay_verified: bool,
    pub gui_solo_flow_verified: bool,
    pub gui_multiplayer_lobby_verified: bool,
    pub gui_hidden_info_isolated: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 44: Parallel Worktree Orchestrator &
/// Design Workbench.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeOrchestratorAndDesignWorkbenchReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub worktree_subcommand_count: usize,
    pub worktree_invariant_count: usize,
    pub workbench_sample_pack_count: usize,
    pub workbench_merged_card_count: usize,
    pub workbench_merge_valid: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 45: Deck Collection Manager, Deck Upgrade
/// Advisor & Card Search Filter (`ef-deck-collection-manager`,
/// `ef-deck-upgrade-advisor`, `ef-card-search-filter`).
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckCollectionUpgradeAndSearchReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub collection_deck_count: usize,
    pub collection_json_roundtrip_ok: bool,
    pub advisor_catalog_size: usize,
    pub advisor_recommendation_count: usize,
    pub search_catalog_size: usize,
    pub search_matched_count: usize,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 46: HSR DFC/Sagas Set, Draft/Sealed GUI UX
/// & Bo3 Sideboard UX (`ef-hsr-set-dfc-sagas`, `ef-draft-sealed-gui-ux`,
/// `ef-sideboard-bo3-ux`).
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsrDfcSagasLimitedAndSideboardReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub dfc_card_count: usize,
    pub dfc_pack_valid: bool,
    pub draft_seat_count: usize,
    pub draft_redaction_verified: bool,
    pub sealed_deck_legal: bool,
    pub sideboard_lurrus_still_legal: bool,
    pub sideboard_reverted_cleanly: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 47: Commander Politics HUD, Stack/Trigger UX
/// & Arena Board Presets (`ef-commander-politics-hud`, `ef-stack-trigger-ux`,
/// `ef-arena-board-presets`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderPoliticsStackAndBoardPresetsReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub politics_seat_count: u8,
    pub politics_deal_count: usize,
    pub stack_ordered_trigger_count: usize,
    pub board_preset_count: usize,
    pub board_raw_token_count: usize,
    pub board_grouped_stack_count: usize,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 48: Commander Matchmaker, Quests/Mastery Pass
/// & Cosmetics/Playmats (`ef-commander-matchmaker`, `ef-quests-mastery-pass`,
/// `ef-cosmetics-playmats`).
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchmakerQuestsAndCosmeticsReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub matchmaker_matched_pod_count: usize,
    pub matchmaker_swiss_player_count: usize,
    pub quests_mastery_level: u8,
    pub quests_roundtrip_verified: bool,
    pub cosmetics_sleeve_count: usize,
    pub cosmetics_playmat_count: usize,
    pub cosmetics_commercial_fallback_active: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 49: Mobile Touch Shell, Voice/Emote Director
/// & Live Match Spectator HUD (`ef-mobile-touch-shell`,
/// `ef-voice-emote-director`, `ef-live-match-spectator-hud`).
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobileTouchVoiceEmoteAndSpectatorHudReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub mobile_breakpoint_count: usize,
    pub mobile_json_roundtrip_ok: bool,
    pub voice_catalog_cue_count: usize,
    pub voice_covered_event_count: usize,
    pub spectator_win_prob_conserved: bool,
    pub spectator_anti_snipe_verified: bool,
    pub spectator_bookmark_count: usize,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 39: Formal Proof Ratchet VI (`FV6`),
/// Unified 3-Domain Differential Triad Harness, and End-to-End Live Release Gate
/// (`ef-formal-proofs`, `ef-loom-concurrency`, `ef-diff-triad-harness`,
/// `ef-live-release-gate`).
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormalRatchetViTriadAndReleaseGateReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub fv6_formal_kani_fv6_harness_count: usize,
    pub fv6_formal_kani_total: usize,
    pub fv6_workspace_kani_harness_count: usize,
    pub fv6_ratchet_kani_harnesses: usize,
    pub fv6_ratchet_verus_proof_fns: usize,
    pub fv6_ratchet_lean_theorems: usize,
    pub fv6_loom_total_model_count: usize,
    pub fv6_loom_total_async_future_count: usize,
    pub fv6_all_models_verified: bool,
    pub fv6_deterministic: bool,
    pub triad_all_domains_passed: bool,
    pub triad_total_regression_deltas: usize,
    pub triad_domain_count: usize,
    pub triad_render_arena_leaked_bytes: u64,
    pub triad_gameplay_total_divergences: usize,
    pub triad_gui_total_a11y_violations: usize,
    pub triad_gui_max_skip_latency_ms: u64,
    pub triad_digest: u64,
    pub triad_deterministic: bool,
    pub gate_approved: bool,
    pub gate_blocker_count: usize,
    pub gate_all_domains_passed: bool,
    pub gate_digest_verified: bool,
    pub gate_pillars: usize,
    pub gate_mcp_tools: usize,
    pub gate_ci_gates: usize,
    pub gate_kani_harnesses: usize,
    pub gate_verus_proof_fns: usize,
    pub gate_lean_theorems: usize,
    pub gate_loom_models: usize,
    pub gate_proof_escapes: usize,
    pub gate_corpus_cards_audited: usize,
    pub gate_packaging_passed: bool,
    pub gate_voice_licensing_passed: bool,
    pub gate_signature_fnv1a64_hex: String,
    pub gate_deterministic: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 38: Divergent Universe 12-Path Equation Engine,
/// Currency Wars Conserved Integer Market & Blind Auction, and Trashy Raccoon 1v3
/// Betrayal Director with 200-Raid Fairness Soak
/// (`ef-divergent-universe-equations`, `ef-currency-wars-market`,
/// `ef-raccoon-betrayal-director`).
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DivergentCurrencyAndRaccoonBetrayalReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub divergent_path_count: usize,
    pub divergent_equation_catalog_count: usize,
    pub divergent_peak_active_equations: usize,
    pub divergent_peak_expanded_equations: usize,
    pub divergent_replay_parity_verified: bool,
    pub divergent_primary_digest_hex: String,
    pub divergent_deterministic: bool,
    pub market_seat_count: usize,
    pub market_rounds_simulated: u32,
    pub market_transactions_recorded: usize,
    pub market_interest_tiers_verified: usize,
    pub market_shop_levels_verified: usize,
    pub market_cascade_merge_verified: bool,
    pub market_cascade_merge_events: usize,
    pub market_all_bonds_verified: bool,
    pub market_auction_lots_settled: usize,
    pub market_auction_tie_break_verified: bool,
    pub market_ledger_conserved_every_tx: bool,
    pub market_zero_floats_guaranteed: bool,
    pub market_report_digest: u64,
    pub market_deterministic: bool,
    pub raccoon_music_cue_count: usize,
    pub raccoon_sample_conservation_verified: bool,
    pub raccoon_sample_redaction_violations: usize,
    pub raccoon_soak_raid_count: usize,
    pub raccoon_soak_coop_wins: usize,
    pub raccoon_soak_traitor_heist_wins: usize,
    pub raccoon_soak_double_losses: usize,
    pub raccoon_soak_conservation_violations: usize,
    pub raccoon_soak_redaction_violations: usize,
    pub raccoon_fnv1a_digest: u64,
    pub raccoon_deterministic: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 37: Deep Nested CR 727 Recursive Subgame Engine,
/// Full CR 613.1-613.11 / CR 613.8 Layer Dependency Solver & Wild-Card Commander Permutation Matrix
/// (`ef-recursive-subgame-engine`, `ef-layer-dependency-solver`, `ef-commander-permutation-matrix`).
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecursiveSubgamesLayersAndPermutationsReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub subgame_max_depth_cap: usize,
    pub subgame_max_depth_reached: usize,
    pub subgame_depth_5_rejected_fail_closed: bool,
    pub subgame_all_parent_digests_exact: bool,
    pub subgame_all_commander_scopes_isolated: bool,
    pub subgame_sideboard_boundary_enforced: bool,
    pub subgame_unwound_frame_count: usize,
    pub subgame_showcase_digest: u64,
    pub subgame_deterministic: bool,
    pub layer_fixtures_run: usize,
    pub layer_total_dependency_edges: usize,
    pub layer_total_cycles_broken: usize,
    pub layer_all_invariants_passed: bool,
    pub layer_digest_hex: String,
    pub layer_deterministic: bool,
    pub perm_axes_covered: usize,
    pub perm_unordered_t2_pairs_covered: usize,
    pub perm_ordered_t2_pairs_covered: usize,
    pub perm_politics_submodes_covered: usize,
    pub perm_targeted_t3_triples_covered: usize,
    pub perm_oracle_engines_verified: usize,
    pub perm_oracle_parity_bps: u32,
    pub perm_unverified_mismatches: usize,
    pub perm_corpus_bridge_complete: bool,
    pub perm_xmage_cross_log_parity_passed: bool,
    pub perm_ratchet_passed: bool,
    pub perm_report_digest_hex: String,
    pub perm_deterministic: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 36: Holographic Summon Director, RTX 4090 Scene 11
/// Volumetric Holographic Summon Compute & Dynamic Board Clarity Governor
/// (`ef-holo-summon-director`, `ef-gpu-holo-summon-render`, `ef-board-clarity-governor`).
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HoloSummonScene11AndBoardClarityReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub director_total_entries: usize,
    pub director_tier_count: usize,
    pub director_pace_mode_count: usize,
    pub director_total_keyframes: usize,
    pub director_all_skip_modes_zero_ms: bool,
    pub director_all_safe_zones_clear: bool,
    pub director_all_budgets_within_cap: bool,
    pub director_all_final_board_digests_match: bool,
    pub director_boss_phase2_verified: bool,
    pub director_aeon_epiphany_verified: bool,
    pub director_rejected_clipping_verified: bool,
    pub director_suite_digest: u64,
    pub director_deterministic: bool,
    pub gpu_backend_kind: String,
    pub gpu_adapter_name: String,
    pub gpu_skipped_no_adapter: bool,
    pub gpu_scene11_passed: bool,
    pub gpu_scene11_psnr_db: f32,
    pub gpu_scene11_ssim: f32,
    pub gpu_scene11_holo_silhouette_pixel_count: u64,
    pub gpu_scene11_hosiery_spec_active_pixel_count: u64,
    pub gpu_scene11_hosiery_spec_masked_pixel_count: u64,
    pub gpu_scene11_foil_card_pixel_count: u64,
    pub gpu_total_nan_pixels: u64,
    pub gpu_total_leaked_bytes: u64,
    pub gpu_report_digest: u64,
    pub gpu_deterministic: bool,
    pub clarity_swarm_token_count: usize,
    pub clarity_hitbox_cluster_count: usize,
    pub clarity_hitboxes_ok: bool,
    pub clarity_color_vision_profiles_audited: usize,
    pub clarity_worst_contrast_ratio_x100: u32,
    pub clarity_contrast_halos_ok: bool,
    pub clarity_arrows_raw_count: usize,
    pub clarity_arrows_visible_count: usize,
    pub clarity_arrows_budget_cap: usize,
    pub clarity_arrows_ok: bool,
    pub clarity_silhouettes_clamped_count: usize,
    pub clarity_occlusion_ok: bool,
    pub clarity_storm_animated_duration_ms: u32,
    pub clarity_storm_skip_duration_ms: u32,
    pub clarity_storm_parity_ok: bool,
    pub clarity_upstream_gpu_swarm_peak_tokens: u32,
    pub clarity_upstream_gpu_swarm_leaked_bytes: u64,
    pub clarity_digest: u64,
    pub clarity_deterministic: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 35: Dual-Format HSR-MD Stage3D Compiler,
/// `calibre-studio` Audiobook Cast Export & Inscryption-Style 6-Node Genre Transition Bridge
/// (`ef-hsrmd-stage-compiler`, `ef-audiobook-cast-export`, `ef-inscryption-genre-bridge`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 35 JSON telemetry report."
)]
pub struct HsrmdStage3dAudiobookAndGenreBridgeReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub hsrmd_act_id: String,
    pub hsrmd_campaign_total_acts: usize,
    pub hsrmd_direction_cues_parsed: usize,
    pub hsrmd_omnivoice_tags_extracted: usize,
    pub hsrmd_boss_phase_transitions: usize,
    pub hsrmd_skip_blocking_ms: u64,
    pub hsrmd_spoiler_firewall_passed: bool,
    pub hsrmd_early_leak_blocked_fail_closed: bool,
    pub hsrmd_commercial_gate_passed: bool,
    pub hsrmd_normal_digest: u64,
    pub hsrmd_deterministic: bool,
    pub audio_narrator_voice_id: String,
    pub audio_commercial_gate_passed: bool,
    pub audio_commercial_blocked_probe_passed: bool,
    pub audio_commercial_fallback_count: usize,
    pub audio_non_commercial_cloned_count: usize,
    pub audio_pronunciation_lexicon_passed: bool,
    pub audio_sha256_nist_vectors_passed: bool,
    pub audio_manifest_sha256_commercial: String,
    pub audio_deterministic: bool,
    pub genre_total_nodes: usize,
    pub genre_live_nodes: usize,
    pub genre_legal_transition_edges: usize,
    pub genre_blocked_transition_edges: usize,
    pub genre_zero_ms_skip_verified: bool,
    pub genre_context_preserved_verified: bool,
    pub genre_rollback_verified: bool,
    pub genre_snapshot_restore_verified: bool,
    pub genre_dormant_clinic_isolated: bool,
    pub genre_roguelike_boss_defeated: bool,
    pub genre_pvpve_economy_conserved: bool,
    pub genre_report_digest: u64,
    pub genre_deterministic: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 34: Tabletop HUD UX, Progressive Tutorial Campaign
/// Coach & 5-Source Offline Corpus Ingestor Bridge
/// (`ef-tabletop-hud-ux`, `ef-tutorial-campaign-coach`, `ef-corpus-ingestor-bridge`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 34 JSON telemetry report."
)]
pub struct TabletopHudCoachAndCorpusBridgeReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub hud_token_count_tested: usize,
    pub hud_grouping_stack_count: usize,
    pub hud_grouping_sub_bucket_count: usize,
    pub hud_all_member_ids_preserved: bool,
    pub hud_autotap_life_cost: u32,
    pub hud_autotap_utility_preserved: bool,
    pub hud_autotap_override_and_undo_verified: bool,
    pub hud_stack_top_resolves_first: bool,
    pub hud_priority_holder_marked: bool,
    pub hud_telemetry_budget_ok: bool,
    pub hud_digest: u64,
    pub hud_deterministic: bool,
    pub coach_lessons_completed: usize,
    pub coach_total_steps_completed: usize,
    pub coach_overall_mastery_pct: u8,
    pub coach_hint_escalation_verified: bool,
    pub coach_undo_parity_verified: bool,
    pub coach_save_profile_verified: bool,
    pub coach_report_digest: u64,
    pub coach_deterministic: bool,
    pub corpus_sources_present: usize,
    pub corpus_passed_checks: usize,
    pub corpus_total_checks: usize,
    pub corpus_all_five_sources_verified: bool,
    pub corpus_tamper_and_network_rejected: bool,
    pub corpus_regression_rejected: bool,
    pub corpus_diff_monotonic_passed: bool,
    pub corpus_bundle_sha256: String,
    pub corpus_deterministic: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 33: Deterministic Oracle Rule Compiler, 1,000-Pod
/// Headless Multiplayer Commander Chaos Simulator & Formal Proof Ratchet V
/// (`ef-oracle-rule-compiler`, `ef-commander-chaos-simulator`, `ef-formal-proofs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 33 JSON telemetry report."
)]
pub struct OracleCompilerChaosSimAndFv5Report {
    pub status: PillarStatus,
    pub passed: bool,
    pub oracle_total_cards: usize,
    pub oracle_total_clauses: usize,
    pub oracle_compiled_bps: u32,
    pub oracle_clause_compiled_bps: u32,
    pub oracle_showcase_clean_count: usize,
    pub oracle_digest_hex: String,
    pub oracle_deterministic: bool,
    pub chaos_total_pods: usize,
    pub chaos_pods_4p: usize,
    pub chaos_pods_5p: usize,
    pub chaos_pods_6p: usize,
    pub chaos_total_violations: usize,
    pub chaos_all_bridges_ok: bool,
    pub chaos_report_digest: u64,
    pub chaos_deterministic: bool,
    pub fv5_formal_kani_harness_count: usize,
    pub fv5_ratchet_kani_harnesses: usize,
    pub fv5_ratchet_verus_proof_fns: usize,
    pub fv5_ratchet_lean_theorems: usize,
    pub fv5_all_models_verified: bool,
    pub fv5_deterministic: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 32: RTX 4090 / CPU fallback Scenes 9 & 10 Path-Traced
/// Tabletop & Hosiery Optics II, Vendor-Agnostic Upscaler/Frame-Generation Bridge &
/// VRM Summon Rig Bridge (`ef-gpu-pathtrace-tabletop`, `ef-upscaler-framegen-bridge`,
/// `ef-vrm-summon-rig-bridge`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 32 JSON telemetry report."
)]
pub struct PathtraceTabletopUpscalerAndVrmSummonsReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub pathtrace_backend_kind: String,
    pub pathtrace_adapter_name: String,
    pub pathtrace_skipped_no_adapter: bool,
    pub scene9_passed: bool,
    pub scene9_psnr_db: f32,
    pub scene9_solari_foil_psr_routed: bool,
    pub scene10_passed: bool,
    pub scene10_psnr_db: f32,
    pub scene10_solari_hosiery_psr_routed: bool,
    pub scene10_spec_masked_out_pixel_count: u64,
    pub pathtrace_total_nan_pixels: u64,
    pub pathtrace_total_leaked_bytes: u64,
    pub pathtrace_report_digest: u64,
    pub pathtrace_deterministic: bool,
    pub upscaler_all_budgets_ok: bool,
    pub upscaler_capability_matrix_count: usize,
    pub upscaler_desktop_backend: String,
    pub upscaler_mobile_fallback_applied: bool,
    pub upscaler_webgpu_fallback_applied: bool,
    pub upscaler_desktop_jitter_phases: u32,
    pub upscaler_dlss_rr_restir_enabled: bool,
    pub upscaler_neural_dvsm_kv_cache_bytes: usize,
    pub upscaler_virtual_geometry_page_bytes: u64,
    pub upscaler_report_digest: u64,
    pub upscaler_deterministic: bool,
    pub vrm_all_invariants_passed: bool,
    pub vrm_binding_count: usize,
    pub vrm_spring_chain_count: usize,
    pub vrm_spring_node_count: usize,
    pub vrm_collider_capsule_count: usize,
    pub vrm_hair_sim_all_finite: bool,
    pub vrm_hosiery_preset_count: usize,
    pub vrm_card_foil_finish_count: usize,
    pub vrm_choreography_plan_count: usize,
    pub vrm_total_emitted_events: usize,
    pub vrm_all_skip_modes_zero_ms: bool,
    pub vrm_digest: u64,
    pub vrm_deterministic: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 31: Authoritative 4-6p Commander Pod Server,
/// 3D VBAP/ITD Spatial Audio Director & Versioned Replay Theater Format
/// (`ef-multiplayer-pod-server`, `ef-spatial-audio-director`, `ef-replay-theater-format`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 31 JSON telemetry report."
)]
pub struct MultiplayerPodSpatialAudioAndReplayReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub pod_count: usize,
    pub pod_4p_framed_packets: usize,
    pub pod_4p_framed_bytes: usize,
    pub pod_catchup_verified: bool,
    pub pod_grace_expiry_verified: bool,
    pub pod_malformed_token_rejected: bool,
    pub pod_auto_pass_verified: bool,
    pub pod_elimination_verified: bool,
    pub pod_pause_verified: bool,
    pub pod_zero_hidden_info_leaks: bool,
    pub pod_spectator_redaction_verified: bool,
    pub pod_politics_and_duel_bridged: bool,
    pub pod_directory_audit_digest: u64,
    pub pod_deterministic: bool,
    pub audio_all_invariants_passed: bool,
    pub audio_invariant_check_count: usize,
    pub audio_fallback_count: usize,
    pub audio_ducking_db_min: f32,
    pub audio_stereo_wav_byte_count: usize,
    pub audio_stereo_wav_sample_rate_hz: u32,
    pub audio_stereo_clipped_samples: usize,
    pub audio_surround_clipped_samples: usize,
    pub audio_nan_or_inf_samples: usize,
    pub audio_spatial_digest: u64,
    pub audio_deterministic: bool,
    pub replay_archive_id: String,
    pub replay_schema_version: u16,
    pub replay_frame_count: usize,
    pub replay_keyframe_count: usize,
    pub replay_encoded_bytes: usize,
    pub replay_round_trip_verified: bool,
    pub replay_corruption_rejected: bool,
    pub replay_forward_schema_rejected: bool,
    pub replay_backward_schema_rejected: bool,
    pub replay_seek_parity_verified: bool,
    pub replay_ticks_verified: usize,
    pub replay_max_keyframe_probes: usize,
    pub replay_avg_deltas_replayed_on_seek_milli: u64,
    pub replay_spectator_redaction_verified: bool,
    pub replay_seat_redaction_verified: bool,
    pub replay_judge_audit_verified: bool,
    pub replay_broadcast_frames_bridged: usize,
    pub replay_playback_normal_ms: u64,
    pub replay_playback_turbo_ms: u64,
    pub replay_playback_skip_ms: u64,
    pub replay_deterministic_digest: u64,
    pub replay_deterministic: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 30: Full-Card Commander Corpus, Deck Harvester &
/// XMage/Log Differential Oracles (`ef-commander-deck-harvester`, `ef-xmage-log-oracle`,
/// `ef-commander-full-corpus`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 30 JSON telemetry report."
)]
pub struct FullCardCommanderCorpusAndOraclesReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub harvester_decks_harvested: usize,
    pub harvester_sources_covered: usize,
    pub harvester_spellbook_variants_loaded: usize,
    pub harvester_total_combos_linked: usize,
    pub harvester_total_cards_bridged: usize,
    pub harvester_report_provenance_sha: String,
    pub harvester_deterministic: bool,
    pub oracle_fixtures_parsed: usize,
    pub oracle_total_events: usize,
    pub oracle_total_assertions: usize,
    pub oracle_xmage_scenarios_transpiled: usize,
    pub oracle_cross_log_parity_passed: bool,
    pub oracle_divergence_detection_verified: bool,
    pub oracle_report_digest: u64,
    pub oracle_deterministic: bool,
    pub corpus_total_catalog_cards: usize,
    pub corpus_total_unique_cards_covered: usize,
    pub corpus_unique_coverage_bps: u32,
    pub corpus_pods_generated: usize,
    pub corpus_singleton_violations: usize,
    pub corpus_color_identity_violations: usize,
    pub corpus_deck_size_violations: usize,
    pub corpus_pod_seat_violations: usize,
    pub corpus_uncovered_outliers: usize,
    pub corpus_layouts_covered: usize,
    pub corpus_families_covered: usize,
    pub corpus_pairwise_cases_generated: usize,
    pub corpus_pairwise_pairs_covered: usize,
    pub corpus_pairwise_pairs_total: usize,
    pub corpus_pairwise_coverage_bps: u32,
    pub corpus_ratchet_passed: bool,
    pub corpus_report_digest_hex: String,
    pub corpus_deterministic: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 29: RTX 4090 / CPU Fallback Cloth & Hair Compute,
/// Asset Studio CLI Bridge & Formal Proof Ratchet IV (`ef-gpu-cloth-hair-compute`,
/// `ef-studio-cli-bridge`, `ef-formal-proofs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 29 JSON telemetry report."
)]
pub struct GpuClothHairStudioAndFv4Report {
    pub status: PillarStatus,
    pub passed: bool,
    pub gpu_backend_kind: String,
    pub gpu_adapter_name: String,
    pub gpu_skipped_no_adapter: bool,
    pub gpu_shader_count: usize,
    pub gpu_shaders_all_valid: bool,
    pub gpu_scene7_passed: bool,
    pub gpu_scene7_vertices: u32,
    pub gpu_scene7_frames: u32,
    pub gpu_scene8_passed: bool,
    pub gpu_scene8_total_nodes: u32,
    pub gpu_scene8_frames: u32,
    pub gpu_total_non_finite_count: u32,
    pub gpu_total_leaked_bytes: u64,
    pub gpu_deterministic: bool,
    pub studio_subcommand_count: usize,
    pub studio_bridged_crate_count: usize,
    pub studio_scene_valid: bool,
    pub studio_rig_valid: bool,
    pub studio_cards_checked: usize,
    pub studio_baked_artifact_count: usize,
    pub studio_total_baked_bytes: u64,
    pub studio_vfx_all_skip_non_blocking: bool,
    pub studio_commercial_unbacked_blocked: bool,
    pub studio_commercial_resolved_passed: bool,
    pub studio_workflow_stages_completed: usize,
    pub studio_workflow_verified_pass: bool,
    pub studio_deterministic: bool,
    pub fv4_formal_kani_harness_count: usize,
    pub fv4_ratchet_kani_harnesses: usize,
    pub fv4_ratchet_verus_proof_fns: usize,
    pub fv4_ratchet_lean_theorems: usize,
    pub fv4_all_models_verified: bool,
    pub gpu_report_digest: u64,
    pub studio_workflow_manifest_digest: u64,
    pub formal_report_digest: u64,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 28: Live AI Director, 8-Player Booster Draft / 6-Pack Sealed
/// Pool & Ranked Season Ops (`ef-live-ai-director`, `ef-draft-sealed-engine`,
/// `ef-ranked-season-ops`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 28 JSON telemetry report."
)]
pub struct LiveAiDraftAndRankedOpsReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub ai_tiers_evaluated: usize,
    pub ai_budgets_respected: bool,
    pub ai_total_nodes_expanded: usize,
    pub ai_interactive_actions_applied: usize,
    pub ai_playtest_pods_played: usize,
    pub ai_deterministic: bool,
    pub draft_total_pod_cards: usize,
    pub draft_seat_count: usize,
    pub draft_unique_uid_count: usize,
    pub draft_duplicate_uid_count: usize,
    pub draft_all_seats_legal: bool,
    pub sealed_pack_count: usize,
    pub sealed_pool_size: usize,
    pub sealed_deck_size: usize,
    pub sealed_deck_legal: bool,
    pub hsr_planar_draft_cards: usize,
    pub hsr_planar_all_legal: bool,
    pub draft_deterministic: bool,
    pub ranked_matches_1v1_simulated: u32,
    pub ranked_commander_zero_sum_total: i32,
    pub ranked_promotion_shield_verified: bool,
    pub ranked_reward_shards_first_claim: u32,
    pub ranked_reward_shards_duplicate_claim: u32,
    pub ranked_queue_matches_formed: usize,
    pub ranked_telemetry_healthy: bool,
    pub ranked_deterministic: bool,
    pub ai_report_digest: u64,
    pub draft_report_hash: u64,
    pub ranked_report_digest: u64,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 27: 28,000-Card Catalog Scale Audit, 4-Platform Release
/// Packager & Desktop/Wasm Runner (`ef-mtg-catalog-scale`, `ef-release-packager`,
/// `ef-desktop-wasm-runner`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 27 JSON telemetry report."
)]
pub struct Catalog28kPackagingAndRunnerReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub catalog_total_cards_audited: usize,
    pub catalog_layouts_covered: usize,
    pub catalog_families_covered: usize,
    pub catalog_clean_parse_bps: u32,
    pub catalog_synthesized_bps: u32,
    pub catalog_ratchet_passed: bool,
    pub catalog_deterministic: bool,
    pub packager_platform_count: usize,
    pub packager_sbom_component_count: usize,
    pub packager_sbom_compliant: bool,
    pub packager_nist_sha256_vectors_ok: bool,
    pub packager_wasm_mount_path: String,
    pub packager_deterministic: bool,
    pub runner_profiles_exercised: usize,
    pub runner_invalid_flag_rejected: bool,
    pub runner_unsafe_subpath_rejected: bool,
    pub runner_oversized_resolution_rejected: bool,
    pub runner_excessive_frame_budget_rejected: bool,
    pub runner_nonzero_skip_rejected: bool,
    pub runner_deterministic: bool,
    pub catalog_audit_digest_hex: String,
    pub packager_report_sha256: String,
    pub runner_report_digest: u64,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 26: Live Multiplayer Transport, Offline Audio Playback Bridge
/// & Formal Proof Ratchet III (`ef-net-transport`, `ef-audio-playback-bridge`, `ef-formal-proofs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 26 JSON telemetry report."
)]
pub struct LiveMultiplayerAudioAndFvR3Report {
    pub status: PillarStatus,
    pub passed: bool,
    pub net_protocol_version: u16,
    pub net_commander_players: usize,
    pub net_commander_converged_zero_leaks: bool,
    pub net_pvpve_zero_hidden_info_leaks: bool,
    pub net_pvpve_economy_conserved: bool,
    pub net_reconnect_exact_digest_parity: bool,
    pub net_chaos_seeds_run: usize,
    pub net_chaos_all_converged: bool,
    pub net_deterministic: bool,
    pub audio_wav_byte_count: usize,
    pub audio_wav_sample_rate_hz: u32,
    pub audio_wav_channels: u16,
    pub audio_wav_bits_per_sample: u16,
    pub audio_fallback_count: usize,
    pub audio_clipped_samples: usize,
    pub audio_nan_or_inf_samples: usize,
    pub audio_all_invariants_passed: bool,
    pub audio_deterministic: bool,
    pub fv3_formal_kani_harness_count: usize,
    pub fv3_workspace_kani_harness_count: usize,
    pub fv3_verus_proof_fn_count: usize,
    pub fv3_verus_vc_count: usize,
    pub fv3_lean_theorem_count: usize,
    pub net_report_digest: u64,
    pub audio_timeline_digest: u64,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 25: Interactive Playable Build, Live Window Bridge
/// & 6-Scene GPU Offscreen Compute (`ef-interactive-duel`, `ef-live-window-bridge`,
/// `ef-gpu-offscreen`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 25 JSON telemetry report."
)]
pub struct InteractivePlayableAndGpuComputeReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub duel_modes_exercised: usize,
    pub duel_guidance_toggle_verified: bool,
    pub duel_all_replays_deterministic: bool,
    pub duel_all_saves_verified: bool,
    pub duel_adapter_modes_verified: usize,
    pub bridge_frames_executed: u64,
    pub bridge_exercised_device_count: usize,
    pub bridge_instant_skip_count: u64,
    pub bridge_max_skip_latency_ms: u64,
    pub bridge_keyboard_parity_ok: bool,
    pub bridge_tabletop_plugin_mounted: bool,
    pub bridge_renderer_plugin_mounted: bool,
    pub bridge_renderer_swaps: u64,
    pub bridge_deterministic: bool,
    pub gpu_backend_kind: String,
    pub gpu_total_scene_count: usize,
    pub gpu_scene5_entity_count: u32,
    pub gpu_scene5_frame_stat_bytes: usize,
    pub gpu_scene5_passed: bool,
    pub gpu_scene6_passed: bool,
    pub gpu_total_arena_live_bytes_after_free: u64,
    pub bridge_report_digest: u64,
    pub gpu_suite_digest: u64,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 24: Playable Shell, Exact CR 616 Replacement DAG Solver
/// & G35 Formal Expansion (`ef-playable-shell`, `ef-mtg-subgames`, `ef-formal-proofs`,
/// `ef-loom-concurrency`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 24 JSON telemetry report."
)]
pub struct PlayableShellAndExactDagReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub shell_save_schema_version: u32,
    pub shell_save_corruption_recovered: bool,
    pub shell_oversized_payload_rejected: bool,
    pub shell_schema_mismatch_rejected: bool,
    pub shell_keyboard_parity_ok: bool,
    pub shell_instant_skip_zero_ms: bool,
    pub shell_desktop_budget_ok: bool,
    pub shell_mobile_webgpu_budget_ok: bool,
    pub shell_launched_mode_count: usize,
    pub shell_meta_save_verified: bool,
    pub shell_theater_spoiler_block_verified: bool,
    pub shell_deterministic: bool,
    pub exact_dag_amount_3_max: Option<u32>,
    pub exact_dag_amount_3_min: Option<u32>,
    pub exact_dag_amount_1_max: Option<u32>,
    pub exact_dag_amount_1_min: Option<u32>,
    pub exact_dag_deterministic: bool,
    pub formal_kani_harness_count: usize,
    pub loom_model_count: usize,
    pub loom_async_future_count: usize,
    pub shell_report_digest: u64,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 23: Full Rules Parity, Playable Arena Slice & Complete
/// HSR Story Campaign (`ef-mtg-full-rules-audit`, `ef-arena-playable-slice`,
/// `ef-hsr-story-campaign-complete`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 23 JSON telemetry report."
)]
pub struct FullRulesPlayableAndCampaignReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub rules_layers_and_replacements_passed: bool,
    pub rules_subgames_passed: bool,
    pub rules_fixtures_total: usize,
    pub rules_fixtures_passed: usize,
    pub rules_deterministic: bool,
    pub slice_tutorial_complete: bool,
    pub slice_all_client_modes_verified: bool,
    pub slice_rematch_reset_distinct: bool,
    pub slice_seeded_tokens: u32,
    pub slice_wcag_profiles_passed: bool,
    pub slice_cpu_overhead_under_5pct: bool,
    pub slice_frame_stat_record_bytes: usize,
    pub slice_arena_leaked_bytes: u64,
    pub slice_schedules_conflict_free: bool,
    pub slice_hazard_detector_verified: bool,
    pub slice_deterministic: bool,
    pub campaign_main_books: usize,
    pub campaign_novellas: usize,
    pub campaign_main_acts: usize,
    pub campaign_novella_acts: usize,
    pub campaign_total_acts: usize,
    pub campaign_total_cards: usize,
    pub campaign_acts_completed: usize,
    pub campaign_spoiler_firewall_passed: bool,
    pub campaign_spoiler_firewall_violations: usize,
    pub campaign_commercial_gate_passed: bool,
    pub campaign_unbacked_clone_blocked_fail_closed: bool,
    pub campaign_all_boss_skip_modes_zero_ms: bool,
    pub campaign_theater_baseline_ok: bool,
    pub campaign_all_boss_phase_two_music_wired: bool,
    pub campaign_deterministic: bool,
    pub rules_audit_checksum: u64,
    pub slice_report_digest: u64,
    pub campaign_digest: u64,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 22: Formal ECS Verification & GPU-Resident Sub-ECS Swarms
/// (`ef-ecs-verifier`, `ef-gpu-ecs-swarms`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 22 JSON telemetry report."
)]
pub struct FormalEcsAndGpuSwarmsReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub ecs_all_production_audits_sound: bool,
    pub ecs_residual_detector_verified: bool,
    pub ecs_render_graph_systems: usize,
    pub ecs_live_client_loop_systems: usize,
    pub ecs_remaining_dirty_markers: usize,
    pub ecs_deterministic: bool,
    pub swarm_soak_frames: u32,
    pub swarm_peak_tokens: u32,
    pub swarm_peak_vfx_particles: u32,
    pub swarm_compaction_cycles: u32,
    pub swarm_sync_barrier_count: u32,
    pub swarm_max_cpu_overhead_bps: u32,
    pub swarm_cpu_overhead_under_5pct: bool,
    pub swarm_frame_stat_record_bytes: usize,
    pub swarm_bulk_readback_calls: u64,
    pub swarm_arena_conservation_ok: bool,
    pub swarm_arena_leaked_bytes: u64,
    pub swarm_deterministic: bool,
    pub ecs_report_digest: u64,
    pub swarm_report_digest: u64,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 21: Solari 0.20 Lighting & PSR (`ef-solari-lighting`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 21 JSON telemetry report."
)]
pub struct Solari020LightingReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub upstream_bevy_light_reused: bool,
    pub desktop_default_policy: String,
    pub desktop_many_light_policy: String,
    pub webgpu_policy: String,
    pub spatial_radius_halving_banned: bool,
    pub dielectric_specular_boost_verified: bool,
    pub dual_tlas_swapped_cleanly: bool,
    pub dual_tlas_zero_leak: bool,
    pub dual_tlas_conservation_ok: bool,
    pub dual_tlas_hook_count: usize,
    pub psr_rule_count: usize,
    pub hosiery_psr_rule_count: usize,
    pub arena_cdfs_verified: usize,
    pub vrpt_exact_conservation_ok: bool,
    pub vrpt_total_allocated_rays: u64,
    pub vrpt_hero_to_smooth_ratio: f32,
    pub vrpt_visible_skinned_clusters: usize,
    pub showcase_deterministic: bool,
    pub report_digest: u64,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 20: Virtual Geometry & Asset Streaming
/// (`ef-virtual-geometry`, `ef-asset-streaming`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 20 JSON telemetry report."
)]
pub struct VirtualGeometryAndStreamingReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub dag_cluster_count: usize,
    pub dag_level_count: u32,
    pub leaf_triangle_count: u64,
    pub dag_digest: u64,
    pub uncut_cluster_count: usize,
    pub visible_cluster_count: usize,
    pub max_selected_sse_px: f32,
    pub skinned_max_bones_used: usize,
    pub skinned_envelopes_sound: bool,
    pub far_field_kv_cache_bytes: usize,
    pub cluster_page_bytes: u64,
    pub pool_conservation_ok: bool,
    pub pool_total_bytes: u64,
    pub pool_resident_pages: usize,
    pub backend_count: usize,
    pub aniso_16x_border_valid: bool,
    pub decoded_feedback_pages: usize,
    pub desktop_upload_cap_bytes: u64,
    pub desktop_uploaded_bytes: u64,
    pub mobile_webgpu_upload_cap_bytes: u64,
    pub mobile_webgpu_uploaded_bytes: u64,
    pub archive_verified_pages: u64,
    pub eviction_safety_verified: bool,
    pub fv_hooks_all_passed: bool,
    pub vgeom_deterministic: bool,
    pub streaming_deterministic: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 19: Neural Rendering Frontier (`TTB-DVSM`,
/// *DiffusionRenderer*, LSS primitives, `8DNA` coop-vec BRDF MLP & multi-layer reservoir splatting).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 19 JSON telemetry report."
)]
pub struct NeuralRenderingFrontierReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub dvsm_kv_cache_bytes: usize,
    pub dvsm_flops_per_ray: usize,
    pub dvsm_deterministic: bool,
    pub diffusion_channel_count: usize,
    pub diffusion_relight_pass_count: usize,
    pub diffusion_manifest_digest: u64,
    pub diffusion_deterministic: bool,
    pub lss_segment_count: usize,
    pub lss_hit_detected: bool,
    pub coop_vec_tile_width: usize,
    pub coop_vec_brdf_rgb: [f32; 3],
    pub all_materials_bounded: bool,
    pub reservoir_fg_disoccluded: bool,
    pub reservoir_bg_disoccluded: bool,
    pub reservoir_ok: bool,
    pub showcase_deterministic: bool,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 18: WGSL Shader Lab, Bevy 0.20.1 RenderGraph/RTXDI 3.0 & Offscreen GPU Capture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 18 JSON telemetry report."
)]
pub struct LiveRendererShaderLabAndOffscreenReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub shader_total_count: usize,
    pub shader_existing_count: usize,
    pub shader_lab_count: usize,
    pub shader_all_valid: bool,
    pub shader_hosiery_uniform_bytes: Option<u32>,
    pub shader_hosiery_layout_matches_bridge: bool,
    pub shader_unified_reservoir_bytes: Option<u32>,
    pub shader_unified_reservoir_matches_64b: bool,
    pub shader_deterministic: bool,
    pub shader_suite_digest: u64,
    pub renderer_node_count: usize,
    pub renderer_warmup_frames: usize,
    pub renderer_measured_frames: usize,
    pub renderer_zero_capacity_growth: bool,
    pub renderer_arena_audit_passed: bool,
    pub renderer_all_passes_passed: bool,
    pub renderer_reconnection_mode: String,
    pub renderer_unified_di_gi_reservoir: bool,
    pub renderer_reciprocal_neighbor_pairing: bool,
    pub renderer_dlss_rr_auto_decorrelation: bool,
    pub renderer_hosiery_block_size_bytes: usize,
    pub renderer_deterministic: bool,
    pub renderer_report_digest: u64,
    pub offscreen_backend_kind: String,
    pub offscreen_adapter_name: String,
    pub offscreen_width: u32,
    pub offscreen_height: u32,
    pub offscreen_scene_count: usize,
    pub offscreen_total_leaked_bytes: u64,
    pub offscreen_all_passed: bool,
    pub offscreen_suite_digest: u64,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 17: GPU Arena Lifecycle, Formal Invariant Suite & Loom Concurrency Audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 17 JSON telemetry report."
)]
pub struct GpuArenaFormalAndLoomReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub gpu_platform_count: usize,
    pub gpu_all_platforms_budget_ok: bool,
    pub gpu_hosiery_block_size_bytes: usize,
    pub gpu_hosiery_aligned_16b: bool,
    pub gpu_hosiery_padding_zeroed: bool,
    pub gpu_soak_frame_count: u32,
    pub gpu_soak_high_water_growth_bytes: u64,
    pub gpu_soak_end_live_bytes: u64,
    pub gpu_soak_zero_leak_verified: bool,
    pub gpu_deterministic: bool,
    pub gpu_report_digest: u64,
    pub formal_passed_count: usize,
    pub formal_total_count: usize,
    pub formal_kani_harness_count: usize,
    pub formal_all_models_verified: bool,
    pub formal_deterministic: bool,
    pub formal_report_digest: u64,
    pub loom_model_count: usize,
    pub loom_async_future_count: usize,
    pub loom_unsafe_blocks: usize,
    pub loom_all_invariants_passed: bool,
    pub loom_gpu_in_flight_permits: usize,
    pub loom_asset_stale_rejections: u64,
    pub loom_ui_transitions_rolled_back: u64,
    pub loom_deterministic: bool,
    pub loom_digest: u64,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 16: HSR Planar Expansion, Net Session Sync & Arena Telemetry HUD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 16 JSON telemetry report."
)]
pub struct HsrExpansionSyncAndHudReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub expansion_card_count: usize,
    pub expansion_base_catalog_count: usize,
    pub expansion_combined_unique_count: usize,
    pub expansion_duplicate_id_count: usize,
    pub expansion_all_sets_exact: bool,
    pub expansion_spoiler_firewall_clean: bool,
    pub expansion_all_oracle_compiled_ok: bool,
    pub expansion_factory_outlier_count: usize,
    pub expansion_factory_health_ok: bool,
    pub expansion_deterministic: bool,
    pub expansion_catalog_hash: u64,
    pub sync_player_count: usize,
    pub sync_spectator_count: usize,
    pub sync_final_seq: u64,
    pub sync_per_seat_redacted: bool,
    pub sync_zero_opponent_leaks: bool,
    pub sync_spectator_delay_gated: bool,
    pub sync_monotonic_seq: bool,
    pub sync_reconnect_converged: bool,
    pub sync_desync_recovered: bool,
    pub sync_deterministic: bool,
    pub sync_report_digest: u64,
    pub hud_profiles_checked: usize,
    pub hud_all_profiles_wcag_ok: bool,
    pub hud_all_profiles_glyphs_unique: bool,
    pub hud_global_min_contrast_x100: u32,
    pub hud_token_count: u32,
    pub hud_estimated_draw_calls: u32,
    pub hud_draw_call_budget: u32,
    pub hud_lod_budget_ok: bool,
    pub hud_ecs_budget_ok: bool,
    pub hud_hesitation_hints_count: usize,
    pub hud_narration_event_count: usize,
    pub hud_deterministic: bool,
    pub hud_digest: u64,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 15: Live Client Loop, Stage3D Theater Player & 4p Commander AI Playtest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 15 JSON telemetry report."
)]
pub struct PlayableClientTheaterAndPlaytestReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub client_screens_visited: usize,
    pub client_expected_screens: usize,
    pub client_total_frames: u64,
    pub client_pause_resume_verified: bool,
    pub client_disconnect_reconnect_verified: bool,
    pub client_all_modes_verified: bool,
    pub client_smoke_all_verified: bool,
    pub client_deterministic: bool,
    pub client_final_digest: u64,
    pub theater_frame_count: usize,
    pub theater_camera_shots_count: usize,
    pub theater_all_frames_spoiler_safe: bool,
    pub theater_commercial_gate_passed: bool,
    pub theater_commercial_fallback_count: usize,
    pub theater_skip_duration_ms: u64,
    pub theater_skip_blocking_ms: u64,
    pub theater_boss_phase_music_visited: bool,
    pub theater_deterministic: bool,
    pub theater_playback_digest: u64,
    pub playtest_pods_played: usize,
    pub playtest_winners_decided: usize,
    pub playtest_loop_draws: usize,
    pub playtest_win_rate_bps_sum: u32,
    pub playtest_bps_conserved: bool,
    pub playtest_hidden_info_leaks: usize,
    pub playtest_replay_determinism_ok: bool,
    pub playtest_deterministic: bool,
    pub playtest_report_digest: u64,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 14: Pass-Descriptor Bridge, Resumable Multi-Set Ingest & Spectator Broadcast.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 14 JSON telemetry report."
)]
pub struct WgpuBridgeIngestAndBroadcastReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub bridge_desktop_passes: usize,
    pub bridge_mobile_passes: usize,
    pub bridge_webgpu_passes: usize,
    pub bridge_all_webgpu_checks_passed: bool,
    pub bridge_webgpu_zero_accel_structs: bool,
    pub bridge_hosiery_uniform_bytes: usize,
    pub bridge_hosiery_uniform_aligned_16b: bool,
    pub bridge_hosiery_uniform_count: usize,
    pub bridge_deterministic: bool,
    pub bridge_report_digest: u64,
    pub ingest_completed_sets: usize,
    pub ingest_total_sets: usize,
    pub ingest_total_cards_processed: usize,
    pub ingest_aggregate_coverage_pct: f64,
    pub ingest_lfs_delta_verified: bool,
    pub ingest_lfs_unchanged_oids: usize,
    pub ingest_deterministic: bool,
    pub ingest_report_hash: u64,
    pub broadcast_delay_ticks: u32,
    pub broadcast_frames_rendered: usize,
    pub broadcast_redaction_gate_verified: bool,
    pub broadcast_caster_reveal_verified: bool,
    pub broadcast_zero_live_leak_verified: bool,
    pub broadcast_win_prob_sample_count: usize,
    pub broadcast_win_prob_total_bps: u16,
    pub broadcast_win_prob_balanced: bool,
    pub broadcast_clip_bookmark_count: usize,
    pub broadcast_deterministic: bool,
    pub broadcast_digest: u64,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 13: Universal Card Factory, Multi-Platform Render Viewport Plan & Extended QA Soak.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 13 JSON telemetry report."
)]
pub struct CardFactoryRenderAndExtendedQaReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub card_factory_total_cards: usize,
    pub card_factory_covered_families: usize,
    pub card_factory_full_coverage_count: usize,
    pub card_factory_partial_coverage_count: usize,
    pub card_factory_outlier_count: usize,
    pub card_factory_outlier_tasks: usize,
    pub card_factory_engine_health_ok: bool,
    pub card_factory_deterministic: bool,
    pub card_factory_report_hash: u64,
    pub render_all_budgets_ok: bool,
    pub render_hosiery_shader_valid: bool,
    pub render_desktop_passes: usize,
    pub render_mobile_passes: usize,
    pub render_webgpu_passes: usize,
    pub render_desktop_hosiery_active: bool,
    pub render_plans_digest: u64,
    pub render_deterministic: bool,
    pub soak_total_axes: usize,
    pub soak_passed_axes: usize,
    pub soak_total_violations: usize,
    pub soak_all_passed: bool,
    pub soak_digest: u64,
    pub scorecard_game_crates_count: usize,
    pub scorecard_overall_score_pct: f64,
    pub scorecard_ready_for_playtest: bool,
    pub scorecard_blocking_issues_count: usize,
    pub pillar_digest: u64,
}

/// Telemetry captured for Pillar 12: Roguelike Run Engine, PvPvE Betrayal & Meta-Progression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent verification flags serialized in the Pillar 12 JSON telemetry report."
)]
pub struct RoguelikePvpveAndMetaReport {
    pub status: PillarStatus,
    pub passed: bool,
    pub roguelike_seed: u64,
    pub roguelike_total_layers: usize,
    pub roguelike_nodes_cleared: usize,
    pub roguelike_boss_defeated: bool,
    pub roguelike_score: u64,
    pub roguelike_replay_digest: u64,
    pub roguelike_deterministic: bool,
    pub daily_seed_verified: bool,
    pub daily_rejects_bad_logs: bool,
    pub pvpve_branches_verified: usize,
    pub pvpve_economy_conserved_all: bool,
    pub pvpve_deterministic: bool,
    pub meta_final_tier: RankTier,
    pub meta_mythic_percent: Option<u8>,
    pub meta_max_ascension_unlocked: u8,
    pub meta_unlocked_cosmetics_count: usize,
    pub meta_wildcard_total: u32,
    pub meta_save_schema_version: u32,
    pub meta_save_digest: u64,
    pub meta_save_roundtrip_verified: bool,
    pub meta_deterministic: bool,
    pub pillar_digest: u64,
}
