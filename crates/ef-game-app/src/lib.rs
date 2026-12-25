//! Runnable Elysian Fields headless vertical-slice orchestration library.
//!
//! Unites all five vertical-slice pillars on top of Bevy `0.20.1`, Avian `0.8`,
//! `bevy_replicon 0.45`, and `AccessKit 0.24.1` without requiring a GPU or window:
//! 1. Act 0 Herta Space Station guided tutorial (`ef-game-shell`, `ef-arena-ux`,
//!    `ef-tabletop-3d`, `ef-vfx-summon`)
//! 2. 4-player Commander skirmish with fog-of-war redaction (`ef-net-commander`,
//!    `ef-mtg-politics`, `ef-mtg-rules`)
//! 3. Plane 1 Divergent Universe + Currency Wars + Trashy Raccoon PvPvE
//!    (`ef-roguelike-core`, `ef-currency-wars`, `ef-roguelike-pvpve`)
//! 4. Stage3D animated play theater with VRM pose mapping and loopback Voicebox
//!    cue validation (`ef-stage3d-core`, `ef-vrm-stage`)
//! 5. Dormant clinic cartridge isolation and AccessKit region verification
//!    (`ef-game-shell`, `accesskit`)

use std::collections::BTreeSet;

use accesskit::Role;
use avian3d::prelude::{Collider, RigidBody};
use bevy::a11y::AccessibilityNode;
use bevy::prelude::{Quat, State, Transform, Vec3, With};
use ef_arena_ux::{ManaSourceSpec, SourcePriority, auto_tap_for_cost};
use ef_currency_wars::{
    BondBreakpoint, CurrencyBoard, EconomyWallet, EquipmentComponent, OfferState, RoundOutcome,
    ShopOffer, StarRank, UnitPosition, default_unit_pool, evaluate_bonds, synthesize,
};
use ef_game_shell::{
    ActiveModeSummary, DORMANT_CLINIC_STATUS_NOTE, GameModeState, HsrCatalogResource,
    RulesEngineResource, ShellCommand, ShellErrorLog, ShellRootNode, TutorialDirectorResource,
    build_headless_shell_app,
};
use ef_hsr_sets::{BossPhaseSaga, BossPhaseSpec, ElementalType, PathIdentity};
use ef_mtg_politics::RedactedZoneView;
use ef_mtg_rules::{
    CardDefId, CardKind, Color, ColorIdentity, CommanderStatus, FormatRules, GameAction,
    GameEngine, ManaCost, ManaSymbol, ObjectId, ObjectMetadata, PlayerId, SpellTiming,
    SummoningSickness, TapState, TargetRequirement, ZoneKind,
};
use ef_mtg_tutorial::GuidanceLevel;
use ef_net_commander::{
    AuthoritativeServerState, CommanderNetCommand, NetCommandError, PublicTableEntity,
    PublicTableState, SeatPrivateSnapshot, build_headless_net_app,
};
use ef_roguelike_core::{ExpeditionMode, RoguelikeRunState, ThresholdProtocol};
use ef_roguelike_pvpve::{
    BETRAYAL_STINGER_CUE, BetrayalLobbyRule, BetrayalMode, DEFAULT_EXTRACTION_STASH_TARGET,
    PvPvERaidState, RaccoonAction, RedactedAllegianceView, redact_pvpve_for_seat,
};
use ef_stage3d_core::{CameraShot, Stage3dAct, map_beat_to_vrm_pose};
use ef_tabletop_3d::{
    CardPoseState, TabletopCard, TutorialHighlightPulse, build_headless_tabletop_app,
    spawn_card_slab,
};
use ef_vfx_summon::{
    ActiveSummons, BossPhaseAudioDirector, SummonSequence, advance_summons_by,
    build_headless_vfx_app,
};
use ef_vrm_stage::{
    SpeakingState, StageActorRig, StageCameraRig, StagePlaybackMode, StageTheaterController,
    VoiceboxEndpoint, build_headless_stage_app,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Schema version stamped onto every serialized [`VerticalSliceReport`].
pub const VERTICAL_SLICE_SCHEMA_VERSION: &str = "1.0";

/// Default deterministic seed used for the Plane 1 Divergent Universe run.
const VERTICAL_SLICE_RUN_SEED: u64 = 0xE175_1A4F;

/// Default loopback-only Voicebox base endpoint validated in Pillar 4.
const LOOPBACK_VOICEBOX_ENDPOINT: &str = "http://127.0.0.1:17493";

/// Embedded early-arc (`book-01`) Stage3D v1.0 fixture used for Pillar 4 verification.
const EMBEDDED_STAGE3D_ACT_JSON: &str = r#"{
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
    pub all_pillars_passed: bool,
}

