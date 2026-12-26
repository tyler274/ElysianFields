//! Declarative `clap 4.6` derive CLI schema unifying all Asset Studio subcommands.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use ef_asset_pipeline::DistributionProfile;
use ef_audio_director::WorldAlbum;
use ef_vfx_timeline::{AnimationPaceMode, ChoreographyKind};
use serde::{Deserialize, Serialize};

/// Top-level declarative `clap 4.6` CLI entry point for Asset Studio workflows.
#[derive(Debug, Clone, Parser, PartialEq)]
#[command(
    name = "ef-studio",
    version,
    about = "Declarative Asset Studio CLI bridge unifying scene, bake, rig, VFX, audio, and card pipelines"
)]
pub struct StudioCli {
    /// Emit structured JSON output instead of human-readable summaries.
    #[arg(long, global = true)]
    pub json: bool,

    /// Subcommand to execute against the bridged studio crates.
    #[command(subcommand)]
    pub command: StudioCommand,
}

/// Distribution licensing profile flag for audio and voice gating.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileArg {
    /// Enforce fail-closed commercial voice licensing rules.
    Commercial,
    /// Permit non-commercial cloned voices with attribution metadata.
    NonCommercial,
}

impl From<ProfileArg> for DistributionProfile {
    fn from(value: ProfileArg) -> Self {
        match value {
            ProfileArg::Commercial => Self::Commercial,
            ProfileArg::NonCommercial => Self::NonCommercial,
        }
    }
}

/// Animation pace mode selector for VFX choreography compilation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaceArg {
    /// Full theatrical timing (`1.0x`).
    Cinematic,
    /// Accelerated snappy timing (`0.35x`).
    FastTurbo,
    /// Zero blocking delay (`0 ms`) with instant final state and chime.
    InstantTacticalSkip,
}

impl From<PaceArg> for AnimationPaceMode {
    fn from(value: PaceArg) -> Self {
        match value {
            PaceArg::Cinematic => Self::Cinematic,
            PaceArg::FastTurbo => Self::FastTurbo,
            PaceArg::InstantTacticalSkip => Self::InstantTacticalSkip,
        }
    }
}

/// Choreography sequence selector for `preview-vfx`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChoreographyArg {
    /// Mythic enter-the-battlefield cut-in sequence.
    MythicEtbCutIn,
    /// Planeswalker ultimate activation burst.
    PlaneswalkerUltimate,
    /// Commander entrance sequence from the command zone.
    CommanderSummon,
    /// Multi-track boss phase-two transition sequence.
    BossPhaseTwoTransition,
    /// Coordinated token swarm surge burst.
    TokenSwarmSurge,
}

impl From<ChoreographyArg> for ChoreographyKind {
    fn from(value: ChoreographyArg) -> Self {
        match value {
            ChoreographyArg::MythicEtbCutIn => Self::MythicEtbCutIn,
            ChoreographyArg::PlaneswalkerUltimate => Self::PlaneswalkerUltimate,
            ChoreographyArg::CommanderSummon => Self::CommanderSummon,
            ChoreographyArg::BossPhaseTwoTransition => Self::BossPhaseTwoTransition,
            ChoreographyArg::TokenSwarmSurge => Self::TokenSwarmSurge,
        }
    }
}

/// Adaptive soundtrack world album selector for `cue-audio`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlbumArg {
    /// Space Station ambient & sci-fi synth suite (`hss`).
    Hss,
    /// Glacial brass & industrial strings suite (`jvi`).
    Jvi,
    /// Silk-and-percussion fleet suite (`xlu`).
    Xlu,
    /// Dreamscape jazz & neon orchestral suite (`pnc`).
    Pnc,
    /// Mythic choral & lyre epic suite (`amp`).
    Amp,
}

impl From<AlbumArg> for WorldAlbum {
    fn from(value: AlbumArg) -> Self {
        match value {
            AlbumArg::Hss => Self::Hss,
            AlbumArg::Jvi => Self::Jvi,
            AlbumArg::Xlu => Self::Xlu,
            AlbumArg::Pnc => Self::Pnc,
            AlbumArg::Amp => Self::Amp,
        }
    }
}

/// Deterministic card selection scope over bundled card inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScopeArg {
    /// Process only mythic-rarity cards.
    Mythics,
    /// Process a bounded deterministic sample (up to 6 cards).
    Sample,
}

