//! Deterministic Asset Studio workflow executor, command dispatcher, signed manifest
//! generator, and rollback-safe staging guard bridging all seven studio crates.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

use ef_asset_baker::{bake_19bone_vrm_summon_glb, bake_layered_key_art, bake_voicebox_pack};
use ef_asset_pipeline::{
    ASSET_PIPELINE_SCHEMA_VERSION, AssetPipelineManifest, CompressionFormat, DistributionProfile,
    LodBudget, validate_asset_manifest, validate_audio_graph, validate_mesh_rig,
};
use ef_audio_director::{
    AudioAssetLicense, AudioBus, CANONICAL_NARRATOR_FALLBACK_ID, CombatMusicDirector, MixerState,
    MusicState, VoiceSourceKind, WorldAlbum, audit_commercial_audio_gate,
};
use ef_card_assets::{
    CardAssetBuildConfig, CardAssetInput, build_audio_graph, fnv1a_64,
    generate_card_assets_for_inputs, pack_card_atlas, penacony_asset_inputs,
    penacony_mythic_asset_inputs, render_card_svg,
};
use ef_rig_anim::{
    HumanoidSkeleton, build_stage3d_beat_clip, extract_cloth_collider_capsules, sample_clip,
};
use ef_scene_studio::{
    EfSceneDoc, NodeKind, PropertyValue, SceneNode, Transform3D, VisibilityMode,
    compute_scene_digest, inspect_scene_hierarchy, validate_scene_doc,
};
use ef_vfx_timeline::{
    AnimationPaceMode, ChoreographyKind, ChoreographyPlayer, compile_choreography,
    validate_choreography,
};
use serde::{Deserialize, Serialize};

use crate::cli::{
    AlbumArg, BakeAssetsArgs, CheckCardBundleArgs, CueAudioArgs, InspectSceneArgs, PaceArg,
    PreviewVfxArgs, ProfileArg, RunWorkflowArgs, ScopeArg, StudioCommand, ValidateRigArgs,
};
use crate::error::StudioBridgeError;

/// Schema version stamped into every emitted [`StudioWorkflowArtifact`].
pub const WORKFLOW_ARTIFACT_SCHEMA_VERSION: u32 = 1;

/// Canonical prefix identifying signed workflow artifact digests.
pub const WORKFLOW_SIGNATURE_PREFIX: &str = "ef-studio-sig-v1:";

/// Maximum permitted `--scene-file` size in bytes before JSON parsing (8 MiB).
pub const MAX_SCENE_FILE_BYTES: u64 = 8 * 1024 * 1024;

/// Maximum permitted pixel width or height for baked art and card thumbnails.
pub const MAX_ART_DIMENSION_PX: u32 = 4096;

/// Maximum permitted pixel width or height for packed PoT atlases.
pub const MAX_ATLAS_DIMENSION_PX: u32 = 8192;

/// Maximum permitted Voicebox sample rate in Hz.
pub const MAX_SAMPLE_RATE_HZ: u32 = 192_000;

const SAMPLE_CARD_LIMIT: usize = 6;
const DEFAULT_AUDIO_DURATION_MS: u32 = 250;

/// Ordered pipeline stage identifiers inside the end-to-end studio workflow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowStageId {
    /// Declarative scene document hierarchy inspection (`ef-scene-studio`).
    InspectScene,
    /// 19-bone humanoid rig FK, capsule, and LOD budget check (`ef-rig-anim`, `ef-asset-pipeline`).
    ValidateRig,
    /// Card SVG/atlas/audio graph validation (`ef-card-assets`, `ef-asset-pipeline`).
    CheckCardBundle,
    /// Layered key-art, PBR foil, VRM rig, and Voicebox bake (`ef-asset-baker`).
    BakeAssets,
    /// Synchronized VFX choreography compilation and stepping (`ef-vfx-timeline`).
    PreviewVfx,
    /// Adaptive combat music, ducking, and commercial voice gate (`ef-audio-director`).
    CueAudio,
}

impl WorkflowStageId {
    /// Canonical stage execution order across the end-to-end workflow.
    pub const ALL: [Self; 6] = [
        Self::InspectScene,
        Self::ValidateRig,
        Self::CheckCardBundle,
        Self::BakeAssets,
        Self::PreviewVfx,
        Self::CueAudio,
    ];

    /// Stable snake_case identifier for manifests and diagnostics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InspectScene => "inspect_scene",
            Self::ValidateRig => "validate_rig",
            Self::CheckCardBundle => "check_card_bundle",
            Self::BakeAssets => "bake_assets",
            Self::PreviewVfx => "preview_vfx",
            Self::CueAudio => "cue_audio",
        }
    }
}

/// Lifecycle status of a single workflow stage inside [`StudioWorkflowArtifact`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageStatus {
    /// Stage finished cleanly and passed all validations.
    Succeeded,
    /// Stage encountered an error and triggered workflow rollback.
    Failed,
    /// Stage previously succeeded but was rolled back after a downstream failure.
    RolledBack,
    /// Stage was not executed because an earlier stage failed.
    Skipped,
}

/// Per-stage execution record capturing deterministic metrics and runtime timing telemetry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageExecutionRecord {
    /// Pipeline stage identifier.
    pub stage: WorkflowStageId,
    /// Final status after execution and any rollback pass.
    pub status: StageStatus,
    /// Wall-clock elapsed time in microseconds (excluded from canonical digest).
    pub wall_elapsed_us: u64,
    /// Deterministic count of artifacts validated or produced by this stage.
    pub artifact_count: usize,
    /// Deterministic byte size of artifacts produced in memory or on disk.
    pub artifact_bytes: u64,
    /// Deterministic FNV-1a sub-digest covering this stage's canonical output.
    pub stage_digest: u64,
    /// Validation or runtime error message when the stage failed.
    pub error_message: Option<String>,
}

/// Audit record emitted for each file or directory removed during rollback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackAction {
    /// Stage whose outputs were reverted.
    pub stage: WorkflowStageId,
    /// Human-readable description of the rollback action.
    pub action: String,
    /// Removed filesystem path, when disk artifacts were involved.
    pub path: Option<String>,
}