/// Executes all five headless Elysian Fields vertical-slice pillars end-to-end.
pub fn run_headless_vertical_slice() -> Result<VerticalSliceReport, VerticalSliceError> {
    let mut shell_app = build_headless_shell_app();
    shell_app.update();

    let catalog_card_count = shell_app
        .world()
        .resource::<HsrCatalogResource>()
        .cards
        .len();
    let act0_tutorial = run_pillar_1_act0_tutorial(&mut shell_app)?;
    let commander_skirmish = run_pillar_2_commander_skirmish()?;
    let roguelike_pvpve = run_pillar_3_roguelike_pvpve()?;
    let stage3d_theater = run_pillar_4_stage3d_theater()?;
    let dormant_clinic = run_pillar_5_dormant_clinic(&mut shell_app)?;

    let all_pillars_passed = act0_tutorial.status == PillarStatus::Passed
        && commander_skirmish.status == PillarStatus::Passed
        && roguelike_pvpve.status == PillarStatus::Passed
        && stage3d_theater.status == PillarStatus::Passed
        && dormant_clinic.status == PillarStatus::Passed;

    Ok(VerticalSliceReport {
        schema_version: VERTICAL_SLICE_SCHEMA_VERSION.to_owned(),
        catalog_card_count,
        act0_tutorial,
        commander_skirmish,
        roguelike_pvpve,
        stage3d_theater,
        dormant_clinic,
        all_pillars_passed,
    })
}

fn dispatch_shell_command(app: &mut bevy::prelude::App, command: ShellCommand) {
    app.world_mut().write_message(command);
    app.update();
    app.update();
}