/// All seven declarative subcommands exposed by the Asset Studio CLI bridge.
#[derive(Debug, Clone, Subcommand, PartialEq)]
pub enum StudioCommand {
    /// Inspect and validate a declarative `EfSceneDoc` hierarchy and digest.
    InspectScene(InspectSceneArgs),
    /// Bake layered key-art PNGs, PBR foil maps, 19-bone VRM rigs, and optional Voicebox packs.
    BakeAssets(BakeAssetsArgs),
    /// Validate a 19-bone humanoid VRM skeleton, FK poses, collider capsules, and beat clip.
    ValidateRig(ValidateRigArgs),
    /// Compile, validate, and step through a synchronized VFX choreography timeline.
    PreviewVfx(PreviewVfxArgs),
    /// Step the adaptive combat music director, ducking mixer, and voice licensing gate.
    CueAudio(CueAudioArgs),
    /// Check card bundle SVG/PNG/atlas/audio graph generation and pipeline validation.
    CheckCardBundle(CheckCardBundleArgs),
    /// Execute all studio stages end-to-end and emit a signed deterministic workflow artifact.
    RunWorkflow(RunWorkflowArgs),
}

impl StudioCommand {
    /// Canonical list of all seven subcommand names.
    pub const ALL_NAMES: [&'static str; 7] = [
        "inspect-scene",
        "bake-assets",
        "validate-rig",
        "preview-vfx",
        "cue-audio",
        "check-card-bundle",
        "run-workflow",
    ];

    /// Stable kebab-case CLI name for this subcommand.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::InspectScene(_) => "inspect-scene",
            Self::BakeAssets(_) => "bake-assets",
            Self::ValidateRig(_) => "validate-rig",
            Self::PreviewVfx(_) => "preview-vfx",
            Self::CueAudio(_) => "cue-audio",
            Self::CheckCardBundle(_) => "check-card-bundle",
            Self::RunWorkflow(_) => "run-workflow",
        }
    }
}

/// Arguments for [`StudioCommand::InspectScene`].
#[derive(Debug, Clone, Args, PartialEq, Serialize, Deserialize)]
pub struct InspectSceneArgs {
    /// Scene identifier assigned to the generated studio scene when `--scene-file` is omitted.
    #[arg(long, default_value = "penacony-dreamstage")]
    pub scene_id: String,
    /// Optional node ID to inspect in detail.
    #[arg(long)]
    pub select: Option<String>,
    /// Optional path to a serialized `EfSceneDoc` JSON file.
    #[arg(long)]
    pub scene_file: Option<PathBuf>,
    /// Include selected node property summaries in the output.
    #[arg(long)]
    pub include_properties: bool,
}

/// Arguments for [`StudioCommand::BakeAssets`].
#[derive(Debug, Clone, Args, PartialEq, Serialize, Deserialize)]
pub struct BakeAssetsArgs {
    /// Uppercase set code label used in baked manifests (`PEN`, `PE2`, `XLU`, `AMP`).
    #[arg(long, default_value = "PEN")]
    pub set_code: String,
    /// Card selection scope (`mythics` or `sample`).
    #[arg(long, value_enum, default_value_t = ScopeArg::Sample)]
    pub scope: ScopeArg,
    /// Baked key-art width in pixels.
    #[arg(long, default_value_t = 64)]
    pub art_width: u32,
    /// Baked key-art height in pixels.
    #[arg(long, default_value_t = 90)]
    pub art_height: u32,
    /// Target height scale in meters for the 19-bone VRM skeleton.
    #[arg(long, default_value_t = 1.65)]
    pub vrm_scale: f32,
    /// Sample rate in Hz for Voicebox audio cue validation/baking.
    #[arg(long, default_value_t = 24_000)]
    pub sample_rate_hz: u32,
    /// Distribution profile enforced on voice stems.
    #[arg(long, value_enum, default_value_t = ProfileArg::NonCommercial)]
    pub profile: ProfileArg,
    /// Optional directory where baked Voicebox `.wav` packs and manifests are written.
    #[arg(long)]
    pub out_dir: Option<PathBuf>,
}

/// Arguments for [`StudioCommand::ValidateRig`].
#[derive(Debug, Clone, Args, PartialEq, Serialize, Deserialize)]
pub struct ValidateRigArgs {
    /// Target height scale in meters for the standard 19-bone VRM skeleton.
    #[arg(long, default_value_t = 1.65)]
    pub scale: f32,
    /// Stage3D beat gesture clip name (`nod`, `wave`, `point`, `bow`, `shrug`, `think`, `gasp`, `cheer`).
    #[arg(long, default_value = "wave")]
    pub gesture: String,
    /// Sample timestamp in seconds for clip FK evaluation.
    #[arg(long, default_value_t = 0.5)]
    pub sample_time_secs: f32,
    /// Maximum bone count allowed by the LOD budget.
    #[arg(long, default_value_t = 19)]
    pub max_bones: u32,
    /// Require at least 8 cloth-collider capsules to be extracted.
    #[arg(long)]
    pub require_capsules: bool,
}