/// Signed, deterministic manifest summarizing a full Asset Studio workflow execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioWorkflowArtifact {
    /// Artifact schema version.
    pub schema_version: u32,
    /// Logical workflow identifier.
    pub workflow_id: String,
    /// Set code processed by card and baker stages.
    pub set_code: String,
    /// Distribution profile enforced across stages.
    pub profile: DistributionProfile,
    /// Ordered stage execution records (including rolled-back and skipped stages).
    pub stages: Vec<StageExecutionRecord>,
    /// Ordered validation errors recorded across failed stages.
    pub validation_errors: Vec<String>,
    /// Ordered rollback actions executed in reverse stage order on failure.
    pub rollback_actions: Vec<RollbackAction>,
    /// `true` when every stage succeeded with zero validation errors.
    pub passed: bool,
    /// Total wall-clock elapsed duration in microseconds (excluded from canonical digest).
    pub total_wall_elapsed_us: u64,
    /// Deterministic 64-bit FNV-1a digest over canonical content (excluding wall-clock timings).
    pub manifest_digest: u64,
    /// Canonical signature string derived from `manifest_digest`.
    pub signature: String,
}

impl StudioWorkflowArtifact {
    /// Recomputes and populates `manifest_digest` and `signature` in place.
    pub fn seal(&mut self) -> Result<(), StudioBridgeError> {
        let digest = compute_artifact_digest(self)?;
        self.manifest_digest = digest;
        self.signature = format_signature(digest);
        Ok(())
    }

    /// Returns a copy with all wall-clock timing fields normalized to zero for strict comparison.
    #[must_use]
    pub fn canonical_normalized(&self) -> Self {
        let mut copy = self.clone();
        copy.total_wall_elapsed_us = 0;
        for stage in &mut copy.stages {
            stage.wall_elapsed_us = 0;
        }
        copy
    }
}

/// Summary output produced by `inspect-scene`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneInspectOutput {
    /// Inspected scene identifier.
    pub scene_id: String,
    /// Total node count in the scene document.
    pub node_count: usize,
    /// Deterministic FNV-1a scene document digest.
    pub scene_digest: u64,
    /// `true` when structural and script-graph checks passed.
    pub valid: bool,
    /// Number of validation issues reported.
    pub issue_count: usize,
    /// Identifier of the selected node when matched.
    pub selected_node_id: Option<String>,
    /// Property key/value summaries when `--include-properties` was requested.
    pub selected_property_count: usize,
}

/// Summary output produced by `bake-assets`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BakeAssetsOutput {
    /// Set code label.
    pub set_code: String,
    /// Number of cards processed.
    pub cards_processed: usize,
    /// Number of layered key-art bundles baked.
    pub key_art_bundles: usize,
    /// Number of 19-bone VRM summon rigs baked.
    pub vrm_rigs_baked: usize,
    /// Number of validated Voicebox audio cues (disk-baked or graph-validated).
    pub voicebox_cues: usize,
    /// Total baked payload size in bytes.
    pub total_bytes: u64,
    /// `true` when every baked rig and audio graph passed validation.
    pub validation_passed: bool,
    /// Deterministic FNV-1a digest over all baked bundle lengths and identifiers.
    pub bake_digest: u64,
}

/// Summary output produced by `validate-rig`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RigValidationOutput {
    /// Humanoid skeleton bone count.
    pub bone_count: usize,
    /// Total skeleton height in meters.
    pub total_height_m: f32,
    /// Number of extracted cloth-collider capsules.
    pub collider_capsule_count: usize,
    /// Beat gesture clip evaluated during validation.
    pub gesture_clip_name: String,
    /// Number of bone pose entries sampled at `sample_time_secs`.
    pub sampled_bone_poses: usize,
    /// Number of LOD/mesh validation issues reported by `ef-asset-pipeline`.
    pub mesh_issue_count: usize,
    /// `true` when skeleton, clip, capsules, and LOD budget all passed.
    pub valid: bool,
}

/// Summary output produced by `preview-vfx`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VfxPreviewOutput {
    /// Choreography kind label.
    pub kind: String,
    /// Pace mode applied to compilation.
    pub pace_mode: String,
    /// Total timeline duration in milliseconds.
    pub total_duration_ms: u64,
    /// Blocking timeline duration in milliseconds (`0` for `instant_tactical_skip`).
    pub blocking_duration_ms: u64,
    /// Total keyframes compiled and drained through `ChoreographyPlayer`.
    pub keyframe_count: usize,
    /// Deterministic choreography digest.
    pub digest: u64,
    /// `true` when `validate_choreography` passed.
    pub valid: bool,
}

/// Summary output produced by `cue-audio`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioCueOutput {
    /// World album key (`hss`, `jvi`, `xlu`, `pnc`, `amp`).
    pub world_key: String,
    /// Terminal music state after stepping through escalation.
    pub final_music_state: MusicState,
    /// Number of emitted music cue events.
    pub cue_event_count: usize,
    /// Ducked music bus gain (dB) while voice/mythic cues are active.
    pub ducked_music_gain_db: f32,
    /// Recovered music bus gain (dB) after release completes.
    pub recovered_music_gain_db: f32,
    /// Number of assets blocked by the voice licensing gate.
    pub blocked_asset_count: usize,
    /// `true` when the active distribution profile gate passed.
    pub gate_passed: bool,
}

/// Summary output produced by `check-card-bundle`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardBundleCheckOutput {
    /// Set code label.
    pub set_code: String,
    /// Number of card inputs checked.
    pub card_count: usize,
    /// Total bytes of rendered card SVGs.
    pub total_svg_bytes: u64,
    /// Packed PoT atlas width in pixels.
    pub atlas_width: u32,
    /// Packed PoT atlas height in pixels.
    pub atlas_height: u32,
    /// Packed PoT atlas utilization fraction (`0.0..=1.0`).
    pub atlas_utilization: f32,
    /// Audio stem count validated in the bundle graph.
    pub audio_stem_count: usize,
    /// Total validation issues across `validate_asset_manifest`.
    pub total_issues: usize,
    /// `true` when atlas packing, audio graph, and manifest checks all passed.
    pub passed: bool,
}