fn run_pillar_1_act0_tutorial(
    shell_app: &mut bevy::prelude::App,
) -> Result<Act0TutorialReport, VerticalSliceError> {
    dispatch_shell_command(shell_app, ShellCommand::LaunchAct0Tutorial);

    let errors = shell_app.world().resource::<ShellErrorLog>();
    if !errors.0.is_empty() {
        return Err(VerticalSliceError::Act0Tutorial(format!(
            "unexpected shell errors: {:?}",
            errors.0
        )));
    }

    let mode = *shell_app.world().resource::<State<GameModeState>>().get();
    if mode != GameModeState::GuidedTutorial {
        return Err(VerticalSliceError::Act0Tutorial(format!(
            "expected GuidedTutorial mode, got {mode:?}"
        )));
    }

    let director = &shell_app.world().resource::<TutorialDirectorResource>().0;
    let guidance_level = director.guidance_level();
    if guidance_level != GuidanceLevel::HandHeld {
        return Err(VerticalSliceError::Act0Tutorial(format!(
            "expected HandHeld guidance, got {guidance_level:?}"
        )));
    }

    let engine = shell_app
        .world()
        .resource::<RulesEngineResource>()
        .0
        .as_ref()
        .ok_or_else(|| {
            VerticalSliceError::Act0Tutorial("rules engine resource missing".to_owned())
        })?;
    let (_, prompt) = director
        .current_prompt(&engine.state.game, PlayerId(0))
        .ok_or_else(|| {
            VerticalSliceError::Act0Tutorial("expected active HandHeld tutorial prompt".to_owned())
        })?;

    // Exercise auto-tapper with a manual lock preserved.
    let sources = vec![
        ManaSourceSpec {
            object_id: ObjectId(101),
            produces: vec![Color::White],
            produces_colorless: false,
            priority: SourcePriority::Basic,
            tapped: TapState::Untapped,
        },
        ManaSourceSpec {
            object_id: ObjectId(102),
            produces: vec![Color::Red],
            produces_colorless: false,
            priority: SourcePriority::Basic,
            tapped: TapState::Untapped,
        },
        ManaSourceSpec {
            object_id: ObjectId(103),
            produces: vec![Color::White, Color::Red],
            produces_colorless: false,
            priority: SourcePriority::Dual,
            tapped: TapState::Untapped,
        },
    ];
    let locked_id = ObjectId(102);
    let cost = ManaCost {
        symbols: vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::White)],
    };
    let tap_plan = auto_tap_for_cost(&sources, &cost, &[locked_id])
        .map_err(|err| VerticalSliceError::Act0Tutorial(format!("auto_tap failed: {err}")))?;
    let locked_source_preserved = !tap_plan.tapped_sources.contains(&locked_id);
    if !locked_source_preserved || tap_plan.tapped_sources.len() != 2 {
        return Err(VerticalSliceError::Act0Tutorial(format!(
            "unexpected tap plan: {:?}",
            tap_plan.tapped_sources
        )));
    }

    // Spawn a physical Avian 0.8 card slab with a tutorial highlight pulse.
    let mut tabletop_app = build_headless_tabletop_app();
    let card_entity = spawn_card_slab(
        &mut tabletop_app.world_mut().commands(),
        TabletopCard::new(
            ObjectId(201),
            PlayerId(0),
            ZoneKind::Battlefield,
            CardPoseState::Untapped,
            Vec3::new(0.0, 0.2, 0.0),
            Quat::IDENTITY,
        ),
        Transform::from_xyz(0.0, 0.5, 0.0),
    );
    tabletop_app.world_mut().flush();
    tabletop_app
        .world_mut()
        .entity_mut(card_entity)
        .insert(TutorialHighlightPulse::new(prompt.highlight_target));
    tabletop_app.update();

    let world = tabletop_app.world();
    let entity_ref = world.get_entity(card_entity).map_err(|err| {
        VerticalSliceError::Act0Tutorial(format!("spawned card slab entity missing: {err}"))
    })?;
    let has_collider = entity_ref.contains::<Collider>() && entity_ref.contains::<RigidBody>();
    let has_finite_transform = entity_ref
        .get::<Transform>()
        .is_some_and(|t| t.translation.is_finite() && t.rotation.is_finite());
    if !has_collider || !has_finite_transform {
        return Err(VerticalSliceError::Act0Tutorial(
            "card slab missing Avian collider/body or finite transform".to_owned(),
        ));
    }

    // Trigger Doomsday Beast summon sequence and Phase-2 boss audio crossfade.
    let mut vfx_app = build_headless_vfx_app();
    {
        let mut active = vfx_app.world_mut().resource_mut::<ActiveSummons>();
        active.push(SummonSequence::new(
            "doomsday-beast-summon",
            "Doomsday Beast, Engine of Ruin",
            PathIdentity::Destruction,
            Some(ElementalType::Quantum),
            2.5,
        ));
        advance_summons_by(&mut active, 1.3);
    }
    let pose = vfx_app
        .world()
        .resource::<ActiveSummons>()
        .latest_pose
        .clone()
        .ok_or_else(|| {
            VerticalSliceError::Act0Tutorial("summon sequence produced no camera pose".to_owned())
        })?;
    if !pose.hologram_progress.is_finite() || pose.hologram_progress <= 0.0 {
        return Err(VerticalSliceError::Act0Tutorial(format!(
            "invalid hologram progress: {}",
            pose.hologram_progress
        )));
    }

    let mut boss_saga = BossPhaseSaga::new(vec![
        BossPhaseSpec {
            phase_number: 1,
            title: "Antimatter Vanguard".to_owned(),
            hp_threshold: 40,
            music_track_id: "hoyo-dawn-of-disaster".to_owned(),
            stage3d_cue_id: "hss-doomsday-phase-1".to_owned(),
        },
        BossPhaseSpec {
            phase_number: 2,
            title: "Engine of Ruin".to_owned(),
            hp_threshold: 20,
            music_track_id: "hoyo-doomsday-catastrophe".to_owned(),
            stage3d_cue_id: "hss-doomsday-phase-2".to_owned(),
        },
    ]);
    let crossfade = {
        let mut director = vfx_app.world_mut().resource_mut::<BossPhaseAudioDirector>();
        let _ = director.trigger_track("hoyo-dawn-of-disaster", 600);
        director
            .evaluate_boss_saga(&mut boss_saga, 18)
            .ok_or_else(|| {
                VerticalSliceError::Act0Tutorial(
                    "expected Phase-2 boss AudioCrossfadeCommand".to_owned(),
                )
            })?
    };

    Ok(Act0TutorialReport {
        status: PillarStatus::Passed,
        mode,
        guidance_level,
        prompt_title: prompt.headline,
        auto_tapped_source_ids: tap_plan.tapped_sources.into_iter().map(|id| id.0).collect(),
        locked_source_preserved,
        card_slab_entity_spawned: true,
        summon_sequence_id: "doomsday-beast-summon".to_owned(),
        summon_phase_reached: format!("{:?}", pose.phase),
        hologram_progress: pose.hologram_progress,
        phase2_music_track: crossfade.to_track,
        phase2_stinger_cue_id: crossfade.stinger_cue_id,
    })
}