/// Arguments for [`StudioCommand::PreviewVfx`].
#[derive(Debug, Clone, Args, PartialEq, Serialize, Deserialize)]
pub struct PreviewVfxArgs {
    /// Choreography sequence kind to compile and validate.
    #[arg(long, value_enum, default_value_t = ChoreographyArg::MythicEtbCutIn)]
    pub kind: ChoreographyArg,
    /// Playback pace mode.
    #[arg(long, value_enum, default_value_t = PaceArg::Cinematic)]
    pub pace: PaceArg,
    /// Deterministic object/card instance identifier bound to the choreography.
    #[arg(long, default_value_t = 42)]
    pub object_id: u64,
    /// Fixed timestep in milliseconds used to advance `ChoreographyPlayer`.
    #[arg(long, default_value_t = 250)]
    pub step_ms: u64,
}

/// Arguments for [`StudioCommand::CueAudio`].
#[derive(Debug, Clone, Args, PartialEq, Serialize, Deserialize)]
pub struct CueAudioArgs {
    /// World album suite driving tempo and track IDs.
    #[arg(long, value_enum, default_value_t = AlbumArg::Pnc)]
    pub album: AlbumArg,
    /// Distribution profile enforced by the voice licensing gate.
    #[arg(long, value_enum, default_value_t = ProfileArg::Commercial)]
    pub profile: ProfileArg,
    /// Voice cue duration in milliseconds for ducking envelope simulation.
    #[arg(long, default_value_t = 500)]
    pub voice_duration_ms: u32,
    /// Include an unbacked cloned voice asset in the audit to test fail-closed rejection.
    #[arg(long)]
    pub include_unbacked_clone: bool,
}

/// Arguments for [`StudioCommand::CheckCardBundle`].
#[derive(Debug, Clone, Args, PartialEq, Serialize, Deserialize)]
pub struct CheckCardBundleArgs {
    /// Set code label attached to the generated bundle.
    #[arg(long, default_value = "PEN")]
    pub set_code: String,
    /// Card selection scope (`mythics` or `sample`).
    #[arg(long, value_enum, default_value_t = ScopeArg::Sample)]
    pub scope: ScopeArg,
    /// Distribution profile enforced during audio graph validation.
    #[arg(long, value_enum, default_value_t = ProfileArg::NonCommercial)]
    pub profile: ProfileArg,
    /// Card thumbnail width in pixels.
    #[arg(long, default_value_t = 64)]
    pub thumb_width: u32,
    /// Card thumbnail height in pixels.
    #[arg(long, default_value_t = 90)]
    pub thumb_height: u32,
    /// Maximum allowed width/height for the packed PoT atlas.
    #[arg(long, default_value_t = 1024)]
    pub max_atlas_dim: u32,
    /// Optional output directory to emit full card asset bundles via `ef-card-assets`.
    #[arg(long)]
    pub out_dir: Option<PathBuf>,
}

/// Arguments for [`StudioCommand::RunWorkflow`].
#[derive(Debug, Clone, Args, PartialEq, Serialize, Deserialize)]
pub struct RunWorkflowArgs {
    /// Logical identifier stamped into the signed workflow artifact manifest.
    #[arg(long, default_value = "penacony-studio-v1")]
    pub workflow_id: String,
    /// Set code label processed by card and baker stages.
    #[arg(long, default_value = "PEN")]
    pub set_code: String,
    /// Card selection scope (`mythics` or `sample`).
    #[arg(long, value_enum, default_value_t = ScopeArg::Sample)]
    pub scope: ScopeArg,
    /// Distribution profile enforced across card, bake, and audio stages.
    #[arg(long, value_enum, default_value_t = ProfileArg::NonCommercial)]
    pub profile: ProfileArg,
    /// Pace mode applied to the VFX preview stage.
    #[arg(long, value_enum, default_value_t = PaceArg::FastTurbo)]
    pub pace: PaceArg,
    /// World album driving the adaptive music director stage.
    #[arg(long, value_enum, default_value_t = AlbumArg::Pnc)]
    pub album: AlbumArg,
    /// Optional staging root directory for emitted card and Voicebox artifacts.
    #[arg(long)]
    pub out_dir: Option<PathBuf>,
    /// Optional path where the signed JSON workflow manifest will be written.
    #[arg(long)]
    pub manifest_out: Option<PathBuf>,
    /// Require fail-closed commercial voice gate clearance even if profile is non-commercial.
    #[arg(long)]
    pub strict_commercial: bool,
}