/// Strongly typed output returned by [`dispatch_command`] for any of the 7 subcommands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "command", content = "payload", rename_all = "snake_case")]
pub enum StudioCommandOutput {
    /// Result of `inspect-scene`.
    InspectScene(SceneInspectOutput),
    /// Result of `bake-assets`.
    BakeAssets(BakeAssetsOutput),
    /// Result of `validate-rig`.
    ValidateRig(RigValidationOutput),
    /// Result of `preview-vfx`.
    PreviewVfx(VfxPreviewOutput),
    /// Result of `cue-audio`.
    CueAudio(AudioCueOutput),
    /// Result of `check-card-bundle`.
    CheckCardBundle(CardBundleCheckOutput),
    /// Result of `run-workflow`.
    RunWorkflow(StudioWorkflowArtifact),
}

/// Tracks filesystem files and directories created during a workflow run for rollback cleanup.
#[derive(Default)]
struct StagingTracker {
    entries: Vec<(WorkflowStageId, PathBuf, bool)>,
}

impl StagingTracker {
    fn ensure_dir(&mut self, stage: WorkflowStageId, dir: &Path) -> Result<(), StudioBridgeError> {
        if !dir.exists() {
            fs::create_dir_all(dir)?;
            self.entries.push((stage, dir.to_path_buf(), true));
        }
        Ok(())
    }

    fn write_file(
        &mut self,
        stage: WorkflowStageId,
        path: &Path,
        bytes: &[u8],
    ) -> Result<(), StudioBridgeError> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            self.ensure_dir(stage, parent)?;
        }
        fs::write(path, bytes)?;
        self.entries.push((stage, path.to_path_buf(), false));
        Ok(())
    }

    fn rollback_all(&mut self) -> Vec<RollbackAction> {
        let mut actions = Vec::new();
        while let Some((stage, path, is_dir)) = self.entries.pop() {
            let outcome = if is_dir {
                match fs::remove_dir(&path) {
                    Ok(()) => Some("removed_created_dir".to_owned()),
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
                    Err(err) => Some(format!("dir_cleanup_skipped: {err}")),
                }
            } else {
                match fs::remove_file(&path) {
                    Ok(()) => Some("removed_created_file".to_owned()),
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
                    Err(err) => Some(format!("file_cleanup_error: {err}")),
                }
            };
            if let Some(action) = outcome {
                actions.push(RollbackAction {
                    stage,
                    action,
                    path: Some(path.display().to_string()),
                });
            }
        }
        actions
    }
}

/// Computes the deterministic canonical FNV-1a 64-bit digest for `artifact`,
/// excluding wall-clock timing fields and existing digest/signature values.
pub fn compute_artifact_digest(
    artifact: &StudioWorkflowArtifact,
) -> Result<u64, StudioBridgeError> {
    let mut canonical = artifact.canonical_normalized();
    canonical.manifest_digest = 0;
    canonical.signature.clear();
    let json = serde_json::to_vec(&canonical)?;
    Ok(fnv1a_64(&json))
}

/// Formats the canonical signature string for a 64-bit manifest digest.
#[must_use]
pub fn format_signature(digest: u64) -> String {
    format!("{WORKFLOW_SIGNATURE_PREFIX}{digest:016x}")
}

/// Verifies both the FNV-1a digest and canonical signature string of `artifact`.
pub fn verify_workflow_artifact(
    artifact: &StudioWorkflowArtifact,
) -> Result<(), StudioBridgeError> {
    let computed_digest = compute_artifact_digest(artifact)?;
    if artifact.manifest_digest != computed_digest {
        return Err(StudioBridgeError::ManifestDigestMismatch {
            expected: artifact.manifest_digest,
            actual: computed_digest,
        });
    }
    let computed_sig = format_signature(computed_digest);
    if artifact.signature != computed_sig {
        return Err(StudioBridgeError::ManifestSignatureMismatch {
            expected: artifact.signature.clone(),
            actual: computed_sig,
        });
    }
    Ok(())
}

/// Builds the canonical deterministic Asset Studio showcase scene document.
#[must_use]
pub fn build_default_studio_scene(scene_id: &str) -> EfSceneDoc {
    let mut doc = EfSceneDoc::new(scene_id, "Penacony Dreamstage Studio");

    let mut root = SceneNode::new("stage_root", "Dreamstage Root", NodeKind::StageRoot);
    root.tags = vec!["studio".to_owned(), "stage".to_owned()];
    root.properties.insert(
        "world_album".to_owned(),
        PropertyValue::Text("pnc".to_owned()),
    );
    root.properties
        .insert("bpm".to_owned(), PropertyValue::Int(128));
    doc.nodes.push(root);

    let mut hero = SceneNode::new("actor_hero", "Trailblazer Proxy", NodeKind::CharacterActor);
    hero.parent_id = Some("stage_root".to_owned());
    hero.asset_ref = Some("vrm/pen/trailblazer_proxy".to_owned());
    hero.transform = Transform3D {
        translation: [0.0, 0.0, 0.0],
        rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0, 1.0, 1.0],
    };
    hero.visibility = VisibilityMode::Visible;
    hero.properties
        .insert("bone_count".to_owned(), PropertyValue::Int(19));
    hero.properties
        .insert("cloth_enabled".to_owned(), PropertyValue::Bool(true));
    doc.nodes.push(hero);

    let mut camera = SceneNode::new("cam_main", "Main Framing Camera", NodeKind::CameraRig);
    camera.parent_id = Some("stage_root".to_owned());
    camera.transform.translation = [0.0, 1.6, 4.2];
    camera
        .properties
        .insert("fov_deg".to_owned(), PropertyValue::Float(42.0));
    doc.nodes.push(camera);

    let mut key_light = SceneNode::new("light_key", "Golden Key Light", NodeKind::LightFixture);
    key_light.parent_id = Some("stage_root".to_owned());
    key_light.transform.translation = [2.5, 4.0, 2.0];
    key_light.properties.insert(
        "color".to_owned(),
        PropertyValue::ColorRgba([1.0, 0.94, 0.82, 1.0]),
    );
    doc.nodes.push(key_light);

    let mut vfx_anchor = SceneNode::new("vfx_summon", "Summon Circle Anchor", NodeKind::VfxAnchor);
    vfx_anchor.parent_id = Some("actor_hero".to_owned());
    vfx_anchor.asset_ref = Some("vfx/summon_circle".to_owned());
    doc.nodes.push(vfx_anchor);

    let mut audio_emitter =
        SceneNode::new("audio_music", "Stage Music Emitter", NodeKind::AudioEmitter);
    audio_emitter.parent_id = Some("stage_root".to_owned());
    audio_emitter.asset_ref = Some("audio/pnc_duel_calm".to_owned());
    doc.nodes.push(audio_emitter);

    doc
}