fn make_card_meta(object_id: u64, owner: PlayerId, name: &str, kind: CardKind) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(object_id),
        card_def_id: CardDefId::new(format!("vs-card-{object_id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: Vec::new(),
        color_identity: ColorIdentity::default(),
    }
}

fn run_pillar_2_commander_skirmish() -> Result<CommanderSkirmishReport, VerticalSliceError> {
    let seats = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut engine = GameEngine::new(FormatRules::Commander, seats.to_vec())
        .map_err(|err| VerticalSliceError::CommanderSkirmish(err.to_string()))?;

    let mut hand_ids_by_seat: Vec<(PlayerId, Vec<ObjectId>)> = Vec::with_capacity(seats.len());
    let mut all_library_ids: BTreeSet<ObjectId> = BTreeSet::new();

    for (idx, seat) in seats.iter().enumerate() {
        let base = (idx as u64 + 1) * 10_000;
        let hand_a = ObjectId(base + 101);
        let hand_b = ObjectId(base + 102);
        engine.register_card_in_zone(
            make_card_meta(hand_a.0, *seat, "Hidden Hand Alpha", CardKind::Instant),
            ZoneKind::Hand,
            Some(*seat),
        );
        engine.register_card_in_zone(
            make_card_meta(hand_b.0, *seat, "Hidden Hand Beta", CardKind::Land),
            ZoneKind::Hand,
            Some(*seat),
        );
        hand_ids_by_seat.push((*seat, vec![hand_a, hand_b]));

        for offset in 201..204 {
            let lib_id = ObjectId(base + offset);
            engine.register_card_in_zone(
                make_card_meta(lib_id.0, *seat, "Hidden Library Card", CardKind::Creature),
                ZoneKind::Library,
                Some(*seat),
            );
            all_library_ids.insert(lib_id);
        }
    }

    let mut server = AuthoritativeServerState::new(engine, None);
    for (idx, seat) in seats.iter().enumerate() {
        server.register_client(idx as u64 + 1, *seat);
    }

    let mut net_app = build_headless_net_app(server);
    net_app.update();

    let initial_table = {
        let mut query = net_app
            .world_mut()
            .query_filtered::<&PublicTableState, With<PublicTableEntity>>();
        query
            .single(net_app.world())
            .map_err(|err| VerticalSliceError::CommanderSkirmish(err.to_string()))?
            .clone()
    };

    // Confirm unauthorized cross-seat command fails closed.
    let cross_seat_res = net_app
        .world_mut()
        .resource_mut::<AuthoritativeServerState>()
        .execute_client_command(
            1,
            CommanderNetCommand::SubmitGameAction {
                seat: PlayerId(2),
                action: GameAction::PassPriority,
            },
        );
    let unauthorized_cross_seat_rejected = matches!(
        cross_seat_res,
        Err(NetCommandError::UnauthorizedSeat { .. })
    );
    if !unauthorized_cross_seat_rejected {
        return Err(VerticalSliceError::CommanderSkirmish(
            "expected unauthorized cross-seat command rejection".to_owned(),
        ));
    }

    // Execute legal PassPriority from seat 1 and verify PublicTableState advances priority.
    let _snapshot_after_pass = net_app
        .world_mut()
        .resource_mut::<AuthoritativeServerState>()
        .execute_client_command(
            1,
            CommanderNetCommand::SubmitGameAction {
                seat: PlayerId(1),
                action: GameAction::PassPriority,
            },
        )
        .map_err(|err| VerticalSliceError::CommanderSkirmish(err.to_string()))?;

    net_app.update();

    let updated_table = {
        let mut query = net_app
            .world_mut()
            .query_filtered::<&PublicTableState, With<PublicTableEntity>>();
        query
            .single(net_app.world())
            .map_err(|err| VerticalSliceError::CommanderSkirmish(err.to_string()))?
            .clone()
    };
    if updated_table.priority_player == initial_table.priority_player {
        return Err(VerticalSliceError::CommanderSkirmish(
            "PassPriority did not advance PublicTableState priority_player".to_owned(),
        ));
    }

    // Strict fog-of-war audit across all four seats.
    let mut leaked_opponent_hand_ids = 0usize;
    let mut leaked_library_ids = 0usize;
    {
        let auth = net_app.world().resource::<AuthoritativeServerState>();
        for &viewer in &seats {
            let snapshot: SeatPrivateSnapshot = auth.build_seat_snapshot(viewer);
            let encoded = serde_json::to_string(&snapshot)
                .map_err(|err| VerticalSliceError::CommanderSkirmish(err.to_string()))?;

            for player_view in &snapshot.mtg_view.players {
                if player_view.player == viewer {
                    if !matches!(player_view.hand, RedactedZoneView::Public(_)) {
                        return Err(VerticalSliceError::CommanderSkirmish(format!(
                            "viewer {viewer} should see own hand"
                        )));
                    }
                } else if !matches!(player_view.hand, RedactedZoneView::HiddenCount(2)) {
                    leaked_opponent_hand_ids += 1;
                }
                if !matches!(player_view.library, RedactedZoneView::HiddenCount(3)) {
                    leaked_library_ids += 1;
                }
            }

            for (owner, hand_ids) in &hand_ids_by_seat {
                if *owner != viewer {
                    for id in hand_ids {
                        if encoded.contains(&id.0.to_string()) {
                            leaked_opponent_hand_ids += 1;
                        }
                    }
                }
            }
            for lib_id in &all_library_ids {
                if encoded.contains(&lib_id.0.to_string()) {
                    leaked_library_ids += 1;
                }
            }
        }
    }

    if leaked_opponent_hand_ids > 0 || leaked_library_ids > 0 {
        return Err(VerticalSliceError::CommanderSkirmish(format!(
            "fog-of-war violation: opponent_hand_leaks={leaked_opponent_hand_ids}, library_leaks={leaked_library_ids}"
        )));
    }

    Ok(CommanderSkirmishReport {
        status: PillarStatus::Passed,
        seat_count: updated_table.active_player_count,
        initial_priority_seat: initial_table.priority_player.0,
        updated_priority_seat: updated_table.priority_player.0,
        unauthorized_cross_seat_rejected,
        fog_of_war_redaction: FogOfWarAudit {
            seats_verified: seats.len(),
            leaked_opponent_hand_ids,
            leaked_library_ids,
        },
    })
}

