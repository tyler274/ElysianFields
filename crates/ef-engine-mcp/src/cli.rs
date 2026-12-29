//! Declarative `clap 4.6` developer CLI parser and dispatcher for `ef-cli`.

use std::fs;
use std::path::{Path, PathBuf};

use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};
use serde_json::{Map, Value, json};

use crate::tools::{DEFAULT_MAX_NON_LFS_BYTES, call_tool, list_tool_definitions};

/// Output formatting preference selected via `--json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliOutputMode {
    /// Human-readable text summary.
    Human,
    /// Pretty-printed JSON stdout.
    Json,
}

impl CliOutputMode {
    const fn from_json(json: bool) -> Self {
        if json { Self::Json } else { Self::Human }
    }
}

/// Supported preset selectors for `ef-cli engine layers`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum LayerPreset {
    /// *Blood Moon* + *Urborg* CR 613.8 acyclic dependency.
    #[value(name = "blood-moon", alias = "blood_moon")]
    BloodMoonUrborg,
    /// *Humility* + *Opalescence* CR 613.8b cycle fallback.
    #[value(name = "humility", alias = "humility_opalescence")]
    HumilityOpalescence,
}

/// Supported edit execution mode for `ef-cli scene edit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditExecutionMode {
    /// Commit the edit and emit the updated scene document.
    Apply,
    /// Validate and preview digest changes without committing.
    DryRun,
}