/// Selects deterministic card inputs from bundled Penacony records according to `scope`.
#[must_use]
pub fn select_card_inputs(scope: ScopeArg) -> Vec<CardAssetInput> {
    match scope {
        ScopeArg::Mythics => penacony_mythic_asset_inputs(),
        ScopeArg::Sample => penacony_asset_inputs()
            .into_iter()
            .take(SAMPLE_CARD_LIMIT)
            .collect(),
    }
}

/// Dispatches any parsed [`StudioCommand`] against the seven bridged studio crates.
pub fn dispatch_command(command: &StudioCommand) -> Result<StudioCommandOutput, StudioBridgeError> {
    match command {
        StudioCommand::InspectScene(args) => {
            Ok(StudioCommandOutput::InspectScene(run_inspect_scene(args)?))
        }
        StudioCommand::BakeAssets(args) => Ok(StudioCommandOutput::BakeAssets(run_bake_assets(
            args, None,
        )?)),
        StudioCommand::ValidateRig(args) => {
            Ok(StudioCommandOutput::ValidateRig(run_validate_rig(args)?))
        }
        StudioCommand::PreviewVfx(args) => {
            Ok(StudioCommandOutput::PreviewVfx(run_preview_vfx(args)?))
        }
        StudioCommand::CueAudio(args) => Ok(StudioCommandOutput::CueAudio(run_cue_audio(args)?)),
        StudioCommand::CheckCardBundle(args) => Ok(StudioCommandOutput::CheckCardBundle(
            run_check_card_bundle(args, None)?,
        )),
        StudioCommand::RunWorkflow(args) => {
            Ok(StudioCommandOutput::RunWorkflow(execute_workflow(args)?))
        }
    }
}

fn read_scene_file_bounded(path: &Path) -> Result<String, StudioBridgeError> {
    let meta = fs::metadata(path)?;
    if meta.len() > MAX_SCENE_FILE_BYTES {
        return Err(StudioBridgeError::InvalidArgument {
            field: "scene_file".to_owned(),
            reason: format!(
                "file size {} exceeds maximum {} bytes",
                meta.len(),
                MAX_SCENE_FILE_BYTES
            ),
        });
    }
    let file = fs::File::open(path)?;
    let mut raw = String::new();
    let read_bytes = file
        .take(MAX_SCENE_FILE_BYTES.saturating_add(1))
        .read_to_string(&mut raw)?;
    if (read_bytes as u64) > MAX_SCENE_FILE_BYTES {
        return Err(StudioBridgeError::InvalidArgument {
            field: "scene_file".to_owned(),
            reason: format!("file grew past maximum {} bytes", MAX_SCENE_FILE_BYTES),
        });
    }
    Ok(raw)
}

fn run_inspect_scene(args: &InspectSceneArgs) -> Result<SceneInspectOutput, StudioBridgeError> {
    let doc = match &args.scene_file {
        Some(path) => {
            let raw = read_scene_file_bounded(path)?;
            serde_json::from_str::<EfSceneDoc>(&raw)?
        }
        None => {
            if args.scene_id.trim().is_empty() {
                return Err(StudioBridgeError::InvalidArgument {
                    field: "scene_id".to_owned(),
                    reason: "must not be empty".to_owned(),
                });
            }
            build_default_studio_scene(&args.scene_id)
        }
    };

    let selected = args.select.as_deref().unwrap_or("actor_hero");
    let snapshot = inspect_scene_hierarchy(&doc, Some(selected));
    let validation = validate_scene_doc(&doc);
    if !validation.is_valid() {
        return Err(StudioBridgeError::SceneValidationFailed {
            scene_id: doc.scene_id,
            issue_count: validation.issues.len(),
        });
    }

    let selected_property_count = if args.include_properties {
        snapshot
            .selected
            .as_ref()
            .map_or(0, |detail| detail.properties.len())
    } else {
        0
    };

    Ok(SceneInspectOutput {
        scene_id: snapshot.scene_id,
        node_count: snapshot.node_count,
        scene_digest: compute_scene_digest(&doc),
        valid: validation.is_valid(),
        issue_count: validation.issues.len(),
        selected_node_id: snapshot.selected.map(|detail| detail.id),
        selected_property_count,
    })
}