fn run_pillar_3_roguelike_pvpve() -> Result<RoguelikePvPvEReport, VerticalSliceError> {
    let seats = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mode = ExpeditionMode::co_op(seats.to_vec(), PlayerId(1))
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;
    let protocol = ThresholdProtocol::new(2)
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;
    let mut run = RoguelikeRunState::new(VERTICAL_SLICE_RUN_SEED, mode, protocol, 100, Vec::new())
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;

    let plane_count = run.map.planes.len();
    let plane1_node_count = run.map.planes[0].len();
    if plane_count != 3 || plane1_node_count == 0 {
        return Err(VerticalSliceError::RoguelikePvPvE(format!(
            "unexpected DAG shape: planes={plane_count}, plane1_nodes={plane1_node_count}"
        )));
    }

    let first_edge = run.map.planes[0][0].next.first().copied().ok_or_else(|| {
        VerticalSliceError::RoguelikePvPvE("plane 1 entry node has no outgoing edge".to_owned())
    })?;
    let moved_node = run
        .move_to_node(first_edge)
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;

    // Currency Wars economy settlement, equipment synthesis, Star-Merge, and bond check.
    let mut wallet = EconomyWallet::new(20);
    let income = wallet.settle_round_income(RoundOutcome::Victory);

    let pool = default_unit_pool();
    let march = pool
        .iter()
        .find(|u| u.unit_id == "march_7th")
        .cloned()
        .ok_or_else(|| {
            VerticalSliceError::RoguelikePvPvE("missing march_7th in default unit pool".to_owned())
        })?;
    let dan_heng = pool
        .iter()
        .find(|u| u.unit_id == "dan_heng")
        .cloned()
        .ok_or_else(|| {
            VerticalSliceError::RoguelikePvPvE("missing dan_heng in default unit pool".to_owned())
        })?;

    let mut board = CurrencyBoard::with_pool(VERTICAL_SLICE_RUN_SEED, vec![march.clone()]);
    let gear = synthesize(
        EquipmentComponent::StarlightCore,
        EquipmentComponent::AmberPlate,
    );
    let field_id = board.add_unit_direct(&march, StarRank::One, UnitPosition::OnField);
    let _bench_id = board.add_unit_direct(&march, StarRank::One, UnitPosition::Bench);
    board
        .equip_item(field_id, gear.clone())
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;

    board.shop = vec![ShopOffer {
        slot: 0,
        unit: march.clone(),
        purchased: OfferState::Available,
    }];
    let merge = board
        .purchase_and_auto_merge(&mut wallet, 0)
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;
    if merge.final_star != StarRank::Two {
        return Err(VerticalSliceError::RoguelikePvPvE(format!(
            "expected StarRank::Two after merge, got {:?}",
            merge.final_star
        )));
    }
    let survivor = board
        .units
        .iter()
        .find(|u| u.instance_id == merge.unit_instance_id)
        .ok_or_else(|| {
            VerticalSliceError::RoguelikePvPvE("merged survivor unit missing".to_owned())
        })?;
    if !survivor.equipment.contains(&gear) {
        return Err(VerticalSliceError::RoguelikePvPvE(
            "Star-Merge dropped equipped synthesized item".to_owned(),
        ));
    }
    let merged_unit_id = survivor.unit_id.clone();

    let _ = board.add_unit_direct(&dan_heng, StarRank::One, UnitPosition::OnField);
    let active_bonds_count = evaluate_bonds(&board.units)
        .into_iter()
        .filter(|(_, status)| status.breakpoint >= BondBreakpoint::Bronze)
        .count();

    // Trashy Raccoon PvPvE covert skim -> redaction verification -> overt betrayal stinger.
    let mut raid = PvPvERaidState::new(
        BetrayalLobbyRule::PvPvEBetrayalEnabled {
            extraction_stash_target: DEFAULT_EXTRACTION_STASH_TARGET,
            max_syndicate_size: 2,
        },
        seats,
        100,
        40,
    );
    let traitor = PlayerId(4);
    let loyalist = PlayerId(1);
    let _ = raid
        .apply_action(traitor, RaccoonAction::EnterCovertRaccoon)
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;
    let _ = raid
        .apply_action(traitor, RaccoonAction::SkimSharedLoot { amount: 20 })
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;

    let pre_betrayal_view = redact_pvpve_for_seat(&raid, loyalist);
    let covert_allegiance_redacted_before_betrayal = matches!(
        pre_betrayal_view.seats.get(&traitor),
        Some(RedactedAllegianceView::LoyalistOrUnproven { .. })
    );
    if !covert_allegiance_redacted_before_betrayal {
        return Err(VerticalSliceError::RoguelikePvPvE(
            "covert Trashy Raccoon allegiance leaked to Loyalist prior to betrayal".to_owned(),
        ));
    }

    let _ = raid
        .apply_action(
            traitor,
            RaccoonAction::TriggerOvertBetrayal {
                mode: BetrayalMode::SoloHeist,
            },
        )
        .map_err(|err| VerticalSliceError::RoguelikePvPvE(err.to_string()))?;

    let betrayal_stinger_fired = raid
        .emitted_cues
        .iter()
        .any(|cue| cue == BETRAYAL_STINGER_CUE);
    if !betrayal_stinger_fired {
        return Err(VerticalSliceError::RoguelikePvPvE(format!(
            "expected `{BETRAYAL_STINGER_CUE}` stinger cue on overt betrayal"
        )));
    }

    let post_betrayal_view = redact_pvpve_for_seat(&raid, loyalist);
    let overt_betrayal_public_after_reveal = matches!(
        post_betrayal_view.seats.get(&traitor),
        Some(RedactedAllegianceView::PublicOvertRaccoon { .. })
    );
    if !overt_betrayal_public_after_reveal {
        return Err(VerticalSliceError::RoguelikePvPvE(
            "overt betrayal did not become public to Loyalists".to_owned(),
        ));
    }

    Ok(RoguelikePvPvEReport {
        status: PillarStatus::Passed,
        seed: VERTICAL_SLICE_RUN_SEED,
        threshold_protocol: protocol.level(),
        plane_count,
        plane1_node_count,
        moved_to_node_id: moved_node.id.0,
        round_income_total: income.total,
        merged_unit_id,
        merged_star_rank: merge.final_star,
        active_bonds_count,
        synthesized_equipment_name: gear.name,
        covert_allegiance_redacted_before_betrayal,
        betrayal_stinger_fired,
        betrayal_stinger_cue_id: BETRAYAL_STINGER_CUE.to_owned(),
        overt_betrayal_public_after_reveal,
    })
}