fn val_str<T: ValueEnum>(value: T) -> String {
    value
        .to_possible_value()
        .map_or_else(String::new, |pv| pv.get_name().to_owned())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum DistributionProfile {
    Commercial,
    #[value(name = "non-commercial", alias = "non_commercial")]
    NonCommercial,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum GizmoMode {
    Translate,
    Rotate,
    Scale,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum GizmoAxis {
    X,
    Y,
    Z,
    Xy,
    Xz,
    Yz,
    Uniform,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum RenderProfile {
    #[value(name = "desktop-120")]
    Desktop120,
    #[value(name = "desktop-60")]
    Desktop60,
    Handheld,
    Mobile,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum CardsInspectSet {
    Penacony,
    #[value(name = "penacony-set2")]
    PenaconySet2,
    Xianzhou,
    Amphoreus,
    Hss,
    #[value(name = "jarilo-vi")]
    JariloVi,
    All,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum CardsGenerateSet {
    Penacony,
    Hss,
    #[value(name = "jarilo-vi")]
    JariloVi,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum CardsScope {
    Mythics,
    Full,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum BakeSet {
    Penacony,
    #[value(name = "penacony-set2")]
    PenaconySet2,
    Xianzhou,
    Amphoreus,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum BakeScope {
    Sample,
    Mythics,
    Full,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ImportFormat {
    Auto,
    #[value(name = "mtgjson-set")]
    MtgjsonSet,
    #[value(name = "mtgjson-atomic")]
    MtgjsonAtomic,
    Scryfall,
    #[value(name = "hsr-custom")]
    HsrCustom,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum CompareScene {
    Card,
    Hosiery,
    Fishnet,
    Boss,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum CompareRenderMode {
    Tier1,
    Tier3,
    Tier4,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum CampaignWorld {
    #[value(name = "herta-space-station")]
    HertaSpaceStation,
    #[value(name = "jarilo-vi")]
    JariloVi,
    #[value(name = "xianzhou-luofu")]
    XianzhouLuofu,
    Penacony,
    Amphoreus,
    Planarcadia,
    All,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ScenarioCategory {
    All,
    Stack,
    Layers,
    Replacement,
    Loops,
    Commander,
    Multiplayer,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum SwissFormat {
    Cedh,
    Commander,
    Duel,
    Bo3,
}

fn parse_finite_f64_str(raw: &str) -> Result<String, String> {
    let parsed = raw
        .parse::<f64>()
        .map_err(|err| format!("invalid number '{raw}': {err}"))?;
    if !parsed.is_finite() {
        return Err(format!("non-finite number '{raw}'"));
    }
    Ok(raw.to_owned())
}

fn parse_non_negative_f64_str(raw: &str) -> Result<String, String> {
    let validated = parse_finite_f64_str(raw)?;
    if validated.parse::<f64>().is_ok_and(|v| v < 0.0) {
        return Err(format!("value must be non-negative ('{raw}')"));
    }
    Ok(validated)
}

/// Top-level declarative `clap` parser for `ef-cli`.
#[derive(Debug, Parser)]
#[command(
    name = "ef-cli",
    about = "Unified headless developer CLI for Elysian Fields (154 MCP tools)"
)]
struct EfCli {
    /// Emit pretty-printed JSON stdout.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Option<GroupCmd>,
}

macro_rules! unit_groups {
    ($($doc:literal, $Enum:ident, $(#[$vmeta:meta])* $Var:ident;)*) => {
        $(
            #[derive(Debug, Subcommand)]
            enum $Enum {
                #[doc = $doc]
                $(#[$vmeta])*
                $Var,
            }
        )*
    };
}

unit_groups! {
    "Verify the extended MTG mechanics suite.", MechanicsCmd, Verify;
    "Simulate a 4-player Commander lobby session.", LobbyCmd, Simulate;
    "Resolve offline voice cast cues.", VoiceCmd, Resolve;
    "Compile synchronized VFX choreography timelines.", VfxCmd, Compile;
    "Evaluate meta-progression state.", MetaCmd, Evaluate;
    "Simulate a delayed spectator broadcast.", SpectatorCmd, Broadcast;
    "Run the live 10-screen client loop smoke test.", ClientCmd, Loop;
    "Run the Stage3D theater player.", TheaterCmd, Play;
    "Run the 24-pod 4-player Commander AI playtest.", PlaytestCmd, #[command(name = "commander-ai")] CommanderAi;
    "Run the Loom async concurrency audit.", LoomCmd, Audit;
    "Validate all WGSL shaders.", ShaderCmd, Validate;
    "Plan virtual texture streaming and fence-pinned LRU.", StreamingCmd, #[command(name = "vt-plan")] VtPlan;
    "Verify static archetype ECS schedule soundness.", EcsCmd, #[command(name = "verify-schedule")] VerifySchedule;
    "Run the 6-mode playable shell showcase and save recovery check.", ShellCmd, Showcase;
    "Run the 6-mode interactive duel session showcase and replay check.", DuelCmd, Showcase;
    "Run the Bevy 0.20.1 live window bridge showcase.", BridgeCmd, Showcase;
    "Run the 28,000-card 23-layout offline catalog audit and ratchet check.", CatalogCmd, #[command(name = "audit-28k")] Audit28k;
    "Run the 4-platform release packager, SHA-256, and SPDX SBOM showcase.", ReleaseCmd, #[command(name = "package-showcase")] PackageShowcase;
    "Run the 5-profile desktop and Wasm (/elysianfields) runner showcase.", RunnerCmd, #[command(name = "desktop-wasm-showcase")] DesktopWasmShowcase;
    "Run the live AI director showcase across all 5 difficulty tiers with lethal and explainability checks.", AiCmd, #[command(name = "director-showcase")] DirectorShowcase;
    "Run the 8-player Booster Draft, 6-pack Sealed Pool, and HSR Planar Set draft showcase.", DraftCmd, #[command(name = "sealed-showcase")] SealedShowcase;
    "Run the ranked season ops showcase (Glicko-2, 4p zero-sum, rewards, soft reset, matchmaking, telemetry).", RankedCmd, #[command(name = "season-showcase")] SeasonShowcase;
    "Run the declarative Asset Studio CLI bridge workflow showcase across all 7 studio crates.", StudioCmd, #[command(name = "workflow-showcase")] WorkflowShowcase;
    "Run the authoritative 4-6p Commander pod server showcase (clocks, reconnect, redaction, directory).", MultiplayerCmd, #[command(name = "pod-showcase")] PodShowcase;
    "Run the versioned replay theater format showcase (EFRP, O(log K) seek parity, redaction, commentary).", ReplayCmd, #[command(name = "theater-showcase")] TheaterShowcase;
    "Run the deterministic Oracle rule compiler showcase and catalog-scale audit.", OracleCmd, #[command(name = "compiler-showcase")] CompilerShowcase;
    "Run the tabletop HUD UX showcase (1,024-token grouping, auto-tapper, LIFO stack hints).", UxCmd, #[command(name = "tabletop-hud-showcase")] TabletopHudShowcase;
    "Run the 5-lesson / 20-step tutorial campaign coach showcase.", TutorialCmd, #[command(name = "coach-showcase")] CoachShowcase;
    "Run the Inscryption-style 6-node genre transition bridge showcase.", GenreCmd, #[command(name = "bridge-showcase")] BridgeShowcase;
    "Run the dynamic board clarity governor showcase (1,024+ tokens, WCAG halos, 4p arrows, combo storm).", UiCmd, #[command(name = "board-clarity-showcase")] BoardClarityShowcase;
    "List all registered MCP tool definitions.", McpCmd, #[command(name = "list-tools")] ListTools;
}

#[derive(Debug, Subcommand)]
enum GroupCmd {
    /// Comprehensive Rules lookup.
    #[command(subcommand)]
    Cr(CrCmd),
    /// Headless rules engine inspection and stepping.
    #[command(subcommand)]
    Engine(EngineCmd),
    /// Multi-format simulation corpus runner.
    #[command(subcommand)]
    Corpus(CorpusCmd),
    /// Engine performance profiling.
    #[command(subcommand)]
    Perf(PerfCmd),
    /// CI verification gate.
    #[command(subcommand)]
    Ci(CiCmd),
    /// Single asset manifest validation.
    #[command(subcommand)]
    Asset(AssetCmd),
    /// Production asset baking, LFS audit, and staging plans.
    #[command(subcommand)]
    Assets(AssetsCmd),
    /// Scene Studio inspection, editing, scripts, and gizmos.
    #[command(subcommand)]
    Scene(SceneCmd),
    /// Render tier selection, viewport plans, and GPU pass descriptors.
    #[command(subcommand)]
    Render(RenderCmd),
    /// Humanoid skeleton retargeting.
    #[command(subcommand)]
    Rig(RigCmd),
    /// Card set inspection, generation, factory, and planar expansion audits.
    #[command(subcommand)]
    Cards(CardsCmd),
    /// MTG/HSR set importer, worklist planner, and bulk benchmarks.
    #[command(subcommand)]
    Import(ImportCmd),
    /// Cross-genre campaign hub inspection.
    #[command(subcommand)]
    Campaign(CampaignCmd),
    /// Differential rendering, gameplay, GUI, and GPU golden checks.
    #[command(subcommand)]
    Diff(DiffCmd),
    /// Tournament scenarios, multiplayer corpus, threat eval, and Swiss brackets.
    #[command(subcommand)]
    Tournament(TournamentCmd),
    /// Decklist parsing and London Mulligan simulation.
    #[command(subcommand)]
    Deck(DeckCmd),
    /// Arena table UX layout, parity matrix, telemetry HUD, and playable slice.
    #[command(subcommand)]
    Arena(ArenaCmd),
    /// Interactive match controller stepping.
    #[command(subcommand)]
    Match(MatchCmd),
    /// Bevy 3D tabletop runtime stepping.
    #[command(name = "bevy-3d", subcommand)]
    Bevy3d(Bevy3dCmd),
    /// Extended MTG mechanics verification suite.
    #[command(subcommand)]
    Mechanics(MechanicsCmd),
    /// 4-player Commander lobby simulation.
    #[command(subcommand)]
    Lobby(LobbyCmd),
    /// Story tutorial encounters and full campaign audits.
    #[command(subcommand)]
    Story(StoryCmd),
    /// Audio director stepping and commercial license audits.
    #[command(subcommand)]
    Audio(AudioCmd),
    /// Offline voice cast cue resolution.
    #[command(subcommand)]
    Voice(VoiceCmd),
    /// Synchronized VFX choreography compilation.
    #[command(subcommand)]
    Vfx(VfxCmd),
    /// Roguelike run simulation and daily challenge verification.
    #[command(subcommand)]
    Roguelike(RoguelikeCmd),
    /// PvPvE raccoon betrayal simulation.
    #[command(subcommand)]
    Pvpve(PvpveCmd),
    /// Meta-progression evaluation.
    #[command(subcommand)]
    Meta(MetaCmd),
    /// Extended QA soak and milestone readiness gates (G25-G49).
    #[command(subcommand)]
    Qa(QaCmd),
    /// Delayed spectator broadcast simulation.
    #[command(subcommand)]
    Spectator(SpectatorCmd),
    /// Live 10-screen client loop smoke test.
    #[command(subcommand)]
    Client(ClientCmd),
    /// Stage3D theater player simulation.
    #[command(subcommand)]
    Theater(TheaterCmd),
    /// 4-player Commander AI playtest harness.
    #[command(subcommand)]
    Playtest(PlaytestCmd),
    /// Authoritative network session sync simulation.
    #[command(subcommand)]
    Net(NetCmd),
    /// GPU arena lifecycle verification and offscreen capture.
    #[command(subcommand)]
    Gpu(GpuCmd),
    /// Formal invariant suite and proof-ratchet summary.
    #[command(subcommand)]
    Formal(FormalCmd),
    /// Loom async concurrency audit.
    #[command(subcommand)]
    Loom(LoomCmd),
    /// WGSL shader validation.
    #[command(subcommand)]
    Shader(ShaderCmd),
    /// Neural rendering frontier evaluations (G30).
    #[command(subcommand)]
    Frontier(FrontierCmd),
    /// Virtual geometry meshlet DAG and residency pool audits (G31).
    #[command(subcommand)]
    Vgeom(VgeomCmd),
    /// Virtual texture streaming planning (G31).
    #[command(subcommand)]
    Streaming(StreamingCmd),
    /// Solari 0.20 lighting, PSR, and envmap VRPT audits (G32).
    #[command(subcommand)]
    Solari(SolariCmd),
    /// Static archetype ECS schedule verification (G33).
    #[command(subcommand)]
    Ecs(EcsCmd),
    /// GPU-resident sub-ECS swarm soak and FrameStatGpu ring audits (G33).
    #[command(subcommand)]
    Swarms(SwarmsCmd),
    /// Full CR 613/614-616/727 rules parity and exact replacement DAG audits (G34-G35).
    #[command(subcommand)]
    Rules(RulesCmd),
    /// 6-mode playable shell launcher, save recovery, and input routing (G35).
    #[command(subcommand)]
    Shell(ShellCmd),
    /// 6-mode interactive duel session showcase (G36).
    #[command(subcommand)]
    Duel(DuelCmd),
    /// Bevy 0.20.1 live window bridge showcase (G36).
    #[command(subcommand)]
    Bridge(BridgeCmd),
    /// 28,000-card catalog scale audit and coverage ratchet (G38).
    #[command(subcommand)]
    Catalog(CatalogCmd),
    /// Multi-platform release packaging, SHA-256, and SPDX SBOM audit (G38).
    #[command(subcommand)]
    Release(ReleaseCmd),
    /// Unified desktop and Wasm (/elysianfields) launch profile runner (G38).
    #[command(subcommand)]
    Runner(RunnerCmd),
    /// Tactical live AI director showcase and explainability (G39).
    #[command(subcommand)]
    Ai(AiCmd),
    /// 8-player Booster Draft and 6-pack Sealed Pool engine (G39).
    #[command(subcommand)]
    Draft(DraftCmd),
    /// Ranked season ladders, Glicko-2 ratings, matchmaking, and telemetry (G39).
    #[command(subcommand)]
    Ranked(RankedCmd),
    /// Declarative Asset Studio CLI bridge workflow showcase (G40).
    #[command(subcommand)]
    Studio(StudioCmd),
    /// Full-card Commander deck harvester, XMage/log oracle, and 28k set-cover corpus (G41).
    #[command(subcommand)]
    Commander(CommanderCmd),
    /// Authoritative 4-6p Commander pod server showcase (G42).
    #[command(subcommand)]
    Multiplayer(MultiplayerCmd),
    /// Versioned replay theater format showcase (G42).
    #[command(subcommand)]
    Replay(ReplayCmd),
    /// VRM summon rig, HSR-MD Stage3D compiler, and holographic summon director showcases (G43, G46, G47).
    #[command(subcommand)]
    Stage(StageCmd),
    /// Deterministic Oracle text to typed IR rule compiler showcase (G44).
    #[command(subcommand)]
    Oracle(OracleCmd),
    /// Tabletop HUD UX showcase (G45).
    #[command(subcommand)]
    Ux(UxCmd),
    /// Progressive tutorial campaign coach showcase (G45).
    #[command(subcommand)]
    Tutorial(TutorialCmd),
    /// Inscryption-style 6-node genre transition bridge showcase (G46).
    #[command(subcommand)]
    Genre(GenreCmd),
    /// Dynamic board clarity governor showcase (G47).
    #[command(subcommand)]
    Ui(UiCmd),
    /// MCP server inspection.
    #[command(subcommand)]
    Mcp(McpCmd),
}

#[derive(Debug, Subcommand)]
enum CrCmd {
    /// Look up a Comprehensive Rules entry by rule ID or query.
    Lookup {
        rule_id: String,
        #[arg(long)]
        rules: Option<PathBuf>,
    },
}
#[derive(Debug, Subcommand)]
enum EngineCmd {
    /// Inspect the default headless game state.
    Inspect,
    /// Advance the headless simulation.
    Step {
        #[arg(long, default_value_t = 1)]
        steps: u64,
    },
    /// Explain CR 613 layer dependency resolution for a preset.
    Layers {
        #[arg(long, value_enum, default_value_t = LayerPreset::BloodMoonUrborg)]
        preset: LayerPreset,
    },
    /// Run a recursive subgame depth-guard test.
    Subgame {
        #[arg(long, default_value_t = 2)]
        depth: u64,
        #[arg(long, default_value_t = 3)]
        max_depth: u64,
    },
}
#[derive(Debug, Subcommand)]
enum CorpusCmd {
    /// Run the multi-format simulation corpus.
    Run {
        #[arg(long, default_value_t = 20)]
        games_per_format: u64,
        #[arg(long)]
        seed: Option<u64>,
    },
    /// Run the 5-source offline corpus ingestor bridge showcase (G45).
    #[command(name = "ingestor-showcase")]
    IngestorShowcase,
    /// Run the cross-card wild-card Commander permutation matrix showcase (G48).
    #[command(name = "permutation-matrix-showcase")]
    PermutationMatrixShowcase,
}
#[derive(Debug, Subcommand)]
enum PerfCmd {
    /// Profile engine performance against an optional baseline.
    Profile {
        #[arg(long)]
        baseline: Option<PathBuf>,
    },
}
#[derive(Debug, Subcommand)]
enum CiCmd {
    /// Run the full CI verification gate (133 checks).
    Verify {
        #[arg(long)]
        rules: Option<PathBuf>,
        #[arg(long)]
        baseline: Option<PathBuf>,
        #[arg(long)]
        games_per_format: Option<u64>,
    },
}
#[derive(Debug, Subcommand)]
enum AssetCmd {
    /// Validate an asset pipeline manifest JSON file.
    Validate {
        #[arg(long)]
        manifest: PathBuf,
        #[arg(long, value_enum, default_value_t = DistributionProfile::Commercial)]
        profile: DistributionProfile,
    },
}
#[derive(Debug, Subcommand)]
enum AssetsCmd {
    /// Bake production assets for a set.
    Bake {
        #[arg(long, value_enum, default_value_t = BakeSet::PenaconySet2)]
        set: BakeSet,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, value_enum, default_value_t = BakeScope::Sample)]
        scope: BakeScope,
        #[arg(long, value_enum, default_value_t = DistributionProfile::NonCommercial)]
        profile: DistributionProfile,
    },
    /// Audit asset directory for Git-LFS policy compliance.
    #[command(name = "audit-lfs")]
    AuditLfs {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long)]
        gitattributes: Option<PathBuf>,
        #[arg(long)]
        virtual_prefix: Option<String>,
        #[arg(long, default_value_t = DEFAULT_MAX_NON_LFS_BYTES)]
        max_non_lfs_bytes: u64,
    },
    /// Build a dry-run Git-LFS promotion plan.
    #[command(name = "lfs-plan")]
    LfsPlan {
        #[arg(long)]
        source: PathBuf,
        #[arg(long)]
        set: String,
        #[arg(long)]
        stage_dir: Option<PathBuf>,
    },
}
#[derive(Debug, Subcommand)]
enum SceneCmd {
    /// Validate and inspect a Scene Studio document.
    Inspect {
        #[arg(long)]
        scene: PathBuf,
    },
    /// Apply or preview a SceneEditCommand against a scene document.
    Edit {
        #[arg(long)]
        scene: PathBuf,
        #[arg(long)]
        command: PathBuf,
        #[arg(long)]
        dry_run: bool,
    },
    /// Validate a Scene Studio script graph DAG.
    #[command(name = "validate-script")]
    ValidateScript {
        #[arg(long)]
        graph: PathBuf,
    },
    /// Apply a transform gizmo edit to a scene node.
    Gizmo {
        #[arg(long)]
        scene: PathBuf,
        #[arg(long)]
        node: String,
        #[arg(long, value_enum)]
        mode: GizmoMode,
        #[arg(long, value_enum)]
        axis: GizmoAxis,
        #[arg(long, allow_hyphen_values = true, value_parser = parse_finite_f64_str)]
        delta: String,
        #[arg(long, allow_hyphen_values = true, value_parser = parse_non_negative_f64_str)]
        snap_step: Option<String>,
    },
}
#[derive(Debug, Subcommand)]
enum RenderCmd {
    /// Select and verify a render tier profile.
    Check {
        #[arg(long, value_enum, default_value_t = RenderProfile::Desktop120)]
        profile: RenderProfile,
    },
    /// Plan multi-platform viewport render graphs.
    #[command(name = "viewport-plan")]
    ViewportPlan {
        #[arg(long)]
        target: Option<String>,
        #[arg(long)]
        width: Option<u64>,
        #[arg(long)]
        height: Option<u64>,
        #[arg(long)]
        heroes: Option<u64>,
    },
    /// Build wgpu pass-descriptor bridge specs.
    #[command(name = "wgpu-descriptors")]
    WgpuDescriptors,
    /// Inspect Bevy 0.20.1 RenderGraph & RTXDI 3.0 policies.
    #[command(name = "bevy-graph")]
    BevyGraph,
    /// Run the RTX 4090 / CPU fallback Scenes 7 & 8 XPBD cloth and LSS hair compute showcase.
    #[command(name = "cloth-hair-showcase")]
    ClothHairShowcase,
    /// Run the RTX 4090 / CPU fallback Scenes 9 & 10 path-traced tabletop and hosiery optics II showcase (G43).
    #[command(name = "pathtrace-tabletop-showcase")]
    PathtraceTabletopShowcase,
    /// Run the vendor-agnostic upscaler and frame-generation bridge showcase (G43).
    #[command(name = "upscaler-framegen-showcase")]
    UpscalerFramegenShowcase,
    /// Run the RTX 4090 / CPU fallback Scene 11 volumetric holographic summon showcase (G47).
    #[command(name = "scene11-holo-showcase")]
    Scene11HoloShowcase,
}
#[derive(Debug, Subcommand)]
enum RigCmd {
    /// Retarget a 19-bone humanoid animation clip.
    Retarget {
        #[arg(long, allow_hyphen_values = true, value_parser = parse_finite_f64_str)]
        source_scale: Option<String>,
        #[arg(long, allow_hyphen_values = true, value_parser = parse_finite_f64_str)]
        target_scale: Option<String>,
        #[arg(long)]
        gesture: Option<String>,
    },
}
#[derive(Debug, Subcommand)]
enum CardsCmd {
    /// Inspect an HSR card set catalog and optionally simulate a draft.
    Inspect {
        #[arg(long, value_enum, default_value_t = CardsInspectSet::Penacony)]
        set: CardsInspectSet,
        #[arg(long)]
        draft_sim: bool,
        #[arg(long)]
        seed: Option<u64>,
    },
    /// Generate headless card assets for a set.
    Generate {
        #[arg(long, value_enum, default_value_t = CardsGenerateSet::Penacony)]
        set: CardsGenerateSet,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, value_enum, default_value_t = CardsScope::Mythics)]
        scope: CardsScope,
        #[arg(long, value_enum, default_value_t = DistributionProfile::NonCommercial)]
        profile: DistributionProfile,
    },
    /// Compile a universal card factory batch.
    Factory {
        #[arg(long)]
        cards: Option<String>,
    },
    /// Audit the +60 HSR planar expansion catalog.
    #[command(name = "expansion-audit")]
    ExpansionAudit,
}
#[derive(Debug, Subcommand)]
enum ImportCmd {
    /// Import an offline MTG/HSR set JSON file.
    Set {
        #[arg(long)]
        input: PathBuf,
        #[arg(long, value_enum, default_value_t = ImportFormat::Auto)]
        format: ImportFormat,
        #[arg(long)]
        out_worklist: Option<PathBuf>,
        #[arg(long)]
        out_rust: Option<PathBuf>,
        #[arg(long, default_value_t = 4)]
        lanes: u64,
    },
    /// Plan a swarm rule worklist for an offline set JSON file.
    Worklist {
        #[arg(long)]
        input: PathBuf,
        #[arg(long, value_enum, default_value_t = ImportFormat::Auto)]
        format: ImportFormat,
        #[arg(long, default_value_t = 4)]
        lanes: u64,
    },
    /// Run a bulk MTGJSON campaign benchmark.
    #[command(name = "bulk-benchmark")]
    BulkBenchmark {
        #[arg(long)]
        lanes: Option<u64>,
        #[arg(long)]
        batch_size: Option<u64>,
        #[arg(long)]
        scale: Option<u64>,
    },
    /// Build a resumable multi-set ingest plan.
    #[command(name = "multi-set-plan")]
    MultiSetPlan,
}
#[derive(Debug, Subcommand)]
enum CampaignCmd {
    /// Inspect meta-campaign state for one or all worlds.
    Inspect {
        #[arg(long, value_enum, default_value_t = CampaignWorld::All)]
        world: CampaignWorld,
    },
}
#[derive(Debug, Subcommand)]
enum DiffCmd {
    /// Run differential rendering suite.
    Render {
        #[arg(long)]
        resolution: Option<u64>,
        #[arg(long)]
        out_heatmaps: Option<PathBuf>,
    },
    /// Run differential gameplay fuzz suite.
    Gameplay {
        #[arg(long)]
        fuzz_seeds: Option<u64>,
        #[arg(long)]
        steps: Option<u64>,
        #[arg(long)]
        seed: Option<u64>,
    },
    /// Run headless GUI differential suite.
    Gui,
    /// Compare a rendered scene frame against its baseline.
    #[command(name = "compare-frames")]
    CompareFrames {
        #[arg(long, value_enum)]
        scene: CompareScene,
        #[arg(long, value_enum, default_value_t = CompareRenderMode::Tier3)]
        mode: CompareRenderMode,
        #[arg(long)]
        resolution: Option<u64>,
        #[arg(long, allow_hyphen_values = true, value_parser = parse_non_negative_f64_str)]
        perturbation: Option<String>,
    },
    /// Ratchet multi-backend GPU golden captures.
    #[command(name = "gpu-golden")]
    GpuGolden {
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        resolution: Option<u64>,
        #[arg(long, allow_hyphen_values = true, value_parser = parse_non_negative_f64_str)]
        perturbation: Option<String>,
    },
}
#[derive(Debug, Subcommand)]
enum TournamentCmd {
    /// Run tournament rules scenarios.
    Scenarios {
        #[arg(long, value_enum, default_value_t = ScenarioCategory::All)]
        category: ScenarioCategory,
    },
    /// Run the multiplayer tournament corpus.
    Corpus {
        #[arg(long)]
        games_per_format: Option<u64>,
        #[arg(long)]
        seed: Option<u64>,
    },
    /// Evaluate table threat heuristics.
    Threats {
        #[arg(long)]
        seats: Option<u64>,
        #[arg(long)]
        seed: Option<u64>,
    },
    /// Run a Swiss tournament bracket simulation.
    Swiss {
        #[arg(long)]
        players: Option<u64>,
        #[arg(long)]
        rounds: Option<u64>,
        #[arg(long, value_enum, default_value_t = SwissFormat::Cedh)]
        format: SwissFormat,
        #[arg(long)]
        seed: Option<u64>,
    },
}
#[derive(Debug, Subcommand)]
enum DeckCmd {
    /// Parse a decklist and simulate London Mulligan decisions.
    #[command(name = "parse-mulligan")]
    ParseMulligan {
        #[arg(long, default_value = "standard")]
        format: String,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long)]
        mulligans: Option<u64>,
        #[arg(long)]
        free_first: bool,
        #[arg(long)]
        file: Option<PathBuf>,
    },
}
#[derive(Debug, Args)]
struct StressFlags {
    /// Enable token-swarm stress mode (default).
    #[arg(long, overrides_with = "no_stress")]
    stress: bool,
    /// Disable token-swarm stress mode.
    #[arg(long = "no-stress", overrides_with = "stress")]
    no_stress: bool,
}
#[derive(Debug, Subcommand)]
enum ArenaCmd {
    /// Render an Arena table UX layout plan.
    Layout {
        #[arg(long, default_value = "4p-commander")]
        mode: String,
        #[arg(long, default_value = "cinematic_3d")]
        clarity: String,
        #[command(flatten)]
        stress_flags: StressFlags,
        #[arg(long)]
        tokens: Option<u64>,
        #[arg(long)]
        triggers: Option<u64>,
    },
    /// Check the 6-axis Arena parity matrix.
    Parity,
    /// Run the Arena telemetry HUD accessibility & LOD audit.
    #[command(name = "telemetry-hud")]
    TelemetryHud,
    /// Run the live playable Arena vertical slice.
    #[command(name = "playable-slice")]
    PlayableSlice,
}
#[derive(Debug, Subcommand)]
enum MatchCmd {
    /// Step the interactive match controller.
    Step {
        #[arg(long, default_value = "bo3-1v1")]
        format: String,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long, default_value = "tactical_flat_overlay")]
        clarity: String,
        #[arg(long)]
        split: Option<u64>,
    },
}
#[derive(Debug, Subcommand)]
enum Bevy3dCmd {
    /// Step the Bevy 3D tabletop runtime scene.
    Step {
        #[arg(long)]
        tokens: Option<u64>,
        #[arg(long)]
        max_hero: Option<u64>,
        #[arg(long)]
        max_total: Option<u64>,
    },
}
#[derive(Debug, Subcommand)]
enum StoryCmd {
    /// Run a story tutorial encounter.
    Run,
    /// Audit the complete 51-act / 416-card HSR story campaign.
    #[command(name = "campaign-audit")]
    CampaignAudit,
}
#[derive(Debug, Subcommand)]
enum AudioCmd {
    /// Step the audio director.
    Step,
    /// Audit commercial audio licensing gates.
    #[command(name = "license-audit")]
    LicenseAudit {
        #[arg(long, value_enum)]
        profile: Option<DistributionProfile>,
    },
    /// Run the offline HOYO-MiX & Voicebox audio playback bridge showcase.
    #[command(name = "playback-showcase")]
    PlaybackShowcase,
    /// Run the 3D VBAP 5.1 + Woodworth ITD spatial audio director showcase (G42).
    #[command(name = "spatial-showcase")]
    SpatialShowcase,
    /// Run the calibre-studio audiobook cast export and licensing gate showcase (G46).
    #[command(name = "cast-export-showcase")]
    CastExportShowcase,
}
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Subcommand)]
enum StageCmd {
    /// Run the VRM summon rig, spring-bone, and hosiery/foil material bridge showcase (G43).
    #[command(name = "vrm-summon-showcase")]
    VrmSummonShowcase,
    /// Run the dual-format HSR-MD Stage3D compiler and Spoiler Firewall showcase (G46).
    #[command(name = "hsrmd-compile-showcase")]
    HsrmdCompileShowcase,
    /// Run the holographic summon director choreography and 0 ms skip showcase (G47).
    #[command(name = "holo-summon-showcase")]
    HoloSummonShowcase,
}
#[derive(Debug, Subcommand)]
enum NetCmd {
    /// Run authoritative network session sync verification.
    #[command(name = "session-sync")]
    SessionSync,
    /// Run the framed 4-player Commander & PvPvE network transport showcase.
    #[command(name = "transport-showcase")]
    TransportShowcase,
}
#[derive(Debug, Subcommand)]
enum RoguelikeCmd {
    /// Simulate a roguelike run.
    Simulate {
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long, value_parser = clap::value_parser!(u8).range(0..=20))]
        ascension: Option<u8>,
    },
    /// Verify a daily challenge seed and action log.
    #[command(name = "verify-daily")]
    VerifyDaily {
        #[arg(long)]
        seed_key: Option<String>,
        #[arg(long)]
        actions: Option<String>,
    },
    /// Run the Divergent Universe 12-Path equation engine showcase (G49).
    #[command(name = "divergent-equations-showcase")]
    DivergentEquationsShowcase,
    /// Run the Currency Wars conserved integer market and blind auction showcase (G49).
    #[command(name = "currency-wars-market-showcase")]
    CurrencyWarsMarketShowcase,
}
#[derive(Debug, Subcommand)]
enum PvpveCmd {
    /// Simulate the PvPvE raccoon betrayal engine.
    Simulate {
        #[arg(long)]
        seed: Option<u64>,
    },
    /// Run the Trashy Raccoon 1v3 betrayal director and 200-raid fairness soak showcase (G49).
    #[command(name = "raccoon-betrayal-showcase")]
    RaccoonBetrayalShowcase,
}
#[derive(Debug, Subcommand)]
enum QaCmd {
    /// Run the 11-axis extended QA soak.
    #[command(name = "extended-soak")]
    ExtendedSoak {
        #[arg(long)]
        seed: Option<u64>,
    },
    /// Check the release readiness scorecard.
    Readiness {
        #[arg(long)]
        seed: Option<u64>,
    },
    /// Check G25 platform readiness.
    #[command(name = "g25-readiness")]
    G25Readiness,
    /// Check G26 playable vertical readiness.
    #[command(name = "g26-readiness")]
    G26Readiness,
    /// Check G27 expansion/sync/HUD readiness.
    #[command(name = "g27-readiness")]
    G27Readiness,
    /// Check G28 formal verification readiness.
    #[command(name = "g28-readiness")]
    G28Readiness,
    /// Check G29 live renderer readiness.
    #[command(name = "g29-readiness")]
    G29Readiness,
    /// Check G30 neural rendering frontier readiness.
    #[command(name = "g30-readiness")]
    G30Readiness,
    /// Check G31 virtual-geometry/streaming readiness.
    #[command(name = "g31-readiness")]
    G31Readiness,
    /// Check G32 Solari lighting readiness.
    #[command(name = "g32-readiness")]
    G32Readiness,
    /// Check G33 formal ECS/swarms readiness.
    #[command(name = "g33-readiness")]
    G33Readiness,
    /// Check G34 full-rules/campaign readiness.
    #[command(name = "g34-readiness")]
    G34Readiness,
    /// Check G35 clap shell, exact DAG, and formal expansion readiness.
    #[command(name = "g35-readiness")]
    G35Readiness,
    /// Check G36 interactive playable, live window bridge, and 6-scene GPU readiness.
    #[command(name = "g36-readiness")]
    G36Readiness,
    /// Check G37 live multiplayer transport, audio playback bridge, and Formal Proof Ratchet III readiness.
    #[command(name = "g37-readiness")]
    G37Readiness,
    /// Check G38 28k catalog audit, 4-platform release packager, and desktop/Wasm runner readiness.
    #[command(name = "g38-readiness")]
    G38Readiness,
    /// Check G39 live AI director, 8-player draft/sealed engine, and ranked season ops readiness.
    #[command(name = "g39-readiness")]
    G39Readiness,
    /// Check G40 Formal Proof Ratchet IV summary (Kani 30, Verus 54/88 VCs, Lean 84, 0 escapes).
    #[command(name = "g40-fv4-summary")]
    G40Fv4Summary,
    /// Check G40 RTX 4090 cloth/hair compute, Asset Studio CLI bridge, and Formal Proof Ratchet IV readiness.
    #[command(name = "g40-readiness")]
    G40Readiness,
    /// Check G41 Commander deck harvester, XMage/log differential oracle, and 28k full-card corpus readiness.
    #[command(name = "g41-readiness")]
    G41Readiness,
    /// Check G42 multiplayer pod server, 3D spatial audio director, and replay theater format readiness.
    #[command(name = "g42-readiness")]
    G42Readiness,
    /// Check G43 path-traced tabletop, upscaler/frame-generation bridge, and VRM summon rig readiness.
    #[command(name = "g43-readiness")]
    G43Readiness,
    /// Check G44 Formal Proof Ratchet V summary (Kani 34, Verus 66, Lean 105, 0 escapes).
    #[command(name = "g44-fv5-summary")]
    G44Fv5Summary,
    /// Check G44 Oracle rule compiler, 1,000-pod Commander chaos simulator, and Formal Proof Ratchet V readiness.
    #[command(name = "g44-readiness")]
    G44Readiness,
    /// Check G45 tabletop HUD UX, tutorial campaign coach, and offline corpus ingestor bridge readiness.
    #[command(name = "g45-readiness")]
    G45Readiness,
    /// Check G46 HSR-MD Stage3D compiler, audiobook cast export, and Inscryption genre bridge readiness.
    #[command(name = "g46-readiness")]
    G46Readiness,
    /// Check G47 holographic summon director, GPU Scene 11, and board clarity governor readiness.
    #[command(name = "g47-readiness")]
    G47Readiness,
    /// Check G48 recursive subgames, CR 613 layer dependency solver, and permutation matrix readiness.
    #[command(name = "g48-readiness")]
    G48Readiness,
    /// Check G49 Divergent Universe equations, Currency Wars market, and Trashy Raccoon 1v3 director readiness.
    #[command(name = "g49-readiness")]
    G49Readiness,
    /// Audit Formal Proof Ratchet VI (FV6) across Kani, Verus, Lean 4, and Loom 0.7.
    #[command(name = "formal-ratchet-vi-showcase")]
    FormalRatchetViShowcase,
    /// Run unified 3-domain differential regression harness across render, gameplay, and GUI/AccessKit.
    #[command(name = "diff-triad-showcase")]
    DiffTriadShowcase,
    /// Run end-to-end live release readiness gate scorecard across counts, FV6, corpus, packaging, and voice licensing.
    #[command(name = "live-release-gate-showcase")]
    LiveReleaseGateShowcase,
    /// Check G50 Formal Proof Ratchet VI, differential triad harness, and live release gate readiness.
    #[command(name = "g50-readiness")]
    G50Readiness,
    /// Run ef-decklist-import showcase across external Commander decklist formats.
    #[command(name = "decklist-import-report")]
    DecklistImportReport,
    /// Run ef-commander-dedicated-server loopback showcase.
    #[command(name = "dedicated-server-report")]
    DedicatedServerReport,
    /// Return ef-swarm-worktree orchestrator showcase metadata.
    #[command(name = "worktree-orchestrator-report")]
    WorktreeOrchestratorReport,
    /// Run ef-design-workbench parallel pack merge and balance showcase.
    #[command(name = "design-workbench-report")]
    DesignWorkbenchReport,
    /// Run ef-card-renderer-core, ef-rich-card-text, and ef-mechanic-explainer showcases.
    #[command(name = "card-renderer-and-explainer-report")]
    CardRendererAndExplainerReport,
    /// Run story, roguelike, raccoon betrayal, smart bots, and interactive tutorial showcases.
    #[command(name = "playable-modes-hub-report")]
    PlayableModesHubReport,
}
#[derive(Debug, Subcommand)]
enum GpuCmd {
    /// Verify GPU arena lifecycle and zero-leak soak.
    #[command(name = "arena-verify")]
    ArenaVerify,
    /// Run the 4-scene offscreen GPU capture suite.
    #[command(name = "offscreen-capture")]
    OffscreenCapture,
    /// Audit all 6 offscreen GPU scenes (canonical 4 + Scene 5 swarm compute + Scene 6 hosiery PSR).
    #[command(name = "offscreen-6-scenes")]
    Offscreen6Scenes,
}
#[derive(Debug, Subcommand)]
enum FormalCmd {
    /// Run the formal invariant proof suite.
    Invariants,
    /// Check the formal proof-ratchet summary.
    #[command(name = "proof-ratchet")]
    ProofRatchet,
    /// Audit G35 expanded Kani and Loom formal counts.
    #[command(name = "g35-expansion")]
    G35Expansion,
    /// Audit Formal Proof Ratchet III (Kani, Verus, and Lean 4.35.0 counts).
    #[command(name = "ratchet-3")]
    Ratchet3,
}
#[derive(Debug, Subcommand)]
enum RulesCmd {
    /// Run the full CR 613/614-616/727 rules parity audit.
    #[command(name = "full-audit")]
    FullAudit,
    /// Verify the exact CR 616 replacement DAG solver.
    #[command(name = "exact-dag")]
    ExactDag,
    /// Run the deep nested CR 727 recursive subgame engine showcase (G48).
    #[command(name = "recursive-subgame-showcase")]
    RecursiveSubgameShowcase,
    /// Run the full CR 613.1-613.11 / CR 613.8 layer dependency solver showcase (G48).
    #[command(name = "layer-dependency-showcase")]
    LayerDependencyShowcase,
}
#[derive(Debug, Subcommand)]
enum FrontierCmd {
    /// Evaluate TTB-DVSM view synthesis.
    Dvsm,
    /// Build DiffusionRenderer relight manifest.
    #[command(name = "diffusion-relight")]
    DiffusionRelight,
    /// Audit LSS hair/hosiery and coop-vec neural BRDFs.
    #[command(name = "lss-brdf")]
    LssBrdf,
}
#[derive(Debug, Subcommand)]
enum VgeomCmd {
    /// Build meshlet DAG and LOD cut.
    #[command(name = "lod-cut")]
    LodCut,
    /// Audit skinned meshlet 64 KB residency pool.
    #[command(name = "pool-audit")]
    PoolAudit,
}
#[derive(Debug, Subcommand)]
enum SolariCmd {
    /// Evaluate Solari 0.20 lighting policy.
    Policy,
    /// Audit Solari dual-TLAS ping-pong and PSR routing.
    #[command(name = "psr-audit")]
    PsrAudit,
    /// Plan envmap CDF NEE and VRPT ray budgets.
    #[command(name = "envmap-vrpt")]
    EnvmapVrpt,
}
#[derive(Debug, Subcommand)]
enum SwarmsCmd {
    /// Run the GPU-resident sub-ECS swarm soak.
    Soak,
    /// Audit the 48 B FrameStatGpu ring and arena conservation.
    #[command(name = "framestat-audit")]
    FramestatAudit,
}

#[derive(Debug, Subcommand)]
enum CommanderCmd {
    /// Run the offline Moxfield/Archidekt/EDHREC/Spellbook Commander deck harvester showcase.
    #[command(name = "harvest-showcase")]
    Harvest,
    /// Run the offline XMage Java DSL transpiler and Card-Forge/MTGO/Cockatrice log oracle showcase.
    #[command(name = "xmage-oracle-showcase")]
    XmageOracle,
    /// Run the 28,000+ card greedy Commander set-cover, pairwise t=2 covering array, and ratchet showcase.
    #[command(name = "full-corpus-showcase")]
    FullCorpus,
    /// Run the 1,000-pod headless multiplayer Commander chaos simulator showcase (G44).
    #[command(name = "chaos-sim-showcase")]
    ChaosSimShowcase,
}

/// Structured command produced by [`parse_args`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliCommand {
    Help,
    CrLookup {
        query: String,
        rules_path: Option<PathBuf>,
        mode: CliOutputMode,
    },
    EngineInspect {
        mode: CliOutputMode,
    },
    EngineStep {
        steps: u64,
        mode: CliOutputMode,
    },
    EngineLayers {
        preset: LayerPreset,
        mode: CliOutputMode,
    },
    EngineSubgame {
        depth: u64,
        max_depth: u64,
        mode: CliOutputMode,
    },
    CorpusRun {
        games_per_format: u64,
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    PerfProfile {
        baseline_path: Option<PathBuf>,
        mode: CliOutputMode,
    },
    CiVerify {
        rules_path: Option<PathBuf>,
        baseline_path: Option<PathBuf>,
        games_per_format: Option<u64>,
        mode: CliOutputMode,
    },
    AssetValidate {
        manifest_path: PathBuf,
        profile: String,
        mode: CliOutputMode,
    },
    SceneInspect {
        scene_path: PathBuf,
        mode: CliOutputMode,
    },
    SceneEdit {
        scene_path: PathBuf,
        command_path: PathBuf,
        execution: EditExecutionMode,
        mode: CliOutputMode,
    },
    SceneValidateScript {
        graph_path: PathBuf,
        mode: CliOutputMode,
    },
    SceneGizmo {
        scene_path: PathBuf,
        node_id: String,
        gizmo_mode: String,
        axis: String,
        delta: String,
        snap_step: Option<String>,
        mode: CliOutputMode,
    },
    RenderCheck {
        profile: String,
        mode: CliOutputMode,
    },
    RigRetarget {
        source_scale: Option<String>,
        target_scale: Option<String>,
        gesture: Option<String>,
        mode: CliOutputMode,
    },
    CardsInspect {
        set: String,
        draft_sim: bool,
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    CardsGenerate {
        set: String,
        out_dir: PathBuf,
        scope: String,
        profile: String,
        mode: CliOutputMode,
    },
    ImportSet {
        input_path: PathBuf,
        format: String,
        out_worklist: Option<PathBuf>,
        out_rust: Option<PathBuf>,
        lanes: u64,
        mode: CliOutputMode,
    },
    ImportWorklist {
        input_path: PathBuf,
        format: String,
        lanes: u64,
        mode: CliOutputMode,
    },
    AssetsAuditLfs {
        dir: PathBuf,
        gitattributes_path: Option<PathBuf>,
        virtual_prefix: Option<String>,
        max_non_lfs_bytes: u64,
        mode: CliOutputMode,
    },
    DiffRender {
        resolution: Option<u64>,
        out_heatmaps: Option<PathBuf>,
        mode: CliOutputMode,
    },
    DiffGameplay {
        fuzz_seeds: Option<u64>,
        steps: Option<u64>,
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    DiffGui {
        mode: CliOutputMode,
    },
    DiffCompareFrames {
        scene: String,
        render_mode: String,
        resolution: Option<u64>,
        perturbation: Option<String>,
        mode: CliOutputMode,
    },
    CampaignInspect {
        world: String,
        mode: CliOutputMode,
    },
    AssetsBake {
        set: String,
        out_dir: PathBuf,
        scope: String,
        profile: String,
        mode: CliOutputMode,
    },
    ImportBulkBenchmark {
        lanes: Option<u64>,
        batch_size: Option<u64>,
        scale: Option<u64>,
        mode: CliOutputMode,
    },
    AssetsLfsPlan {
        source_dir: PathBuf,
        set_slug: String,
        stage_dir: Option<PathBuf>,
        mode: CliOutputMode,
    },
    DiffGpuGolden {
        out_dir: PathBuf,
        resolution: Option<u64>,
        perturbation: Option<String>,
        mode: CliOutputMode,
    },
    TournamentScenarios {
        category: String,
        mode: CliOutputMode,
    },
    TournamentCorpus {
        games_per_format: Option<u64>,
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    TournamentThreats {
        seats: Option<u64>,
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    TournamentSwiss {
        players: Option<u64>,
        rounds: Option<u64>,
        format: String,
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    DeckParseMulligan {
        format: String,
        seed: Option<u64>,
        mulligans: Option<u64>,
        free_first: bool,
        file: Option<PathBuf>,
        mode: CliOutputMode,
    },
    ArenaLayout {
        viewport_mode: String,
        clarity_mode: String,
        stress: bool,
        tokens: Option<u64>,
        triggers: Option<u64>,
        mode: CliOutputMode,
    },
    MatchStep {
        format: String,
        seed: Option<u64>,
        clarity_mode: String,
        split: Option<u64>,
        mode: CliOutputMode,
    },
    ArenaParity {
        mode: CliOutputMode,
    },
    Bevy3dStep {
        tokens: Option<u64>,
        max_hero: Option<u64>,
        max_total: Option<u64>,
        mode: CliOutputMode,
    },
    MechanicsVerify {
        mode: CliOutputMode,
    },
    LobbySimulate {
        mode: CliOutputMode,
    },
    StoryRun {
        mode: CliOutputMode,
    },
    AudioStep {
        mode: CliOutputMode,
    },
    AudioLicenseAudit {
        profile: Option<String>,
        mode: CliOutputMode,
    },
    VoiceResolve {
        mode: CliOutputMode,
    },
    VfxCompile {
        mode: CliOutputMode,
    },
    RoguelikeSimulate {
        seed: Option<u64>,
        ascension: Option<u8>,
        mode: CliOutputMode,
    },
    RoguelikeVerifyDaily {
        seed_key: Option<String>,
        actions_json: Option<String>,
        mode: CliOutputMode,
    },
    PvpveSimulate {
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    MetaEvaluate {
        mode: CliOutputMode,
    },
    CardsFactory {
        cards_json: Option<String>,
        mode: CliOutputMode,
    },
    RenderViewportPlan {
        target: Option<String>,
        width: Option<u64>,
        height: Option<u64>,
        heroes: Option<u64>,
        mode: CliOutputMode,
    },
    QaExtendedSoak {
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    QaReadiness {
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    RenderWgpuDescriptors {
        mode: CliOutputMode,
    },
    ImportMultiSetPlan {
        mode: CliOutputMode,
    },
    SpectatorBroadcast {
        mode: CliOutputMode,
    },
    QaG25Readiness {
        mode: CliOutputMode,
    },
    ClientLoop {
        mode: CliOutputMode,
    },
    TheaterPlay {
        mode: CliOutputMode,
    },
    PlaytestCommanderAi {
        mode: CliOutputMode,
    },
    QaG26Readiness {
        mode: CliOutputMode,
    },
    CardsExpansionAudit {
        mode: CliOutputMode,
    },
    NetSessionSync {
        mode: CliOutputMode,
    },
    ArenaTelemetryHud {
        mode: CliOutputMode,
    },
    QaG27Readiness {
        mode: CliOutputMode,
    },
    GpuArenaVerify {
        mode: CliOutputMode,
    },
    FormalInvariants {
        mode: CliOutputMode,
    },
    LoomAudit {
        mode: CliOutputMode,
    },
    FormalProofRatchet {
        mode: CliOutputMode,
    },
    QaG28Readiness {
        mode: CliOutputMode,
    },
    ShaderValidate {
        mode: CliOutputMode,
    },
    RenderBevyGraph {
        mode: CliOutputMode,
    },
    GpuOffscreenCapture {
        mode: CliOutputMode,
    },
    QaG29Readiness {
        mode: CliOutputMode,
    },
    FrontierDvsm {
        mode: CliOutputMode,
    },
    FrontierDiffusionRelight {
        mode: CliOutputMode,
    },
    FrontierLssBrdf {
        mode: CliOutputMode,
    },
    QaG30Readiness {
        mode: CliOutputMode,
    },
    VgeomLodCut {
        mode: CliOutputMode,
    },
    VgeomPoolAudit {
        mode: CliOutputMode,
    },
    StreamingVtPlan {
        mode: CliOutputMode,
    },
    QaG31Readiness {
        mode: CliOutputMode,
    },
    SolariPolicy {
        mode: CliOutputMode,
    },
    SolariPsrAudit {
        mode: CliOutputMode,
    },
    SolariEnvmapVrpt {
        mode: CliOutputMode,
    },
    QaG32Readiness {
        mode: CliOutputMode,
    },
    EcsVerifySchedule {
        mode: CliOutputMode,
    },
    SwarmsSoak {
        mode: CliOutputMode,
    },
    SwarmsFramestatAudit {
        mode: CliOutputMode,
    },
    QaG33Readiness {
        mode: CliOutputMode,
    },
    RulesFullAudit {
        mode: CliOutputMode,
    },
    ArenaPlayableSlice {
        mode: CliOutputMode,
    },
    StoryCampaignAudit {
        mode: CliOutputMode,
    },
    QaG34Readiness {
        mode: CliOutputMode,
    },
    ShellShowcase {
        mode: CliOutputMode,
    },
    RulesExactDag {
        mode: CliOutputMode,
    },
    FormalG35Expansion {
        mode: CliOutputMode,
    },
    QaG35Readiness {
        mode: CliOutputMode,
    },
    DuelShowcase {
        mode: CliOutputMode,
    },
    BridgeShowcase {
        mode: CliOutputMode,
    },
    GpuOffscreen6Scenes {
        mode: CliOutputMode,
    },
    QaG36Readiness {
        mode: CliOutputMode,
    },
    NetTransportShowcase {
        mode: CliOutputMode,
    },
    AudioPlaybackShowcase {
        mode: CliOutputMode,
    },
    FormalRatchet3 {
        mode: CliOutputMode,
    },
    QaG37Readiness {
        mode: CliOutputMode,
    },
    CatalogAudit28k {
        mode: CliOutputMode,
    },
    ReleasePackageShowcase {
        mode: CliOutputMode,
    },
    RunnerDesktopWasmShowcase {
        mode: CliOutputMode,
    },
    QaG38Readiness {
        mode: CliOutputMode,
    },
    AiDirectorShowcase {
        mode: CliOutputMode,
    },
    DraftSealedShowcase {
        mode: CliOutputMode,
    },
    RankedSeasonShowcase {
        mode: CliOutputMode,
    },
    QaG39Readiness {
        mode: CliOutputMode,
    },
    RenderClothHairShowcase {
        mode: CliOutputMode,
    },
    StudioWorkflowShowcase {
        mode: CliOutputMode,
    },
    QaG40Fv4Summary {
        mode: CliOutputMode,
    },
    QaG40Readiness {
        mode: CliOutputMode,
    },
    CommanderHarvestShowcase {
        mode: CliOutputMode,
    },
    CommanderXmageOracleShowcase {
        mode: CliOutputMode,
    },
    CommanderFullCorpusShowcase {
        mode: CliOutputMode,
    },
    QaG41Readiness {
        mode: CliOutputMode,
    },
    MultiplayerPodShowcase {
        mode: CliOutputMode,
    },
    AudioSpatialShowcase {
        mode: CliOutputMode,
    },
    ReplayTheaterShowcase {
        mode: CliOutputMode,
    },
    QaG42Readiness {
        mode: CliOutputMode,
    },
    RenderPathtraceTabletopShowcase {
        mode: CliOutputMode,
    },
    RenderUpscalerFramegenShowcase {
        mode: CliOutputMode,
    },
    StageVrmSummonShowcase {
        mode: CliOutputMode,
    },
    QaG43Readiness {
        mode: CliOutputMode,
    },
    OracleCompilerShowcase {
        mode: CliOutputMode,
    },
    CommanderChaosSimShowcase {
        mode: CliOutputMode,
    },
    QaG44Fv5Summary {
        mode: CliOutputMode,
    },
    QaG44Readiness {
        mode: CliOutputMode,
    },
    UxTabletopHudShowcase {
        mode: CliOutputMode,
    },
    TutorialCoachShowcase {
        mode: CliOutputMode,
    },
    CorpusIngestorShowcase {
        mode: CliOutputMode,
    },
    QaG45Readiness {
        mode: CliOutputMode,
    },
    StageHsrmdCompileShowcase {
        mode: CliOutputMode,
    },
    AudioCastExportShowcase {
        mode: CliOutputMode,
    },
    GenreBridgeShowcase {
        mode: CliOutputMode,
    },
    QaG46Readiness {
        mode: CliOutputMode,
    },
    StageHoloSummonShowcase {
        mode: CliOutputMode,
    },
    RenderScene11HoloShowcase {
        mode: CliOutputMode,
    },
    UiBoardClarityShowcase {
        mode: CliOutputMode,
    },
    QaG47Readiness {
        mode: CliOutputMode,
    },
    RulesRecursiveSubgameShowcase {
        mode: CliOutputMode,
    },
    RulesLayerDependencyShowcase {
        mode: CliOutputMode,
    },
    CorpusPermutationMatrixShowcase {
        mode: CliOutputMode,
    },
    QaG48Readiness {
        mode: CliOutputMode,
    },
    RoguelikeDivergentEquationsShowcase {
        mode: CliOutputMode,
    },
    RoguelikeCurrencyWarsMarketShowcase {
        mode: CliOutputMode,
    },
    PvpveRaccoonBetrayalShowcase {
        mode: CliOutputMode,
    },
    QaG49Readiness {
        mode: CliOutputMode,
    },
    QaFormalRatchetViShowcase {
        mode: CliOutputMode,
    },
    QaDiffTriadShowcase {
        mode: CliOutputMode,
    },
    QaLiveReleaseGateShowcase {
        mode: CliOutputMode,
    },
    QaG50Readiness {
        mode: CliOutputMode,
    },
    QaDecklistImportReport {
        mode: CliOutputMode,
    },
    QaDedicatedServerReport {
        mode: CliOutputMode,
    },
    QaWorktreeOrchestratorReport {
        mode: CliOutputMode,
    },
    QaDesignWorkbenchReport {
        mode: CliOutputMode,
    },
    QaCardRendererAndExplainerReport {
        mode: CliOutputMode,
    },
    QaPlayableModesHubReport {
        mode: CliOutputMode,
    },
    McpListTools {
        mode: CliOutputMode,
    },
}

/// Deterministic exit code and rendered output returned by [`run_cli`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliRunResult {
    /// Exit status (`0` OK, `1` check failed, `2` usage error).
    pub exit_code: i32,
    /// Rendered stdout (or stderr message on usage error).
    pub output: String,
}

impl GroupCmd {
    #[allow(clippy::too_many_lines)]
    fn into_cli_command(self, mode: CliOutputMode) -> CliCommand {
        match self {
            Self::Cr(CrCmd::Lookup { rule_id, rules }) => CliCommand::CrLookup {
                query: rule_id,
                rules_path: rules,
                mode,
            },
            Self::Engine(EngineCmd::Inspect) => CliCommand::EngineInspect { mode },
            Self::Engine(EngineCmd::Step { steps }) => CliCommand::EngineStep { steps, mode },
            Self::Engine(EngineCmd::Layers { preset }) => CliCommand::EngineLayers { preset, mode },
            Self::Engine(EngineCmd::Subgame { depth, max_depth }) => CliCommand::EngineSubgame {
                depth,
                max_depth,
                mode,
            },
            Self::Corpus(CorpusCmd::Run {
                games_per_format,
                seed,
            }) => CliCommand::CorpusRun {
                games_per_format,
                seed,
                mode,
            },
            Self::Perf(PerfCmd::Profile { baseline }) => CliCommand::PerfProfile {
                baseline_path: baseline,
                mode,
            },
            Self::Ci(CiCmd::Verify {
                rules,
                baseline,
                games_per_format,
            }) => CliCommand::CiVerify {
                rules_path: rules,
                baseline_path: baseline,
                games_per_format,
                mode,
            },
            Self::Asset(AssetCmd::Validate { manifest, profile }) => CliCommand::AssetValidate {
                manifest_path: manifest,
                profile: val_str(profile),
                mode,
            },
            Self::Assets(AssetsCmd::Bake {
                set,
                out,
                scope,
                profile,
            }) => CliCommand::AssetsBake {
                set: val_str(set),
                out_dir: out,
                scope: val_str(scope),
                profile: val_str(profile),
                mode,
            },
            Self::Assets(AssetsCmd::AuditLfs {
                dir,
                gitattributes,
                virtual_prefix,
                max_non_lfs_bytes,
            }) => CliCommand::AssetsAuditLfs {
                dir,
                gitattributes_path: gitattributes,
                virtual_prefix,
                max_non_lfs_bytes,
                mode,
            },
            Self::Assets(AssetsCmd::LfsPlan {
                source,
                set,
                stage_dir,
            }) => CliCommand::AssetsLfsPlan {
                source_dir: source,
                set_slug: set,
                stage_dir,
                mode,
            },
            Self::Scene(SceneCmd::Inspect { scene }) => CliCommand::SceneInspect {
                scene_path: scene,
                mode,
            },
            Self::Scene(SceneCmd::Edit {
                scene,
                command,
                dry_run,
            }) => CliCommand::SceneEdit {
                scene_path: scene,
                command_path: command,
                execution: if dry_run {
                    EditExecutionMode::DryRun
                } else {
                    EditExecutionMode::Apply
                },
                mode,
            },
            Self::Scene(SceneCmd::ValidateScript { graph }) => CliCommand::SceneValidateScript {
                graph_path: graph,
                mode,
            },
            Self::Scene(SceneCmd::Gizmo {
                scene,
                node,
                mode: gm,
                axis,
                delta,
                snap_step,
            }) => CliCommand::SceneGizmo {
                scene_path: scene,
                node_id: node,
                gizmo_mode: val_str(gm),
                axis: val_str(axis),
                delta,
                snap_step,
                mode,
            },
            Self::Render(RenderCmd::Check { profile }) => CliCommand::RenderCheck {
                profile: val_str(profile),
                mode,
            },
            Self::Render(RenderCmd::ViewportPlan {
                target,
                width,
                height,
                heroes,
            }) => CliCommand::RenderViewportPlan {
                target,
                width,
                height,
                heroes,
                mode,
            },
            Self::Render(RenderCmd::WgpuDescriptors) => CliCommand::RenderWgpuDescriptors { mode },
            Self::Render(RenderCmd::BevyGraph) => CliCommand::RenderBevyGraph { mode },
            Self::Rig(RigCmd::Retarget {
                source_scale,
                target_scale,
                gesture,
            }) => CliCommand::RigRetarget {
                source_scale,
                target_scale,
                gesture,
                mode,
            },
            Self::Cards(CardsCmd::Inspect {
                set,
                draft_sim,
                seed,
            }) => CliCommand::CardsInspect {
                set: val_str(set),
                draft_sim,
                seed,
                mode,
            },
            Self::Cards(CardsCmd::Generate {
                set,
                out,
                scope,
                profile,
            }) => CliCommand::CardsGenerate {
                set: val_str(set),
                out_dir: out,
                scope: val_str(scope),
                profile: val_str(profile),
                mode,
            },
            Self::Cards(CardsCmd::Factory { cards }) => CliCommand::CardsFactory {
                cards_json: cards,
                mode,
            },
            Self::Cards(CardsCmd::ExpansionAudit) => CliCommand::CardsExpansionAudit { mode },
            Self::Import(ImportCmd::Set {
                input,
                format,
                out_worklist,
                out_rust,
                lanes,
            }) => CliCommand::ImportSet {
                input_path: input,
                format: val_str(format),
                out_worklist,
                out_rust,
                lanes,
                mode,
            },
            Self::Import(ImportCmd::Worklist {
                input,
                format,
                lanes,
            }) => CliCommand::ImportWorklist {
                input_path: input,
                format: val_str(format),
                lanes,
                mode,
            },
            Self::Import(ImportCmd::BulkBenchmark {
                lanes,
                batch_size,
                scale,
            }) => CliCommand::ImportBulkBenchmark {
                lanes,
                batch_size,
                scale,
                mode,
            },
            Self::Import(ImportCmd::MultiSetPlan) => CliCommand::ImportMultiSetPlan { mode },
            Self::Campaign(CampaignCmd::Inspect { world }) => CliCommand::CampaignInspect {
                world: val_str(world),
                mode,
            },
            Self::Diff(DiffCmd::Render {
                resolution,
                out_heatmaps,
            }) => CliCommand::DiffRender {
                resolution,
                out_heatmaps,
                mode,
            },
            Self::Diff(DiffCmd::Gameplay {
                fuzz_seeds,
                steps,
                seed,
            }) => CliCommand::DiffGameplay {
                fuzz_seeds,
                steps,
                seed,
                mode,
            },
            Self::Diff(DiffCmd::Gui) => CliCommand::DiffGui { mode },
            Self::Diff(DiffCmd::CompareFrames {
                scene,
                mode: rm,
                resolution,
                perturbation,
            }) => CliCommand::DiffCompareFrames {
                scene: val_str(scene),
                render_mode: val_str(rm),
                resolution,
                perturbation,
                mode,
            },
            Self::Diff(DiffCmd::GpuGolden {
                out,
                resolution,
                perturbation,
            }) => CliCommand::DiffGpuGolden {
                out_dir: out,
                resolution,
                perturbation,
                mode,
            },
            Self::Tournament(TournamentCmd::Scenarios { category }) => {
                CliCommand::TournamentScenarios {
                    category: val_str(category),
                    mode,
                }
            }
            Self::Tournament(TournamentCmd::Corpus {
                games_per_format,
                seed,
            }) => CliCommand::TournamentCorpus {
                games_per_format,
                seed,
                mode,
            },
            Self::Tournament(TournamentCmd::Threats { seats, seed }) => {
                CliCommand::TournamentThreats { seats, seed, mode }
            }
            Self::Tournament(TournamentCmd::Swiss {
                players,
                rounds,
                format,
                seed,
            }) => CliCommand::TournamentSwiss {
                players,
                rounds,
                format: val_str(format),
                seed,
                mode,
            },
            Self::Deck(DeckCmd::ParseMulligan {
                format,
                seed,
                mulligans,
                free_first,
                file,
            }) => CliCommand::DeckParseMulligan {
                format,
                seed,
                mulligans,
                free_first,
                file,
                mode,
            },
            Self::Arena(ArenaCmd::Layout {
                mode: vm,
                clarity,
                stress_flags,
                tokens,
                triggers,
            }) => CliCommand::ArenaLayout {
                viewport_mode: vm,
                clarity_mode: clarity,
                stress: !stress_flags.no_stress,
                tokens,
                triggers,
                mode,
            },
            Self::Arena(ArenaCmd::Parity) => CliCommand::ArenaParity { mode },
            Self::Arena(ArenaCmd::TelemetryHud) => CliCommand::ArenaTelemetryHud { mode },
            Self::Arena(ArenaCmd::PlayableSlice) => CliCommand::ArenaPlayableSlice { mode },
            Self::Match(MatchCmd::Step {
                format,
                seed,
                clarity,
                split,
            }) => CliCommand::MatchStep {
                format,
                seed,
                clarity_mode: clarity,
                split,
                mode,
            },
            Self::Bevy3d(Bevy3dCmd::Step {
                tokens,
                max_hero,
                max_total,
            }) => CliCommand::Bevy3dStep {
                tokens,
                max_hero,
                max_total,
                mode,
            },
            Self::Mechanics(MechanicsCmd::Verify) => CliCommand::MechanicsVerify { mode },
            Self::Lobby(LobbyCmd::Simulate) => CliCommand::LobbySimulate { mode },
            Self::Story(StoryCmd::Run) => CliCommand::StoryRun { mode },
            Self::Story(StoryCmd::CampaignAudit) => CliCommand::StoryCampaignAudit { mode },
            Self::Audio(AudioCmd::Step) => CliCommand::AudioStep { mode },
            Self::Audio(AudioCmd::LicenseAudit { profile }) => CliCommand::AudioLicenseAudit {
                profile: profile.map(val_str),
                mode,
            },
            Self::Audio(AudioCmd::PlaybackShowcase) => CliCommand::AudioPlaybackShowcase { mode },
            Self::Audio(AudioCmd::SpatialShowcase) => CliCommand::AudioSpatialShowcase { mode },
            Self::Audio(AudioCmd::CastExportShowcase) => {
                CliCommand::AudioCastExportShowcase { mode }
            }
            Self::Voice(VoiceCmd::Resolve) => CliCommand::VoiceResolve { mode },
            Self::Vfx(VfxCmd::Compile) => CliCommand::VfxCompile { mode },
            Self::Roguelike(RoguelikeCmd::Simulate { seed, ascension }) => {
                CliCommand::RoguelikeSimulate {
                    seed,
                    ascension,
                    mode,
                }
            }
            Self::Roguelike(RoguelikeCmd::VerifyDaily { seed_key, actions }) => {
                CliCommand::RoguelikeVerifyDaily {
                    seed_key,
                    actions_json: actions,
                    mode,
                }
            }
            Self::Roguelike(RoguelikeCmd::DivergentEquationsShowcase) => {
                CliCommand::RoguelikeDivergentEquationsShowcase { mode }
            }
            Self::Roguelike(RoguelikeCmd::CurrencyWarsMarketShowcase) => {
                CliCommand::RoguelikeCurrencyWarsMarketShowcase { mode }
            }
            Self::Pvpve(PvpveCmd::Simulate { seed }) => CliCommand::PvpveSimulate { seed, mode },
            Self::Pvpve(PvpveCmd::RaccoonBetrayalShowcase) => {
                CliCommand::PvpveRaccoonBetrayalShowcase { mode }
            }
            Self::Meta(MetaCmd::Evaluate) => CliCommand::MetaEvaluate { mode },
            Self::Qa(QaCmd::ExtendedSoak { seed }) => CliCommand::QaExtendedSoak { seed, mode },
            Self::Qa(QaCmd::Readiness { seed }) => CliCommand::QaReadiness { seed, mode },
            Self::Qa(QaCmd::G25Readiness) => CliCommand::QaG25Readiness { mode },
            Self::Qa(QaCmd::G26Readiness) => CliCommand::QaG26Readiness { mode },
            Self::Qa(QaCmd::G27Readiness) => CliCommand::QaG27Readiness { mode },
            Self::Qa(QaCmd::G28Readiness) => CliCommand::QaG28Readiness { mode },
            Self::Qa(QaCmd::G29Readiness) => CliCommand::QaG29Readiness { mode },
            Self::Qa(QaCmd::G30Readiness) => CliCommand::QaG30Readiness { mode },
            Self::Qa(QaCmd::G31Readiness) => CliCommand::QaG31Readiness { mode },
            Self::Qa(QaCmd::G32Readiness) => CliCommand::QaG32Readiness { mode },
            Self::Qa(QaCmd::G33Readiness) => CliCommand::QaG33Readiness { mode },
            Self::Qa(QaCmd::G34Readiness) => CliCommand::QaG34Readiness { mode },
            Self::Qa(QaCmd::G35Readiness) => CliCommand::QaG35Readiness { mode },
            Self::Qa(QaCmd::G36Readiness) => CliCommand::QaG36Readiness { mode },
            Self::Qa(QaCmd::G37Readiness) => CliCommand::QaG37Readiness { mode },
            Self::Catalog(CatalogCmd::Audit28k) => CliCommand::CatalogAudit28k { mode },
            Self::Release(ReleaseCmd::PackageShowcase) => {
                CliCommand::ReleasePackageShowcase { mode }
            }
            Self::Runner(RunnerCmd::DesktopWasmShowcase) => {
                CliCommand::RunnerDesktopWasmShowcase { mode }
            }
            Self::Qa(QaCmd::G38Readiness) => CliCommand::QaG38Readiness { mode },
            Self::Ai(AiCmd::DirectorShowcase) => CliCommand::AiDirectorShowcase { mode },
            Self::Draft(DraftCmd::SealedShowcase) => CliCommand::DraftSealedShowcase { mode },
            Self::Ranked(RankedCmd::SeasonShowcase) => CliCommand::RankedSeasonShowcase { mode },
            Self::Qa(QaCmd::G39Readiness) => CliCommand::QaG39Readiness { mode },
            Self::Render(RenderCmd::ClothHairShowcase) => {
                CliCommand::RenderClothHairShowcase { mode }
            }
            Self::Render(RenderCmd::PathtraceTabletopShowcase) => {
                CliCommand::RenderPathtraceTabletopShowcase { mode }
            }
            Self::Render(RenderCmd::UpscalerFramegenShowcase) => {
                CliCommand::RenderUpscalerFramegenShowcase { mode }
            }
            Self::Render(RenderCmd::Scene11HoloShowcase) => {
                CliCommand::RenderScene11HoloShowcase { mode }
            }
            Self::Studio(StudioCmd::WorkflowShowcase) => {
                CliCommand::StudioWorkflowShowcase { mode }
            }
            Self::Qa(QaCmd::G40Fv4Summary) => CliCommand::QaG40Fv4Summary { mode },
            Self::Qa(QaCmd::G40Readiness) => CliCommand::QaG40Readiness { mode },
            Self::Commander(CommanderCmd::Harvest) => CliCommand::CommanderHarvestShowcase { mode },
            Self::Commander(CommanderCmd::XmageOracle) => {
                CliCommand::CommanderXmageOracleShowcase { mode }
            }
            Self::Commander(CommanderCmd::FullCorpus) => {
                CliCommand::CommanderFullCorpusShowcase { mode }
            }
            Self::Qa(QaCmd::G41Readiness) => CliCommand::QaG41Readiness { mode },
            Self::Multiplayer(MultiplayerCmd::PodShowcase) => {
                CliCommand::MultiplayerPodShowcase { mode }
            }
            Self::Replay(ReplayCmd::TheaterShowcase) => CliCommand::ReplayTheaterShowcase { mode },
            Self::Qa(QaCmd::G42Readiness) => CliCommand::QaG42Readiness { mode },
            Self::Stage(StageCmd::VrmSummonShowcase) => CliCommand::StageVrmSummonShowcase { mode },
            Self::Stage(StageCmd::HsrmdCompileShowcase) => {
                CliCommand::StageHsrmdCompileShowcase { mode }
            }
            Self::Stage(StageCmd::HoloSummonShowcase) => {
                CliCommand::StageHoloSummonShowcase { mode }
            }
            Self::Qa(QaCmd::G43Readiness) => CliCommand::QaG43Readiness { mode },
            Self::Oracle(OracleCmd::CompilerShowcase) => {
                CliCommand::OracleCompilerShowcase { mode }
            }
            Self::Commander(CommanderCmd::ChaosSimShowcase) => {
                CliCommand::CommanderChaosSimShowcase { mode }
            }
            Self::Qa(QaCmd::G44Fv5Summary) => CliCommand::QaG44Fv5Summary { mode },
            Self::Qa(QaCmd::G44Readiness) => CliCommand::QaG44Readiness { mode },
            Self::Ux(UxCmd::TabletopHudShowcase) => CliCommand::UxTabletopHudShowcase { mode },
            Self::Tutorial(TutorialCmd::CoachShowcase) => {
                CliCommand::TutorialCoachShowcase { mode }
            }
            Self::Corpus(CorpusCmd::IngestorShowcase) => {
                CliCommand::CorpusIngestorShowcase { mode }
            }
            Self::Corpus(CorpusCmd::PermutationMatrixShowcase) => {
                CliCommand::CorpusPermutationMatrixShowcase { mode }
            }
            Self::Qa(QaCmd::G45Readiness) => CliCommand::QaG45Readiness { mode },
            Self::Genre(GenreCmd::BridgeShowcase) => CliCommand::GenreBridgeShowcase { mode },
            Self::Qa(QaCmd::G46Readiness) => CliCommand::QaG46Readiness { mode },
            Self::Ui(UiCmd::BoardClarityShowcase) => CliCommand::UiBoardClarityShowcase { mode },
            Self::Qa(QaCmd::G47Readiness) => CliCommand::QaG47Readiness { mode },
            Self::Qa(QaCmd::G48Readiness) => CliCommand::QaG48Readiness { mode },
            Self::Qa(QaCmd::G49Readiness) => CliCommand::QaG49Readiness { mode },
            Self::Qa(QaCmd::FormalRatchetViShowcase) => {
                CliCommand::QaFormalRatchetViShowcase { mode }
            }
            Self::Qa(QaCmd::DiffTriadShowcase) => CliCommand::QaDiffTriadShowcase { mode },
            Self::Qa(QaCmd::LiveReleaseGateShowcase) => {
                CliCommand::QaLiveReleaseGateShowcase { mode }
            }
            Self::Qa(QaCmd::G50Readiness) => CliCommand::QaG50Readiness { mode },
            Self::Qa(QaCmd::DecklistImportReport) => CliCommand::QaDecklistImportReport { mode },
            Self::Qa(QaCmd::DedicatedServerReport) => CliCommand::QaDedicatedServerReport { mode },
            Self::Qa(QaCmd::WorktreeOrchestratorReport) => {
                CliCommand::QaWorktreeOrchestratorReport { mode }
            }
            Self::Qa(QaCmd::DesignWorkbenchReport) => CliCommand::QaDesignWorkbenchReport { mode },
            Self::Qa(QaCmd::CardRendererAndExplainerReport) => {
                CliCommand::QaCardRendererAndExplainerReport { mode }
            }
            Self::Qa(QaCmd::PlayableModesHubReport) => {
                CliCommand::QaPlayableModesHubReport { mode }
            }
            Self::Spectator(SpectatorCmd::Broadcast) => CliCommand::SpectatorBroadcast { mode },
            Self::Client(ClientCmd::Loop) => CliCommand::ClientLoop { mode },
            Self::Theater(TheaterCmd::Play) => CliCommand::TheaterPlay { mode },
            Self::Playtest(PlaytestCmd::CommanderAi) => CliCommand::PlaytestCommanderAi { mode },
            Self::Net(NetCmd::SessionSync) => CliCommand::NetSessionSync { mode },
            Self::Net(NetCmd::TransportShowcase) => CliCommand::NetTransportShowcase { mode },
            Self::Gpu(GpuCmd::ArenaVerify) => CliCommand::GpuArenaVerify { mode },
            Self::Gpu(GpuCmd::OffscreenCapture) => CliCommand::GpuOffscreenCapture { mode },
            Self::Gpu(GpuCmd::Offscreen6Scenes) => CliCommand::GpuOffscreen6Scenes { mode },
            Self::Formal(FormalCmd::Invariants) => CliCommand::FormalInvariants { mode },
            Self::Formal(FormalCmd::ProofRatchet) => CliCommand::FormalProofRatchet { mode },
            Self::Formal(FormalCmd::G35Expansion) => CliCommand::FormalG35Expansion { mode },
            Self::Formal(FormalCmd::Ratchet3) => CliCommand::FormalRatchet3 { mode },
            Self::Loom(LoomCmd::Audit) => CliCommand::LoomAudit { mode },
            Self::Shader(ShaderCmd::Validate) => CliCommand::ShaderValidate { mode },
            Self::Frontier(FrontierCmd::Dvsm) => CliCommand::FrontierDvsm { mode },
            Self::Frontier(FrontierCmd::DiffusionRelight) => {
                CliCommand::FrontierDiffusionRelight { mode }
            }
            Self::Frontier(FrontierCmd::LssBrdf) => CliCommand::FrontierLssBrdf { mode },
            Self::Vgeom(VgeomCmd::LodCut) => CliCommand::VgeomLodCut { mode },
            Self::Vgeom(VgeomCmd::PoolAudit) => CliCommand::VgeomPoolAudit { mode },
            Self::Streaming(StreamingCmd::VtPlan) => CliCommand::StreamingVtPlan { mode },
            Self::Solari(SolariCmd::Policy) => CliCommand::SolariPolicy { mode },
            Self::Solari(SolariCmd::PsrAudit) => CliCommand::SolariPsrAudit { mode },
            Self::Solari(SolariCmd::EnvmapVrpt) => CliCommand::SolariEnvmapVrpt { mode },
            Self::Ecs(EcsCmd::VerifySchedule) => CliCommand::EcsVerifySchedule { mode },
            Self::Swarms(SwarmsCmd::Soak) => CliCommand::SwarmsSoak { mode },
            Self::Swarms(SwarmsCmd::FramestatAudit) => CliCommand::SwarmsFramestatAudit { mode },
            Self::Rules(RulesCmd::FullAudit) => CliCommand::RulesFullAudit { mode },
            Self::Rules(RulesCmd::ExactDag) => CliCommand::RulesExactDag { mode },
            Self::Rules(RulesCmd::RecursiveSubgameShowcase) => {
                CliCommand::RulesRecursiveSubgameShowcase { mode }
            }
            Self::Rules(RulesCmd::LayerDependencyShowcase) => {
                CliCommand::RulesLayerDependencyShowcase { mode }
            }
            Self::Shell(ShellCmd::Showcase) => CliCommand::ShellShowcase { mode },
            Self::Duel(DuelCmd::Showcase) => CliCommand::DuelShowcase { mode },
            Self::Bridge(BridgeCmd::Showcase) => CliCommand::BridgeShowcase { mode },
            Self::Mcp(McpCmd::ListTools) => CliCommand::McpListTools { mode },
        }
    }
}

fn parse_ef_cli(args: &[String]) -> Result<EfCli, clap::Error> {
    EfCli::try_parse_from(std::iter::once("ef-cli").chain(args.iter().map(String::as_str)))
}

fn render_top_help() -> String {
    EfCli::command().render_help().to_string()
}

/// Parses CLI arguments (excluding `argv[0]`) into a typed [`CliCommand`].
pub fn parse_args(args: &[String]) -> Result<CliCommand, String> {
    match parse_ef_cli(args) {
        Ok(cli) => Ok(match cli.command {
            Some(group) => group.into_cli_command(CliOutputMode::from_json(cli.json)),
            None => CliCommand::Help,
        }),
        Err(err) if !err.use_stderr() => Ok(CliCommand::Help),
        Err(err) => Err(err.to_string()),
    }
}

/// Parses and executes a CLI invocation, returning a deterministic exit code and output string.
#[must_use]
pub fn run_cli(args: &[String]) -> CliRunResult {
    let cmd = match parse_ef_cli(args) {
        Ok(cli) => match cli.command {
            Some(group) => group.into_cli_command(CliOutputMode::from_json(cli.json)),
            None => {
                return CliRunResult {
                    exit_code: 0,
                    output: render_top_help(),
                };
            }
        },
        Err(err) => {
            return CliRunResult {
                exit_code: if err.use_stderr() { 2 } else { 0 },
                output: err.to_string(),
            };
        }
    };
    dispatch_command(cmd)
}

#[derive(Default)]
struct ArgsBuilder(Map<String, Value>);

impl ArgsBuilder {
    fn kv<T: Into<Value>>(mut self, key: &str, val: T) -> Self {
        let _ = self.0.insert(key.to_owned(), val.into());
        self
    }
    fn opt<T: Into<Value>>(mut self, key: &str, val: Option<T>) -> Self {
        if let Some(v) = val {
            let _ = self.0.insert(key.to_owned(), v.into());
        }
        self
    }
    fn path(self, key: &str, path: &Path) -> Self {
        self.kv(key, path.display().to_string())
    }
    fn opt_path(mut self, key: &str, path: Option<PathBuf>) -> Self {
        if let Some(p) = path {
            let _ = self
                .0
                .insert(key.to_owned(), json!(p.display().to_string()));
        }
        self
    }
    fn opt_num(
        mut self,
        key: &str,
        raw: Option<String>,
        flag: &str,
        non_neg: bool,
    ) -> Result<Self, CliRunResult> {
        if let Some(s) = raw {
            let v = parse_num(&s, flag, non_neg)?;
            let _ = self.0.insert(key.to_owned(), json!(v));
        }
        Ok(self)
    }
    fn opt_json(
        mut self,
        key: &str,
        raw: Option<String>,
        flag: &str,
    ) -> Result<Self, CliRunResult> {
        if let Some(s) = raw {
            let v: Value = serde_json::from_str(&s)
                .map_err(|err| usage_err(format!("invalid JSON for '{flag}': {err}")))?;
            let _ = self.0.insert(key.to_owned(), v);
        }
        Ok(self)
    }
    fn build(self) -> Value {
        Value::Object(self.0)
    }
}

fn usage_err(msg: impl Into<String>) -> CliRunResult {
    CliRunResult {
        exit_code: 2,
        output: format!("usage error: {}", msg.into()),
    }
}

fn read_input(path: &Path, label: &str) -> Result<String, CliRunResult> {
    fs::read_to_string(path).map_err(|err| {
        usage_err(format!(
            "failed to read {label} '{}': {err}",
            path.display()
        ))
    })
}

fn parse_num(raw: &str, flag: &str, non_neg: bool) -> Result<f64, CliRunResult> {
    let ok = |v: &f64| v.is_finite() && (!non_neg || *v >= 0.0);
    raw.parse::<f64>().ok().filter(ok).ok_or_else(|| {
        let kind = if non_neg { "non-negative" } else { "finite" };
        usage_err(format!("invalid {kind} number for {flag} '{raw}'"))
    })
}

fn render_output(value: &Value, mode: CliOutputMode, label: &str) -> String {
    let pretty = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".to_owned());
    match mode {
        CliOutputMode::Json => pretty,
        CliOutputMode::Human => format!("[{label}]\n{pretty}"),
    }
}

fn check_passed_exit(value: &Value, keys: &[&str]) -> i32 {
    for key in keys {
        if let Some(flag) = value.get(*key).and_then(Value::as_bool) {
            return i32::from(!flag);
        }
    }
    0
}

fn exec_tool(tool: &str, args: Value, mode: CliOutputMode, pass_keys: &[&str]) -> CliRunResult {
    match call_tool(tool, args) {
        Ok(val) => CliRunResult {
            exit_code: check_passed_exit(&val, pass_keys),
            output: render_output(&val, mode, tool),
        },
        Err(err) => CliRunResult {
            exit_code: 1,
            output: match mode {
                CliOutputMode::Json => json!({ "error": err.to_string() }).to_string(),
                CliOutputMode::Human => format!("error ({tool}): {err}"),
            },
        },
    }
}

fn exec_unit(tool: &str, mode: CliOutputMode) -> CliRunResult {
    exec_tool(tool, json!({}), mode, &["passed"])
}

#[allow(clippy::too_many_lines)]
fn dispatch_command(cmd: CliCommand) -> CliRunResult {
    let b = ArgsBuilder::default;
    match cmd {
        CliCommand::Help => CliRunResult {
            exit_code: 0,
            output: render_top_help(),
        },
        CliCommand::McpListTools { mode } => {
            let defs = list_tool_definitions();
            let val = json!({ "count": defs.len(), "tools": defs });
            CliRunResult {
                exit_code: 0,
                output: render_output(&val, mode, "mcp list-tools"),
            }
        }
        CliCommand::CrLookup {
            query,
            rules_path,
            mode,
        } => exec_tool(
            "lookup_cr_rule",
            b().kv("query", query)
                .opt_path("rules_path", rules_path)
                .build(),
            mode,
            &[],
        ),
        CliCommand::EngineInspect { mode } => exec_tool("inspect_game_state", json!({}), mode, &[]),
        CliCommand::EngineStep { steps, mode } => {
            exec_tool("step_simulation", json!({ "steps": steps }), mode, &[])
        }
        CliCommand::EngineLayers { preset, mode } => exec_tool(
            "explain_layers",
            json!({ "preset": val_str(preset) }),
            mode,
            &[],
        ),
        CliCommand::EngineSubgame {
            depth,
            max_depth,
            mode,
        } => exec_tool(
            "run_subgame_test",
            json!({ "depth": depth, "max_depth": max_depth }),
            mode,
            &["passed"],
        ),
        CliCommand::CorpusRun {
            games_per_format,
            seed,
            mode,
        } => exec_tool(
            "run_corpus_suite",
            b().kv("games_per_format", games_per_format)
                .opt("seed", seed)
                .build(),
            mode,
            &["all_passed"],
        ),
        CliCommand::PerfProfile {
            baseline_path,
            mode,
        } => exec_tool(
            "profile_engine_perf",
            b().opt_path("baseline_path", baseline_path).build(),
            mode,
            &["within_budget"],
        ),
        CliCommand::CiVerify {
            rules_path,
            baseline_path,
            games_per_format,
            mode,
        } => exec_tool(
            "verify_ci_gate",
            b().opt_path("rules_path", rules_path)
                .opt_path("baseline_path", baseline_path)
                .opt("games_per_format", games_per_format)
                .build(),
            mode,
            &["passed"],
        ),
        CliCommand::AssetValidate {
            manifest_path,
            profile,
            mode,
        } => match read_input(&manifest_path, "manifest") {
            Ok(raw) => exec_tool(
                "validate_asset_manifest",
                json!({ "manifest_json": raw, "distribution_profile": profile }),
                mode,
                &["passed"],
            ),
            Err(res) => res,
        },
        CliCommand::SceneInspect { scene_path, mode } => match read_input(&scene_path, "scene") {
            Ok(raw) => exec_tool(
                "inspect_scene",
                json!({ "scene_json": raw }),
                mode,
                &["valid"],
            ),
            Err(res) => res,
        },
        CliCommand::SceneEdit {
            scene_path,
            command_path,
            execution,
            mode,
        } => {
            let (Ok(scene_raw), Ok(cmd_raw)) = (
                read_input(&scene_path, "scene"),
                read_input(&command_path, "command"),
            ) else {
                return read_input(&scene_path, "scene")
                    .and_then(|_| read_input(&command_path, "command"))
                    .unwrap_err();
            };
            exec_tool(
                "apply_scene_edit",
                json!({ "scene_json": scene_raw, "command_json": cmd_raw, "dry_run": execution == EditExecutionMode::DryRun }),
                mode,
                &[],
            )
        }
        CliCommand::SceneValidateScript { graph_path, mode } => {
            match read_input(&graph_path, "script graph") {
                Ok(raw) => exec_tool(
                    "validate_script_graph",
                    json!({ "script_graph_json": raw }),
                    mode,
                    &["valid"],
                ),
                Err(res) => res,
            }
        }
        CliCommand::SceneGizmo {
            scene_path,
            node_id,
            gizmo_mode,
            axis,
            delta,
            snap_step,
            mode,
        } => {
            let delta_num = match parse_num(&delta, "--delta", false) {
                Ok(v) => v,
                Err(r) => return r,
            };
            let args = match b()
                .path("scene_path", &scene_path)
                .kv("node_id", node_id)
                .kv("mode", gizmo_mode)
                .kv("axis", axis)
                .kv("delta", delta_num)
                .opt_num("snap_step", snap_step, "--snap-step", true)
            {
                Ok(ab) => ab.build(),
                Err(r) => return r,
            };
            exec_tool("apply_gizmo_edit", args, mode, &[])
        }
        CliCommand::RenderCheck { profile, mode } => exec_tool(
            "select_render_tier",
            json!({ "profile": profile }),
            mode,
            &["passed"],
        ),
        CliCommand::RigRetarget {
            source_scale,
            target_scale,
            gesture,
            mode,
        } => {
            let args = match b()
                .opt_num("source_scale", source_scale, "--source-scale", false)
                .and_then(|ab| ab.opt_num("target_scale", target_scale, "--target-scale", false))
            {
                Ok(ab) => ab.opt("gesture", gesture).build(),
                Err(r) => return r,
            };
            exec_tool("retarget_humanoid_clip", args, mode, &["passed"])
        }
        CliCommand::CardsInspect {
            set,
            draft_sim,
            seed,
            mode,
        } => exec_tool(
            "inspect_hsr_set",
            b().kv("set", set)
                .kv("draft_sim", draft_sim)
                .opt("seed", seed)
                .build(),
            mode,
            &[],
        ),
        CliCommand::CardsGenerate {
            set,
            out_dir,
            scope,
            profile,
            mode,
        } => exec_tool(
            "generate_card_assets",
            b().kv("set", set)
                .path("out_dir", &out_dir)
                .kv("scope", scope)
                .kv("profile", profile)
                .build(),
            mode,
            &["passed"],
        ),
        CliCommand::ImportSet {
            input_path,
            format,
            out_worklist,
            out_rust,
            lanes,
            mode,
        } => exec_tool(
            "import_mtg_set",
            b().path("input_path", &input_path)
                .kv("format", format)
                .kv("lane_count", lanes)
                .opt_path("out_worklist", out_worklist)
                .opt_path("out_rust", out_rust)
                .build(),
            mode,
            &[],
        ),
        CliCommand::ImportWorklist {
            input_path,
            format,
            lanes,
            mode,
        } => exec_tool(
            "plan_swarm_rule_worklist",
            b().path("input_path", &input_path)
                .kv("format", format)
                .kv("lanes", lanes)
                .build(),
            mode,
            &[],
        ),
        CliCommand::AssetsAuditLfs {
            dir,
            gitattributes_path,
            virtual_prefix,
            max_non_lfs_bytes,
            mode,
        } => exec_tool(
            "audit_lfs_assets",
            b().path("dir", &dir)
                .kv("max_non_lfs_bytes", max_non_lfs_bytes)
                .opt_path("gitattributes_path", gitattributes_path)
                .opt("virtual_prefix", virtual_prefix)
                .build(),
            mode,
            &["passed"],
        ),
        CliCommand::DiffRender {
            resolution,
            out_heatmaps,
            mode,
        } => exec_tool(
            "run_render_diff_suite",
            b().opt("resolution", resolution)
                .opt_path("heatmap_out_dir", out_heatmaps)
                .build(),
            mode,
            &["passed"],
        ),
        CliCommand::DiffGameplay {
            fuzz_seeds,
            steps,
            seed,
            mode,
        } => exec_tool(
            "run_gameplay_diff_suite",
            b().opt("seed_count", fuzz_seeds)
                .opt("steps_per_seed", steps)
                .opt("base_seed", seed)
                .build(),
            mode,
            &["passed"],
        ),
        CliCommand::DiffGui { mode } => exec_unit("run_gui_diff_suite", mode),
        CliCommand::DiffCompareFrames {
            scene,
            render_mode,
            resolution,
            perturbation,
            mode,
        } => {
            let args = match b()
                .kv("scene", scene)
                .kv("mode", render_mode)
                .opt("resolution", resolution)
                .opt_num("perturbation", perturbation, "--perturbation", true)
            {
                Ok(ab) => ab.build(),
                Err(r) => return r,
            };
            exec_tool("compare_render_frames", args, mode, &["passed"])
        }
        CliCommand::CampaignInspect { world, mode } => exec_tool(
            "inspect_campaign_state",
            json!({ "world": world }),
            mode,
            &["passed"],
        ),
        CliCommand::AssetsBake {
            set,
            out_dir,
            scope,
            profile,
            mode,
        } => exec_tool(
            "bake_production_assets",
            b().kv("set", set)
                .path("out_dir", &out_dir)
                .kv("scope", scope)
                .kv("profile", profile)
                .build(),
            mode,
            &["passed"],
        ),
        CliCommand::ImportBulkBenchmark {
            lanes,
            batch_size,
            scale,
            mode,
        } => exec_tool(
            "run_bulk_mtg_campaign",
            b().opt("lanes", lanes)
                .opt("batch_size", batch_size)
                .opt("scale", scale)
                .build(),
            mode,
            &["passed"],
        ),
        CliCommand::AssetsLfsPlan {
            source_dir,
            set_slug,
            stage_dir,
            mode,
        } => exec_tool(
            "plan_lfs_publish",
            b().path("source_dir", &source_dir)
                .kv("set_slug", set_slug)
                .opt_path("stage_dir", stage_dir)
                .build(),
            mode,
            &["passed"],
        ),
        CliCommand::DiffGpuGolden {
            out_dir,
            resolution,
            perturbation,
            mode,
        } => {
            let args = match b()
                .path("out_dir", &out_dir)
                .opt("resolution", resolution)
                .opt_num("perturbation", perturbation, "--perturbation", true)
            {
                Ok(ab) => ab.build(),
                Err(r) => return r,
            };
            exec_tool("ratchet_gpu_goldens", args, mode, &["passed"])
        }
        CliCommand::TournamentScenarios { category, mode } => exec_tool(
            "run_tournament_scenarios",
            json!({ "category": category }),
            mode,
            &["passed"],
        ),
        CliCommand::TournamentCorpus {
            games_per_format,
            seed,
            mode,
        } => exec_tool(
            "run_multiplayer_corpus",
            b().opt("games_per_format", games_per_format)
                .opt("seed", seed)
                .build(),
            mode,
            &["passed"],
        ),
        CliCommand::TournamentThreats { seats, seed, mode } => exec_tool(
            "evaluate_table_threats",
            b().opt("seats", seats).opt("seed", seed).build(),
            mode,
            &["passed"],
        ),
        CliCommand::TournamentSwiss {
            players,
            rounds,
            format,
            seed,
            mode,
        } => exec_tool(
            "run_swiss_tournament",
            b().kv("format", format)
                .opt("players", players)
                .opt("rounds", rounds)
                .opt("seed", seed)
                .build(),
            mode,
            &["passed"],
        ),
        CliCommand::DeckParseMulligan {
            format,
            seed,
            mulligans,
            free_first,
            file,
            mode,
        } => {
            let mut ab = b()
                .kv("format", format)
                .opt("seed", seed)
                .opt("mulligans", mulligans);
            if free_first {
                ab = ab.kv("free_first_mulligan", true);
            }
            if let Some(path) = file {
                match fs::read_to_string(&path) {
                    Ok(text) => ab = ab.kv("decklist_text", text),
                    Err(err) => {
                        return CliRunResult {
                            exit_code: 1,
                            output: format!("error reading decklist '{}': {err}", path.display()),
                        };
                    }
                }
            }
            exec_tool("parse_decklist_and_mulligan", ab.build(), mode, &["passed"])
        }
        CliCommand::ArenaLayout {
            viewport_mode,
            clarity_mode,
            stress,
            tokens,
            triggers,
            mode,
        } => exec_tool(
            "render_arena_table_layout",
            b().kv("mode", viewport_mode)
                .kv("clarity_mode", clarity_mode)
                .kv("token_swarm_stress", stress)
                .opt("token_count", tokens)
                .opt("stacked_triggers", triggers)
                .build(),
            mode,
            &["passed"],
        ),
        CliCommand::MatchStep {
            format,
            seed,
            clarity_mode,
            split,
            mode,
        } => exec_tool(
            "step_interactive_match",
            b().kv("format", format)
                .kv("clarity_mode", clarity_mode)
                .opt("seed", seed)
                .opt("split_token_count", split)
                .build(),
            mode,
            &["passed"],
        ),
        CliCommand::ArenaParity { mode } => exec_unit("check_arena_parity_matrix", mode),
        CliCommand::Bevy3dStep {
            tokens,
            max_hero,
            max_total,
            mode,
        } => exec_tool(
            "step_bevy_table_3d_scene",
            b().opt("token_count", tokens)
                .opt("max_hero_3d_models", max_hero)
                .opt("max_total_3d_entities", max_total)
                .build(),
            mode,
            &["passed"],
        ),
        CliCommand::MechanicsVerify { mode } => exec_unit("verify_rules_mechanics_suite", mode),
        CliCommand::LobbySimulate { mode } => exec_unit("simulate_commander_lobby_session", mode),
        CliCommand::StoryRun { mode } => exec_unit("run_story_tutorial_encounter", mode),
        CliCommand::AudioStep { mode } => exec_unit("step_audio_director", mode),
        CliCommand::AudioLicenseAudit { profile, mode } => exec_tool(
            "audit_commercial_audio_gate",
            b().opt("distribution_profile", profile).build(),
            mode,
            &["passed"],
        ),
        CliCommand::VoiceResolve { mode } => exec_unit("resolve_voice_cast_cue", mode),
        CliCommand::VfxCompile { mode } => exec_unit("compile_vfx_choreography", mode),
        CliCommand::RoguelikeSimulate {
            seed,
            ascension,
            mode,
        } => exec_tool(
            "simulate_roguelike_run",
            b().opt("seed", seed).opt("ascension", ascension).build(),
            mode,
            &["passed"],
        ),
        CliCommand::RoguelikeVerifyDaily {
            seed_key,
            actions_json,
            mode,
        } => {
            let args =
                match b()
                    .opt("seed_key", seed_key)
                    .opt_json("actions", actions_json, "--actions")
                {
                    Ok(ab) => ab.build(),
                    Err(r) => return r,
                };
            exec_tool("verify_daily_challenge_seed", args, mode, &["passed"])
        }
        CliCommand::PvpveSimulate { seed, mode } => exec_tool(
            "simulate_pvpve_raccoon_betrayal",
            b().opt("seed", seed).build(),
            mode,
            &["passed"],
        ),
        CliCommand::MetaEvaluate { mode } => exec_unit("evaluate_meta_progression", mode),
        CliCommand::CardsFactory { cards_json, mode } => {
            let args = match b().opt_json("cards", cards_json, "--cards") {
                Ok(ab) => ab.build(),
                Err(r) => return r,
            };
            exec_tool("compile_universal_card_batch", args, mode, &["passed"])
        }
        CliCommand::RenderViewportPlan {
            target,
            width,
            height,
            heroes,
            mode,
        } => exec_tool(
            "plan_viewport_render_graph",
            b().opt("target", target)
                .opt("width", width)
                .opt("height", height)
                .opt("hero_3d_count", heroes)
                .build(),
            mode,
            &["passed"],
        ),
        CliCommand::QaExtendedSoak { seed, mode } => exec_tool(
            "run_extended_qa_soak",
            b().opt("seed", seed).build(),
            mode,
            &["passed"],
        ),
        CliCommand::QaReadiness { seed, mode } => exec_tool(
            "check_release_readiness_scorecard",
            b().opt("seed", seed).build(),
            mode,
            &["passed"],
        ),
        CliCommand::RenderWgpuDescriptors { mode } => {
            exec_unit("build_wgpu_pass_descriptors", mode)
        }
        CliCommand::ImportMultiSetPlan { mode } => exec_unit("run_multi_set_ingest_plan", mode),
        CliCommand::SpectatorBroadcast { mode } => exec_unit("simulate_spectator_broadcast", mode),
        CliCommand::QaG25Readiness { mode } => exec_unit("check_g25_platform_readiness", mode),
        CliCommand::ClientLoop { mode } => exec_unit("run_live_client_loop", mode),
        CliCommand::TheaterPlay { mode } => exec_unit("run_stage3d_theater_player", mode),
        CliCommand::PlaytestCommanderAi { mode } => exec_unit("run_commander_ai_playtest", mode),
        CliCommand::QaG26Readiness { mode } => {
            exec_unit("check_g26_playable_vertical_readiness", mode)
        }
        CliCommand::CardsExpansionAudit { mode } => exec_unit("audit_hsr_planar_expansion", mode),
        CliCommand::NetSessionSync { mode } => exec_unit("run_net_session_sync", mode),
        CliCommand::ArenaTelemetryHud { mode } => exec_unit("run_arena_telemetry_hud", mode),
        CliCommand::QaG27Readiness { mode } => {
            exec_unit("check_g27_expansion_sync_hud_readiness", mode)
        }
        CliCommand::GpuArenaVerify { mode } => exec_unit("verify_gpu_arena_lifecycle", mode),
        CliCommand::FormalInvariants { mode } => exec_unit("run_formal_invariant_suite", mode),
        CliCommand::LoomAudit { mode } => exec_unit("run_loom_concurrency_audit", mode),
        CliCommand::FormalProofRatchet { mode } => exec_unit("check_proof_ratchet_summary", mode),
        CliCommand::QaG28Readiness { mode } => {
            exec_unit("check_g28_formal_verification_readiness", mode)
        }
        CliCommand::ShaderValidate { mode } => exec_unit("validate_all_wgsl_shaders", mode),
        CliCommand::RenderBevyGraph { mode } => exec_unit("inspect_bevy_render_graph", mode),
        CliCommand::GpuOffscreenCapture { mode } => exec_unit("run_offscreen_gpu_capture", mode),
        CliCommand::QaG29Readiness { mode } => exec_unit("check_g29_renderer_readiness", mode),
        CliCommand::FrontierDvsm { mode } => exec_unit("evaluate_dvsm_view_synthesis", mode),
        CliCommand::FrontierDiffusionRelight { mode } => {
            exec_unit("build_diffusion_relight_manifest", mode)
        }
        CliCommand::FrontierLssBrdf { mode } => exec_unit("audit_lss_and_coop_vec_brdf", mode),
        CliCommand::QaG30Readiness { mode } => {
            exec_unit("check_g30_neural_frontier_readiness", mode)
        }
        CliCommand::VgeomLodCut { mode } => exec_unit("build_meshlet_dag_and_lod_cut", mode),
        CliCommand::VgeomPoolAudit { mode } => exec_unit("audit_skinned_meshlet_pool", mode),
        CliCommand::StreamingVtPlan { mode } => exec_unit("plan_virtual_texture_streaming", mode),
        CliCommand::QaG31Readiness { mode } => {
            exec_unit("check_g31_vgeom_streaming_readiness", mode)
        }
        CliCommand::SolariPolicy { mode } => exec_unit("evaluate_solari_lighting_policy", mode),
        CliCommand::SolariPsrAudit { mode } => exec_unit("audit_solari_dual_tlas_and_psr", mode),
        CliCommand::SolariEnvmapVrpt { mode } => {
            exec_unit("plan_envmap_cdf_and_vrpt_clusters", mode)
        }
        CliCommand::QaG32Readiness { mode } => {
            exec_unit("check_g32_solari_lighting_readiness", mode)
        }
        CliCommand::EcsVerifySchedule { mode } => exec_unit("verify_ecs_schedule_soundness", mode),
        CliCommand::SwarmsSoak { mode } => exec_unit("simulate_gpu_ecs_swarm_soak", mode),
        CliCommand::SwarmsFramestatAudit { mode } => {
            exec_unit("audit_gpu_ecs_framestat_ring", mode)
        }
        CliCommand::QaG33Readiness { mode } => {
            exec_unit("check_g33_formal_ecs_swarms_readiness", mode)
        }
        CliCommand::RulesFullAudit { mode } => exec_unit("audit_mtg_full_rules_parity", mode),
        CliCommand::ArenaPlayableSlice { mode } => {
            exec_unit("run_playable_arena_vertical_slice", mode)
        }
        CliCommand::StoryCampaignAudit { mode } => {
            exec_unit("audit_hsr_story_campaign_complete", mode)
        }
        CliCommand::QaG34Readiness { mode } => {
            exec_unit("check_g34_full_rules_and_campaign_readiness", mode)
        }
        CliCommand::ShellShowcase { mode } => exec_unit("run_playable_shell_showcase", mode),
        CliCommand::RulesExactDag { mode } => exec_unit("verify_exact_replacement_dag", mode),
        CliCommand::FormalG35Expansion { mode } => exec_unit("audit_g35_formal_expansion", mode),
        CliCommand::QaG35Readiness { mode } => {
            exec_unit("check_g35_clap_shell_and_exact_dag_readiness", mode)
        }
        CliCommand::DuelShowcase { mode } => exec_unit("run_interactive_duel_showcase", mode),
        CliCommand::BridgeShowcase { mode } => exec_unit("run_live_window_bridge_showcase", mode),
        CliCommand::GpuOffscreen6Scenes { mode } => exec_unit("audit_gpu_offscreen_6_scenes", mode),
        CliCommand::QaG36Readiness { mode } => exec_unit(
            "check_g36_interactive_playable_and_gpu_compute_readiness",
            mode,
        ),
        CliCommand::NetTransportShowcase { mode } => exec_unit("run_net_transport_showcase", mode),
        CliCommand::AudioPlaybackShowcase { mode } => {
            exec_unit("run_audio_playback_bridge_showcase", mode)
        }
        CliCommand::FormalRatchet3 { mode } => exec_unit("audit_formal_ratchet_3", mode),
        CliCommand::QaG37Readiness { mode } => {
            exec_unit("check_g37_multiplayer_audio_fv3_readiness", mode)
        }
        CliCommand::CatalogAudit28k { mode } => exec_unit("run_28k_catalog_audit_showcase", mode),
        CliCommand::ReleasePackageShowcase { mode } => {
            exec_unit("run_release_packager_showcase", mode)
        }
        CliCommand::RunnerDesktopWasmShowcase { mode } => {
            exec_unit("run_desktop_wasm_runner_showcase", mode)
        }
        CliCommand::QaG38Readiness { mode } => {
            exec_unit("check_g38_catalog_packaging_runner_readiness", mode)
        }
        CliCommand::AiDirectorShowcase { mode } => exec_unit("run_live_ai_director_showcase", mode),
        CliCommand::DraftSealedShowcase { mode } => exec_unit("run_draft_sealed_showcase", mode),
        CliCommand::RankedSeasonShowcase { mode } => {
            exec_unit("run_ranked_season_ops_showcase", mode)
        }
        CliCommand::QaG39Readiness { mode } => {
            exec_unit("check_g39_ai_draft_ranked_readiness", mode)
        }
        CliCommand::RenderClothHairShowcase { mode } => {
            exec_unit("run_gpu_cloth_hair_showcase", mode)
        }
        CliCommand::StudioWorkflowShowcase { mode } => {
            exec_unit("run_studio_cli_bridge_showcase", mode)
        }
        CliCommand::QaG40Fv4Summary { mode } => {
            exec_unit("check_g40_formal_ratchet_iv_summary", mode)
        }
        CliCommand::QaG40Readiness { mode } => {
            exec_unit("check_g40_cloth_studio_fv4_readiness", mode)
        }
        CliCommand::CommanderHarvestShowcase { mode } => {
            exec_unit("run_deck_harvester_showcase", mode)
        }
        CliCommand::CommanderXmageOracleShowcase { mode } => {
            exec_unit("run_xmage_log_oracle_showcase", mode)
        }
        CliCommand::CommanderFullCorpusShowcase { mode } => {
            exec_unit("run_full_card_commander_corpus_showcase", mode)
        }
        CliCommand::QaG41Readiness { mode } => {
            exec_unit("check_g41_commander_corpus_readiness", mode)
        }
        CliCommand::MultiplayerPodShowcase { mode } => {
            exec_unit("run_multiplayer_pod_server_showcase", mode)
        }
        CliCommand::AudioSpatialShowcase { mode } => {
            exec_unit("run_spatial_audio_director_showcase", mode)
        }
        CliCommand::ReplayTheaterShowcase { mode } => {
            exec_unit("run_replay_theater_showcase", mode)
        }
        CliCommand::QaG42Readiness { mode } => {
            exec_unit("check_g42_pod_audio_replay_readiness", mode)
        }
        CliCommand::RenderPathtraceTabletopShowcase { mode } => {
            exec_unit("run_gpu_pathtrace_tabletop_showcase", mode)
        }
        CliCommand::RenderUpscalerFramegenShowcase { mode } => {
            exec_unit("run_upscaler_framegen_showcase", mode)
        }
        CliCommand::StageVrmSummonShowcase { mode } => {
            exec_unit("run_vrm_summon_rig_showcase", mode)
        }
        CliCommand::QaG43Readiness { mode } => {
            exec_unit("check_g43_pathtrace_upscaler_vrm_readiness", mode)
        }
        CliCommand::OracleCompilerShowcase { mode } => {
            exec_unit("run_oracle_rule_compiler_showcase", mode)
        }
        CliCommand::CommanderChaosSimShowcase { mode } => {
            exec_unit("run_commander_chaos_sim_showcase", mode)
        }
        CliCommand::QaG44Fv5Summary { mode } => {
            exec_unit("check_g44_formal_ratchet_v_summary", mode)
        }
        CliCommand::QaG44Readiness { mode } => {
            exec_unit("check_g44_oracle_chaos_fv5_readiness", mode)
        }
        CliCommand::UxTabletopHudShowcase { mode } => {
            exec_unit("run_tabletop_hud_ux_showcase", mode)
        }
        CliCommand::TutorialCoachShowcase { mode } => {
            exec_unit("run_tutorial_campaign_coach_showcase", mode)
        }
        CliCommand::CorpusIngestorShowcase { mode } => {
            exec_unit("run_corpus_ingestor_bridge_showcase", mode)
        }
        CliCommand::QaG45Readiness { mode } => {
            exec_unit("check_g45_hud_coach_corpus_readiness", mode)
        }
        CliCommand::StageHsrmdCompileShowcase { mode } => {
            exec_unit("run_hsrmd_stage_compiler_showcase", mode)
        }
        CliCommand::AudioCastExportShowcase { mode } => {
            exec_unit("run_audiobook_cast_export_showcase", mode)
        }
        CliCommand::GenreBridgeShowcase { mode } => {
            exec_unit("run_inscryption_genre_bridge_showcase", mode)
        }
        CliCommand::QaG46Readiness { mode } => {
            exec_unit("check_g46_hsrmd_audiobook_genre_readiness", mode)
        }
        CliCommand::StageHoloSummonShowcase { mode } => {
            exec_unit("run_holo_summon_director_showcase", mode)
        }
        CliCommand::RenderScene11HoloShowcase { mode } => {
            exec_unit("run_gpu_holo_summon_showcase", mode)
        }
        CliCommand::UiBoardClarityShowcase { mode } => {
            exec_unit("run_board_clarity_governor_showcase", mode)
        }
        CliCommand::QaG47Readiness { mode } => {
            exec_unit("check_g47_holo_summon_clarity_readiness", mode)
        }
        CliCommand::RulesRecursiveSubgameShowcase { mode } => {
            exec_unit("run_recursive_subgame_showcase", mode)
        }
        CliCommand::RulesLayerDependencyShowcase { mode } => {
            exec_unit("run_layer_dependency_solver_showcase", mode)
        }
        CliCommand::CorpusPermutationMatrixShowcase { mode } => {
            exec_unit("run_commander_permutation_matrix_showcase", mode)
        }
        CliCommand::QaG48Readiness { mode } => {
            exec_unit("check_g48_recursive_layers_permutations_readiness", mode)
        }
        CliCommand::RoguelikeDivergentEquationsShowcase { mode } => {
            exec_unit("run_divergent_universe_equations_showcase", mode)
        }
        CliCommand::RoguelikeCurrencyWarsMarketShowcase { mode } => {
            exec_unit("run_currency_wars_market_showcase", mode)
        }
        CliCommand::PvpveRaccoonBetrayalShowcase { mode } => {
            exec_unit("run_raccoon_betrayal_director_showcase", mode)
        }
        CliCommand::QaG49Readiness { mode } => {
            exec_unit("check_g49_divergent_currency_raccoon_readiness", mode)
        }
        CliCommand::QaFormalRatchetViShowcase { mode } => {
            exec_unit("run_formal_ratchet_vi_showcase", mode)
        }
        CliCommand::QaDiffTriadShowcase { mode } => {
            exec_unit("run_diff_triad_harness_showcase", mode)
        }
        CliCommand::QaLiveReleaseGateShowcase { mode } => {
            exec_unit("run_live_release_gate_showcase", mode)
        }
        CliCommand::QaG50Readiness { mode } => {
            exec_unit("check_g50_formal_triad_release_gate_readiness", mode)
        }
        CliCommand::QaDecklistImportReport { mode } => exec_unit("decklist_import_report", mode),
        CliCommand::QaDedicatedServerReport { mode } => exec_unit("dedicated_server_report", mode),
        CliCommand::QaWorktreeOrchestratorReport { mode } => {
            exec_unit("worktree_orchestrator_report", mode)
        }
        CliCommand::QaDesignWorkbenchReport { mode } => exec_unit("design_workbench_report", mode),
        CliCommand::QaCardRendererAndExplainerReport { mode } => {
            exec_unit("card_renderer_and_explainer_report", mode)
        }
        CliCommand::QaPlayableModesHubReport { mode } => {
            exec_unit("playable_modes_hub_report", mode)
        }
    }
}