fn run_validate_rig(args: &ValidateRigArgs) -> Result<RigValidationOutput, StudioBridgeError> {
    if !args.scale.is_finite() || args.scale <= 0.0 {
        return Err(StudioBridgeError::InvalidArgument {
            field: "scale".to_owned(),
            reason: format!("must be finite and > 0.0, got {}", args.scale),
        });
    }
    if !args.sample_time_secs.is_finite() || args.sample_time_secs < 0.0 {
        return Err(StudioBridgeError::InvalidArgument {
            field: "sample_time_secs".to_owned(),
            reason: format!("must be finite and >= 0.0, got {}", args.sample_time_secs),
        });
    }

    let skeleton = HumanoidSkeleton::standard_vrm_skeleton(args.scale);
    skeleton
        .validate()
        .map_err(|err| StudioBridgeError::RigValidationFailed {
            reason: err.to_string(),
        })?;
    let world_poses = skeleton
        .compute_world_poses(&skeleton.rest_local_map())
        .map_err(|err| StudioBridgeError::RigValidationFailed {
            reason: err.to_string(),
        })?;
    let capsules = extract_cloth_collider_capsules(&skeleton, &world_poses);
    if args.require_capsules && capsules.len() < 8 {
        return Err(StudioBridgeError::RigValidationFailed {
            reason: format!(
                "expected at least 8 collider capsules, got {}",
                capsules.len()
            ),
        });
    }

    let clip = build_stage3d_beat_clip(&args.gesture);
    let sampled = sample_clip(&clip, args.sample_time_secs);
    let bone_defs = skeleton.to_asset_bone_defs();
    let identity_ibm = [
        [1.0_f32, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let bone_count = bone_defs.len();
    let mesh_spec = ef_asset_pipeline::GltfVrmAssetSpec {
        asset_id: "rig/studio/standard_vrm_19".to_owned(),
        meshes: vec![ef_asset_pipeline::MeshPrimitiveSpec {
            name: "proxy_body".to_owned(),
            vertex_count: 19 * 4,
            triangle_count: 19 * 2,
            material_ref: "mat_studio_proxy".to_owned(),
            morph_target_count: 0,
        }],
        vertex_count: 19 * 4,
        triangle_count: 19 * 2,
        bones: bone_defs,
        skin_samples: Vec::new(),
        inverse_bind_matrices: vec![identity_ibm; bone_count],
        material_refs: vec!["mat_studio_proxy".to_owned()],
        morph_targets: Vec::new(),
    };
    let budget = LodBudget {
        max_bones: args.max_bones,
        ..LodBudget::default()
    };
    let mesh_report = validate_mesh_rig(&mesh_spec, &budget);
    if !mesh_report.issues.is_empty() {
        return Err(StudioBridgeError::AssetPipelineFailed {
            bundle_id: mesh_spec.asset_id,
            issue_count: mesh_report.issues.len(),
        });
    }

    Ok(RigValidationOutput {
        bone_count: skeleton.bones.len(),
        total_height_m: skeleton.proportions().total_height,
        collider_capsule_count: capsules.len(),
        gesture_clip_name: clip.name,
        sampled_bone_poses: sampled.poses.len(),
        mesh_issue_count: mesh_report.issues.len(),
        valid: true,
    })
}

fn run_check_card_bundle(
    args: &CheckCardBundleArgs,
    tracker: Option<&mut StagingTracker>,
) -> Result<CardBundleCheckOutput, StudioBridgeError> {
    if args.set_code.trim().is_empty() {
        return Err(StudioBridgeError::InvalidArgument {
            field: "set_code".to_owned(),
            reason: "must not be empty".to_owned(),
        });
    }
    if args.thumb_width == 0 || args.thumb_height == 0 {
        return Err(StudioBridgeError::InvalidArgument {
            field: "thumb_dimensions".to_owned(),
            reason: "width and height must be > 0".to_owned(),
        });
    }
    if args.thumb_width > MAX_ART_DIMENSION_PX || args.thumb_height > MAX_ART_DIMENSION_PX {
        return Err(StudioBridgeError::InvalidArgument {
            field: "thumb_dimensions".to_owned(),
            reason: format!("width and height must be <= {MAX_ART_DIMENSION_PX}"),
        });
    }
    if args.max_atlas_dim == 0 || args.max_atlas_dim > MAX_ATLAS_DIMENSION_PX {
        return Err(StudioBridgeError::InvalidArgument {
            field: "max_atlas_dim".to_owned(),
            reason: format!("must be in 1..={MAX_ATLAS_DIMENSION_PX}"),
        });
    }

    let inputs = select_card_inputs(args.scope);
    let profile: DistributionProfile = args.profile.into();

    let mut total_svg_bytes = 0_u64;
    for input in &inputs {
        let svg = render_card_svg(input);
        total_svg_bytes = total_svg_bytes.saturating_add(svg.len() as u64);
    }

    let atlas = pack_card_atlas(
        &inputs,
        args.thumb_width,
        args.thumb_height,
        args.max_atlas_dim,
    )?;
    let (audio_stems, boss_phase_edges) =
        build_audio_graph(&args.set_code, &inputs, 24_000, DEFAULT_AUDIO_DURATION_MS);

    let pipeline_manifest = AssetPipelineManifest {
        schema_version: ASSET_PIPELINE_SCHEMA_VERSION.to_owned(),
        bundle_id: format!("card-bundle-{}", args.set_code.to_ascii_lowercase()),
        lod_budget: LodBudget::default(),
        meshes: Vec::new(),
        atlas_inputs: Vec::new(),
        atlas_max_dim: args.max_atlas_dim,
        atlas_compression: CompressionFormat::Bc7Srgb,
        materials: Vec::new(),
        audio_stems,
        boss_phase_edges,
        craft_requests: Vec::new(),
    };
    let summary = validate_asset_manifest(&pipeline_manifest, profile);
    if !summary.passed {
        return Err(StudioBridgeError::AssetPipelineFailed {
            bundle_id: pipeline_manifest.bundle_id,
            issue_count: summary.total_issues,
        });
    }

    if let Some(out_dir) = &args.out_dir {
        if let Some(stg) = tracker {
            stg.ensure_dir(WorkflowStageId::CheckCardBundle, out_dir)?;
        }
        let cfg = CardAssetBuildConfig {
            thumb_width: args.thumb_width,
            thumb_height: args.thumb_height,
            max_atlas_dim: args.max_atlas_dim,
            audio_sample_rate_hz: 24_000,
            sfx_duration_ms: DEFAULT_AUDIO_DURATION_MS,
            distribution_profile: profile,
            write_foil_maps: true,
            write_summon_rigs: false,
        };
        let _report = generate_card_assets_for_inputs(&args.set_code, &inputs, out_dir, &cfg)?;
    }

    Ok(CardBundleCheckOutput {
        set_code: args.set_code.to_ascii_uppercase(),
        card_count: inputs.len(),
        total_svg_bytes,
        atlas_width: atlas.atlas_width,
        atlas_height: atlas.atlas_height,
        atlas_utilization: atlas.utilization,
        audio_stem_count: pipeline_manifest.audio_stems.len(),
        total_issues: summary.total_issues,
        passed: summary.passed,
    })
}

fn run_bake_assets(
    args: &BakeAssetsArgs,
    tracker: Option<&mut StagingTracker>,
) -> Result<BakeAssetsOutput, StudioBridgeError> {
    if args.set_code.trim().is_empty() {
        return Err(StudioBridgeError::InvalidArgument {
            field: "set_code".to_owned(),
            reason: "must not be empty".to_owned(),
        });
    }
    if args.art_width == 0 || args.art_height == 0 {
        return Err(StudioBridgeError::InvalidArgument {
            field: "art_dimensions".to_owned(),
            reason: "width and height must be > 0".to_owned(),
        });
    }
    if args.art_width > MAX_ART_DIMENSION_PX || args.art_height > MAX_ART_DIMENSION_PX {
        return Err(StudioBridgeError::InvalidArgument {
            field: "art_dimensions".to_owned(),
            reason: format!("width and height must be <= {MAX_ART_DIMENSION_PX}"),
        });
    }
    if !args.vrm_scale.is_finite() || args.vrm_scale <= 0.0 {
        return Err(StudioBridgeError::InvalidArgument {
            field: "vrm_scale".to_owned(),
            reason: format!("must be finite and > 0.0, got {}", args.vrm_scale),
        });
    }
    if args.sample_rate_hz == 0 || args.sample_rate_hz > MAX_SAMPLE_RATE_HZ {
        return Err(StudioBridgeError::InvalidArgument {
            field: "sample_rate_hz".to_owned(),
            reason: format!("must be in 1..={MAX_SAMPLE_RATE_HZ}"),
        });
    }

    let inputs = select_card_inputs(args.scope);
    let profile: DistributionProfile = args.profile.into();

    let mut key_art_bundles = 0_usize;
    let mut vrm_rigs_baked = 0_usize;
    let mut total_bytes = 0_u64;
    let mut digest_seed = Vec::new();
    let mut all_valid = true;

    for input in &inputs {
        let key_art = bake_layered_key_art(input, args.art_width, args.art_height)?;
        let art_bytes = (key_art.albedo_png.len() as u64)
            .saturating_add(key_art.roughness_png.len() as u64)
            .saturating_add(key_art.metallic_png.len() as u64);
        total_bytes = total_bytes.saturating_add(art_bytes);
        key_art_bundles = key_art_bundles.saturating_add(1);

        digest_seed.extend_from_slice(input.spec.id.as_str().as_bytes());
        digest_seed.extend_from_slice(&art_bytes.to_le_bytes());

        if input.summon_kind.requires_humanoid_rig() {
            let rig = bake_19bone_vrm_summon_glb(input, args.vrm_scale)?;
            if !rig.validation_passed {
                all_valid = false;
            }
            let glb_len = rig.glb_bytes.len() as u64;
            total_bytes = total_bytes.saturating_add(glb_len);
            vrm_rigs_baked = vrm_rigs_baked.saturating_add(1);
            digest_seed.extend_from_slice(&glb_len.to_le_bytes());
        }
    }

    let voicebox_cues = if let Some(out_dir) = &args.out_dir {
        let voice_dir = out_dir.join("voicebox");
        if let Some(stg) = tracker {
            stg.ensure_dir(WorkflowStageId::BakeAssets, &voice_dir)?;
        }
        let manifest = bake_voicebox_pack(
            &args.set_code,
            &inputs,
            &voice_dir,
            args.sample_rate_hz,
            profile,
        )?;
        if !manifest.validation_passed {
            all_valid = false;
        }
        total_bytes = total_bytes.saturating_add(manifest.total_bytes);
        digest_seed.extend_from_slice(&manifest.pack_hash.to_le_bytes());
        manifest.cues.len()
    } else {
        let (stems, edges) = build_audio_graph(
            &args.set_code,
            &inputs,
            args.sample_rate_hz,
            DEFAULT_AUDIO_DURATION_MS,
        );
        let report = validate_audio_graph(&stems, &edges, profile);
        if !report.passed {
            return Err(StudioBridgeError::CommercialVoiceGateBlocked {
                blocked_count: report.blocked_commercial_stems.len(),
                asset_ids: report.blocked_commercial_stems,
            });
        }
        digest_seed.extend_from_slice(&(stems.len() as u64).to_le_bytes());
        stems.len()
    };

    if !all_valid {
        return Err(StudioBridgeError::AssetPipelineFailed {
            bundle_id: format!("bake-{}", args.set_code.to_ascii_lowercase()),
            issue_count: 1,
        });
    }

    Ok(BakeAssetsOutput {
        set_code: args.set_code.to_ascii_uppercase(),
        cards_processed: inputs.len(),
        key_art_bundles,
        vrm_rigs_baked,
        voicebox_cues,
        total_bytes,
        validation_passed: all_valid,
        bake_digest: fnv1a_64(&digest_seed),
    })
}

fn run_preview_vfx(args: &PreviewVfxArgs) -> Result<VfxPreviewOutput, StudioBridgeError> {
    if args.step_ms == 0 {
        return Err(StudioBridgeError::InvalidArgument {
            field: "step_ms".to_owned(),
            reason: "must be > 0".to_owned(),
        });
    }

    let kind: ChoreographyKind = args.kind.into();
    let pace: AnimationPaceMode = args.pace.into();
    let compiled = compile_choreography(kind, args.object_id, pace);
    validate_choreography(&compiled)?;

    let total_duration_ms = compiled.total_duration_ms;
    let blocking_duration_ms = compiled.blocking_duration_ms;
    let digest = compiled.digest;

    let mut player = ChoreographyPlayer::new(compiled);
    let mut emitted = player.step_ms(0).len();
    for _ in 0..10_000 {
        if player.is_finished() {
            break;
        }
        emitted = emitted.saturating_add(player.step_ms(args.step_ms).len());
    }
    emitted = emitted.saturating_add(player.flush_remaining().len());

    Ok(VfxPreviewOutput {
        kind: kind.label().to_owned(),
        pace_mode: pace.label().to_owned(),
        total_duration_ms,
        blocking_duration_ms,
        keyframe_count: emitted,
        digest,
        valid: true,
    })
}

fn run_cue_audio(args: &CueAudioArgs) -> Result<AudioCueOutput, StudioBridgeError> {
    let album: WorldAlbum = args.album.into();
    let profile: DistributionProfile = args.profile.into();

    let mut director = CombatMusicDirector::from_album(album, MusicState::ExplorationAmbient);
    let mut events = vec![director.start_initial()];
    director.advance_ms(900);
    events.extend(director.transition_to(MusicState::DuelCalm, true));
    director.advance_ms(1_200);
    events.extend(director.transition_to(MusicState::CombatEscalation, true));
    director.advance_ms(800);
    events.extend(director.transition_to(MusicState::BossPhaseOne, true));
    director.advance_ms(1_000);
    events.extend(director.transition_to(MusicState::BossPhaseTwoTransition, true));
    events.extend(director.transition_to(MusicState::VictoryFanfare, true));

    let mut mixer = MixerState::new();
    mixer.trigger_cue(AudioBus::Voice, "vo.studio.cue", args.voice_duration_ms);
    mixer.trigger_cue(AudioBus::SfxMythic, "sfx.studio.mythic", 400);
    mixer.step_ms(100);
    let ducked_music_gain_db = mixer.effective_music_gain_db();
    mixer.step_ms(args.voice_duration_ms.saturating_add(1_200));
    let recovered_music_gain_db = mixer.effective_music_gain_db();

    let mut licenses = vec![
        AudioAssetLicense {
            asset_id: "vo.studio.narrator".to_owned(),
            source_kind: VoiceSourceKind::NarratorFallbackAha,
            non_commercial_only: false,
            fallback_design_prompt: Some("wry cosmic storyteller".to_owned()),
            narrator_fallback_id: Some(CANONICAL_NARRATOR_FALLBACK_ID.to_owned()),
        },
        AudioAssetLicense {
            asset_id: "vo.studio.clone_backed".to_owned(),
            source_kind: VoiceSourceKind::WikiClonedVoice,
            non_commercial_only: true,
            fallback_design_prompt: Some("measured calm alto cadence".to_owned()),
            narrator_fallback_id: Some(CANONICAL_NARRATOR_FALLBACK_ID.to_owned()),
        },
    ];
    if args.include_unbacked_clone {
        licenses.push(AudioAssetLicense {
            asset_id: "vo.studio.clone_unbacked".to_owned(),
            source_kind: VoiceSourceKind::WikiClonedVoice,
            non_commercial_only: true,
            fallback_design_prompt: None,
            narrator_fallback_id: None,
        });
    }

    let gate = audit_commercial_audio_gate(&licenses, profile);
    if !gate.passed {
        return Err(StudioBridgeError::CommercialVoiceGateBlocked {
            blocked_count: gate.blocked_assets.len(),
            asset_ids: gate.blocked_assets,
        });
    }

    Ok(AudioCueOutput {
        world_key: director.world_key().to_owned(),
        final_music_state: director.active_state(),
        cue_event_count: events.len(),
        ducked_music_gain_db,
        recovered_music_gain_db,
        blocked_asset_count: gate.blocked_assets.len(),
        gate_passed: gate.passed,
    })
}

/// Executes the full 6-stage Asset Studio workflow and returns the signed manifest on success,
/// or a typed [`StudioBridgeError::WorkflowStageFailed`] after rolling back prior stages.
pub fn execute_workflow(
    args: &RunWorkflowArgs,
) -> Result<StudioWorkflowArtifact, StudioBridgeError> {
    let artifact = execute_workflow_internal(args, None, false)?;
    if artifact.passed {
        Ok(artifact)
    } else {
        let failed = artifact
            .stages
            .iter()
            .find(|s| s.status == StageStatus::Failed);
        let rolled_back_stages: Vec<String> = artifact
            .stages
            .iter()
            .filter(|s| s.status == StageStatus::RolledBack)
            .map(|s| s.stage.as_str().to_owned())
            .collect();
        let (stage, reason) = failed.map_or_else(
            || ("unknown".to_owned(), "workflow failed".to_owned()),
            |f| {
                (
                    f.stage.as_str().to_owned(),
                    f.error_message
                        .clone()
                        .unwrap_or_else(|| "stage validation failed".to_owned()),
                )
            },
        );
        Err(StudioBridgeError::WorkflowStageFailed {
            stage,
            reason,
            rolled_back_count: rolled_back_stages.len(),
            rolled_back_stages,
        })
    }
}

/// Executes the full workflow and returns the signed [`StudioWorkflowArtifact`] even when a
/// stage fails (capturing validation errors, rolled-back stage statuses, and rollback actions).
pub fn execute_workflow_capturing_rollback(
    args: &RunWorkflowArgs,
    inject_failure_at: Option<WorkflowStageId>,
    simulate_unbacked_clone: bool,
) -> Result<StudioWorkflowArtifact, StudioBridgeError> {
    execute_workflow_internal(args, inject_failure_at, simulate_unbacked_clone)
}

fn execute_workflow_internal(
    args: &RunWorkflowArgs,
    inject_failure_at: Option<WorkflowStageId>,
    simulate_unbacked_clone: bool,
) -> Result<StudioWorkflowArtifact, StudioBridgeError> {
    if args.workflow_id.trim().is_empty() {
        return Err(StudioBridgeError::InvalidArgument {
            field: "workflow_id".to_owned(),
            reason: "must not be empty".to_owned(),
        });
    }

    let workflow_start = Instant::now();
    let mut tracker = StagingTracker::default();
    let effective_profile: ProfileArg = if args.strict_commercial {
        ProfileArg::Commercial
    } else {
        args.profile
    };
    let mut records: Vec<StageExecutionRecord> = Vec::with_capacity(WorkflowStageId::ALL.len());
    let mut validation_errors: Vec<String> = Vec::new();
    let mut failed_stage: Option<WorkflowStageId> = None;

    for stage in WorkflowStageId::ALL {
        if failed_stage.is_some() {
            records.push(StageExecutionRecord {
                stage,
                status: StageStatus::Skipped,
                wall_elapsed_us: 0,
                artifact_count: 0,
                artifact_bytes: 0,
                stage_digest: 0,
                error_message: None,
            });
            continue;
        }

        let stage_start = Instant::now();
        let outcome = if inject_failure_at == Some(stage) {
            Err(StudioBridgeError::AssetPipelineFailed {
                bundle_id: format!("injected-{}", stage.as_str()),
                issue_count: 1,
            })
        } else {
            run_single_stage(
                stage,
                args,
                effective_profile,
                simulate_unbacked_clone,
                &mut tracker,
            )
        };
        let elapsed_us = u64::try_from(stage_start.elapsed().as_micros()).unwrap_or(u64::MAX);

        match outcome {
            Ok((count, bytes, digest)) => {
                records.push(StageExecutionRecord {
                    stage,
                    status: StageStatus::Succeeded,
                    wall_elapsed_us: elapsed_us,
                    artifact_count: count,
                    artifact_bytes: bytes,
                    stage_digest: digest,
                    error_message: None,
                });
            }
            Err(err) => {
                let message = err.to_string();
                validation_errors.push(format!("{}: {message}", stage.as_str()));
                records.push(StageExecutionRecord {
                    stage,
                    status: StageStatus::Failed,
                    wall_elapsed_us: elapsed_us,
                    artifact_count: 0,
                    artifact_bytes: 0,
                    stage_digest: 0,
                    error_message: Some(message),
                });
                failed_stage = Some(stage);
            }
        }
    }

    let mut rollback_actions = Vec::new();
    if failed_stage.is_some() {
        rollback_actions.extend(tracker.rollback_all());
        for record in records.iter_mut().rev() {
            if record.status == StageStatus::Succeeded {
                record.status = StageStatus::RolledBack;
                rollback_actions.push(RollbackAction {
                    stage: record.stage,
                    action: "reverted_stage_state".to_owned(),
                    path: None,
                });
            }
        }
    }

    let passed = failed_stage.is_none() && validation_errors.is_empty();
    let total_wall_elapsed_us =
        u64::try_from(workflow_start.elapsed().as_micros()).unwrap_or(u64::MAX);

    let mut artifact = StudioWorkflowArtifact {
        schema_version: WORKFLOW_ARTIFACT_SCHEMA_VERSION,
        workflow_id: args.workflow_id.clone(),
        set_code: args.set_code.to_ascii_uppercase(),
        profile: effective_profile.into(),
        stages: records,
        validation_errors,
        rollback_actions,
        passed,
        total_wall_elapsed_us,
        manifest_digest: 0,
        signature: String::new(),
    };
    artifact.seal()?;

    if passed && let Some(manifest_path) = &args.manifest_out {
        if let Some(parent) = manifest_path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        let encoded = serde_json::to_string_pretty(&artifact)?;
        fs::write(manifest_path, encoded)?;
    }

    Ok(artifact)
}

fn run_single_stage(
    stage: WorkflowStageId,
    args: &RunWorkflowArgs,
    effective_profile: ProfileArg,
    simulate_unbacked_clone: bool,
    tracker: &mut StagingTracker,
) -> Result<(usize, u64, u64), StudioBridgeError> {
    match stage {
        WorkflowStageId::InspectScene => {
            let out = run_inspect_scene(&InspectSceneArgs {
                scene_id: format!("{}-dreamstage", args.set_code.to_ascii_lowercase()),
                select: Some("actor_hero".to_owned()),
                scene_file: None,
                include_properties: true,
            })?;
            Ok((out.node_count, 0, out.scene_digest))
        }
        WorkflowStageId::ValidateRig => {
            let out = run_validate_rig(&ValidateRigArgs {
                scale: 1.65,
                gesture: "wave".to_owned(),
                sample_time_secs: 0.5,
                max_bones: 19,
                require_capsules: true,
            })?;
            let digest = fnv1a_64(
                format!(
                    "{}:{}:{}",
                    out.bone_count, out.collider_capsule_count, out.gesture_clip_name
                )
                .as_bytes(),
            );
            Ok((out.bone_count, 0, digest))
        }
        WorkflowStageId::CheckCardBundle => {
            let card_dir = args.out_dir.as_ref().map(|d| d.join("cards"));
            let out = run_check_card_bundle(
                &CheckCardBundleArgs {
                    set_code: args.set_code.clone(),
                    scope: args.scope,
                    profile: effective_profile,
                    thumb_width: 64,
                    thumb_height: 90,
                    max_atlas_dim: 1024,
                    out_dir: card_dir,
                },
                Some(tracker),
            )?;
            let digest = fnv1a_64(
                format!(
                    "{}:{}:{}x{}",
                    out.card_count, out.total_svg_bytes, out.atlas_width, out.atlas_height
                )
                .as_bytes(),
            );
            Ok((out.card_count, out.total_svg_bytes, digest))
        }
        WorkflowStageId::BakeAssets => {
            let bake_dir = args.out_dir.clone();
            if let Some(dir) = &bake_dir {
                tracker.write_file(
                    WorkflowStageId::BakeAssets,
                    &dir.join("bake_marker.txt"),
                    args.workflow_id.as_bytes(),
                )?;
            }
            let out = run_bake_assets(
                &BakeAssetsArgs {
                    set_code: args.set_code.clone(),
                    scope: args.scope,
                    art_width: 64,
                    art_height: 90,
                    vrm_scale: 1.65,
                    sample_rate_hz: 24_000,
                    profile: effective_profile,
                    out_dir: bake_dir,
                },
                Some(tracker),
            )?;
            Ok((
                out.key_art_bundles.saturating_add(out.vrm_rigs_baked),
                out.total_bytes,
                out.bake_digest,
            ))
        }
        WorkflowStageId::PreviewVfx => {
            let out = run_preview_vfx(&PreviewVfxArgs {
                kind: crate::cli::ChoreographyArg::MythicEtbCutIn,
                pace: args.pace,
                object_id: 42,
                step_ms: 250,
            })?;
            Ok((out.keyframe_count, 0, out.digest))
        }
        WorkflowStageId::CueAudio => {
            let out = run_cue_audio(&CueAudioArgs {
                album: args.album,
                profile: effective_profile,
                voice_duration_ms: 500,
                include_unbacked_clone: simulate_unbacked_clone,
            })?;
            let digest = fnv1a_64(
                format!(
                    "{}:{}:{:.2}:{:.2}",
                    out.world_key,
                    out.cue_event_count,
                    out.ducked_music_gain_db,
                    out.recovered_music_gain_db
                )
                .as_bytes(),
            );
            Ok((out.cue_event_count, 0, digest))
        }
    }
}

/// Converts typed CLI arg enums for tests and external callers.
#[must_use]
pub const fn all_album_args() -> [AlbumArg; 5] {
    [
        AlbumArg::Hss,
        AlbumArg::Jvi,
        AlbumArg::Xlu,
        AlbumArg::Pnc,
        AlbumArg::Amp,
    ]
}

/// Returns all supported VFX pace argument variants.
#[must_use]
pub const fn all_pace_args() -> [PaceArg; 3] {
    [
        PaceArg::Cinematic,
        PaceArg::FastTurbo,
        PaceArg::InstantTacticalSkip,
    ]
}