fn run_pillar_4_stage3d_theater() -> Result<Stage3dTheaterReport, VerticalSliceError> {
    let act: Stage3dAct = serde_json::from_str(EMBEDDED_STAGE3D_ACT_JSON)
        .map_err(|err| VerticalSliceError::Stage3dTheater(format!("fixture parse error: {err}")))?;
    let endpoint = VoiceboxEndpoint::parse_loopback(LOOPBACK_VOICEBOX_ENDPOINT)
        .map_err(|err| VerticalSliceError::Stage3dTheater(err.to_string()))?;

    let expected_narrator_pose = map_beat_to_vrm_pose(&act.beats[0]);
    let expected_stelle_pose = map_beat_to_vrm_pose(&act.beats[1]);
    let volume_id = act.volume_id.clone();
    let act_title = act.act_title.clone();

    let mut stage_app = build_headless_stage_app();
    {
        let mut controller = stage_app
            .world_mut()
            .resource_mut::<StageTheaterController>();
        controller
            .load_act(act)
            .map_err(|err| VerticalSliceError::Stage3dTheater(err.to_string()))?;
        controller.play();
    }

    // Tick 1: spawns cast and plays beat 0 (narrator).
    stage_app.update();
    let actors_beat0: Vec<StageActorRig> = stage_app
        .world_mut()
        .query::<&StageActorRig>()
        .iter(stage_app.world())
        .cloned()
        .collect();
    let actor_count = actors_beat0.len();
    let narrator_rig = actors_beat0
        .iter()
        .find(|rig| rig.actor_id == "narrator")
        .ok_or_else(|| VerticalSliceError::Stage3dTheater("narrator rig missing".to_owned()))?;
    if narrator_rig.speaking_state != SpeakingState::Speaking
        || narrator_rig.vrm_pose != expected_narrator_pose
    {
        return Err(VerticalSliceError::Stage3dTheater(
            "narrator rig state or VRM pose mismatch on beat 0".to_owned(),
        ));
    }
    let narrator_pose_happy = narrator_rig.vrm_pose.happy;

    // Tick 2: plays beat 1 (stelle).
    stage_app.update();
    let actors_beat1: Vec<StageActorRig> = stage_app
        .world_mut()
        .query::<&StageActorRig>()
        .iter(stage_app.world())
        .cloned()
        .collect();
    let stelle_rig = actors_beat1
        .iter()
        .find(|rig| rig.actor_id == "stelle")
        .ok_or_else(|| VerticalSliceError::Stage3dTheater("stelle rig missing".to_owned()))?;
    if stelle_rig.speaking_state != SpeakingState::Speaking
        || stelle_rig.vrm_pose != expected_stelle_pose
    {
        return Err(VerticalSliceError::Stage3dTheater(
            "stelle rig state or VRM pose mismatch on beat 1".to_owned(),
        ));
    }
    let stelle_pose_happy = stelle_rig.vrm_pose.happy;
    let camera_shot = stage_app.world().resource::<StageCameraRig>().active_shot;
    if camera_shot != CameraShot::CloseupDialogue {
        return Err(VerticalSliceError::Stage3dTheater(format!(
            "expected CloseupDialogue shot on beat 1, got {camera_shot:?}"
        )));
    }

    // Tick 3: completes playback.
    stage_app.update();
    let controller = stage_app.world().resource::<StageTheaterController>();
    let playback_completed = controller.playback == StagePlaybackMode::Completed;
    let emitted_voice_cue_ids: Vec<String> = controller
        .emitted_voice_requests
        .iter()
        .map(|req| req.audio_cue_id.clone())
        .collect();
    if !playback_completed || emitted_voice_cue_ids.len() != 2 {
        return Err(VerticalSliceError::Stage3dTheater(format!(
            "expected completed playback with 2 Voicebox cues, got completed={playback_completed}, cues={emitted_voice_cue_ids:?}"
        )));
    }

    Ok(Stage3dTheaterReport {
        status: PillarStatus::Passed,
        volume_id,
        act_title,
        actor_count,
        beats_played: emitted_voice_cue_ids.len(),
        narrator_pose_happy,
        stelle_pose_happy,
        final_camera_shot: format!("{camera_shot:?}"),
        playback_completed,
        voicebox_endpoint_host: endpoint.host().to_owned(),
        emitted_voice_cue_ids,
    })
}

fn run_pillar_5_dormant_clinic(
    shell_app: &mut bevy::prelude::App,
) -> Result<DormantClinicReport, VerticalSliceError> {
    dispatch_shell_command(shell_app, ShellCommand::InspectDormantClinicCartridge);

    let mode = *shell_app.world().resource::<State<GameModeState>>().get();
    if mode != GameModeState::DormantClinicCartridge {
        return Err(VerticalSliceError::DormantClinic(format!(
            "expected DormantClinicCartridge mode, got {mode:?}"
        )));
    }

    let summary = shell_app.world().resource::<ActiveModeSummary>().clone();
    if summary.status_note != DORMANT_CLINIC_STATUS_NOTE {
        return Err(VerticalSliceError::DormantClinic(
            "unexpected dormant clinic status note".to_owned(),
        ));
    }

    let shell_error_count = shell_app.world().resource::<ShellErrorLog>().0.len();
    if shell_error_count != 0 {
        return Err(VerticalSliceError::DormantClinic(format!(
            "shell logged {shell_error_count} error(s) during dormant clinic transition"
        )));
    }

    let mut query = shell_app
        .world_mut()
        .query_filtered::<&AccessibilityNode, With<ShellRootNode>>();
    let root_node = query
        .single(shell_app.world())
        .map_err(|err| VerticalSliceError::DormantClinic(err.to_string()))?;
    let role = root_node.0.role();
    let label = root_node
        .0
        .label()
        .ok_or_else(|| VerticalSliceError::DormantClinic("AccessKit label missing".to_owned()))?
        .to_owned();
    if role != Role::Region || label != GameModeState::DormantClinicCartridge.display_title() {
        return Err(VerticalSliceError::DormantClinic(format!(
            "unexpected AccessKit node: role={role:?}, label={label}"
        )));
    }

    Ok(DormantClinicReport {
        status: PillarStatus::Passed,
        mode,
        cartridge_state: "inactive_decoupled".to_owned(),
        accesskit_role: format!("{role:?}"),
        accesskit_label: label,
        shell_error_count,
    })
}
