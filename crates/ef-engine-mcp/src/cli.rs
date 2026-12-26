//! Zero-dependency developer CLI parser and dispatcher for `ef-cli`.

use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::tools::{call_tool, list_tool_definitions};

/// Output formatting preference selected via `--json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliOutputMode {
    /// Human-readable text summary.
    Human,
    /// Pretty-printed JSON stdout.
    Json,
}

/// Supported preset selectors for `ef-cli engine layers`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerPreset {
    /// *Blood Moon* + *Urborg* CR 613.8 acyclic dependency.
    BloodMoonUrborg,
    /// *Humility* + *Opalescence* CR 613.8b cycle fallback.
    HumilityOpalescence,
}

impl LayerPreset {
    fn as_tool_str(self) -> &'static str {
        match self {
            Self::BloodMoonUrborg => "blood-moon",
            Self::HumilityOpalescence => "humility",
        }
    }
}

/// Supported edit execution mode for `ef-cli scene edit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditExecutionMode {
    /// Commit the edit and emit the updated scene document.
    Apply,
    /// Validate and preview digest changes without committing.
    DryRun,
}

/// Structured command produced by [`parse_args`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliCommand {
    /// Print CLI usage help.
    Help,
    /// `cr lookup <rule_id> [--rules <path>] [--json]`
    CrLookup {
        query: String,
        rules_path: Option<PathBuf>,
        mode: CliOutputMode,
    },
    /// `engine inspect [--json]`
    EngineInspect { mode: CliOutputMode },
    /// `engine step [--steps <n>] [--json]`
    EngineStep { steps: u64, mode: CliOutputMode },
    /// `engine layers [--preset blood-moon|humility] [--json]`
    EngineLayers {
        preset: LayerPreset,
        mode: CliOutputMode,
    },
    /// `engine subgame [--depth <n>] [--max-depth <n>] [--json]`
    EngineSubgame {
        depth: u64,
        max_depth: u64,
        mode: CliOutputMode,
    },
    /// `corpus run [--games-per-format <n>] [--seed <n>] [--json]`
    CorpusRun {
        games_per_format: u64,
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    /// `perf profile [--baseline <path>] [--json]`
    PerfProfile {
        baseline_path: Option<PathBuf>,
        mode: CliOutputMode,
    },
    /// `ci verify [--rules <path>] [--baseline <path>] [--games-per-format <n>] [--json]`
    CiVerify {
        rules_path: Option<PathBuf>,
        baseline_path: Option<PathBuf>,
        games_per_format: Option<u64>,
        mode: CliOutputMode,
    },
    /// `asset validate --manifest <path> [--profile commercial|non-commercial] [--json]`
    AssetValidate {
        manifest_path: PathBuf,
        profile: String,
        mode: CliOutputMode,
    },
    /// `scene inspect --scene <path> [--json]`
    SceneInspect {
        scene_path: PathBuf,
        mode: CliOutputMode,
    },
    /// `scene edit --scene <path> --command <path> [--dry-run] [--json]`
    SceneEdit {
        scene_path: PathBuf,
        command_path: PathBuf,
        execution: EditExecutionMode,
        mode: CliOutputMode,
    },
    /// `scene validate-script --graph <path> [--json]`
    SceneValidateScript {
        graph_path: PathBuf,
        mode: CliOutputMode,
    },
    /// `scene gizmo --scene <path> --node <id> --mode translate|rotate|scale --axis x|y|z|xy|xz|yz|uniform --delta <f> [--snap-step <f>] [--json]`
    SceneGizmo {
        scene_path: PathBuf,
        node_id: String,
        gizmo_mode: String,
        axis: String,
        delta: String,
        snap_step: Option<String>,
        mode: CliOutputMode,
    },
    /// `render check [--profile desktop-120|desktop-60|handheld|mobile] [--json]`
    RenderCheck {
        profile: String,
        mode: CliOutputMode,
    },
    /// `rig retarget [--source-scale <f>] [--target-scale <f>] [--gesture <g>] [--json]`
    RigRetarget {
        source_scale: Option<String>,
        target_scale: Option<String>,
        gesture: Option<String>,
        mode: CliOutputMode,
    },
    /// `cards inspect [--set penacony|penacony-set2|xianzhou|amphoreus|hss|jarilo-vi|all] [--draft-sim] [--seed <n>] [--json]`
    CardsInspect {
        set: String,
        draft_sim: bool,
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    /// `cards generate [--set penacony|hss|jarilo-vi] --out <dir> [--scope mythics|full] [--profile non-commercial|commercial] [--json]`
    CardsGenerate {
        set: String,
        out_dir: PathBuf,
        scope: String,
        profile: String,
        mode: CliOutputMode,
    },
    /// `import set --input <path> [--format auto|mtgjson-set|mtgjson-atomic|scryfall|hsr-custom] [--out-worklist <path>] [--out-rust <path>] [--lanes <n>] [--json]`
    ImportSet {
        input_path: PathBuf,
        format: String,
        out_worklist: Option<PathBuf>,
        out_rust: Option<PathBuf>,
        lanes: u64,
        mode: CliOutputMode,
    },
    /// `import worklist --input <path> [--format ...] [--lanes <n>] [--json]`
    ImportWorklist {
        input_path: PathBuf,
        format: String,
        lanes: u64,
        mode: CliOutputMode,
    },
    /// `assets audit-lfs --dir <path> [--gitattributes <path>] [--virtual-prefix <prefix>] [--max-non-lfs-bytes <n>] [--json]`
    AssetsAuditLfs {
        dir: PathBuf,
        gitattributes_path: Option<PathBuf>,
        virtual_prefix: Option<String>,
        max_non_lfs_bytes: u64,
        mode: CliOutputMode,
    },
    /// `diff render [--resolution <n>] [--out-heatmaps <dir>] [--json]`
    DiffRender {
        resolution: Option<u64>,
        out_heatmaps: Option<PathBuf>,
        mode: CliOutputMode,
    },
    /// `diff gameplay [--fuzz-seeds <n>] [--steps <n>] [--seed <n>] [--json]`
    DiffGameplay {
        fuzz_seeds: Option<u64>,
        steps: Option<u64>,
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    /// `diff gui [--json]`
    DiffGui { mode: CliOutputMode },
    /// `diff compare-frames --scene card|hosiery|fishnet|boss [--mode tier1|tier3|tier4] [--resolution <n>] [--perturbation <f>] [--json]`
    DiffCompareFrames {
        scene: String,
        render_mode: String,
        resolution: Option<u64>,
        perturbation: Option<String>,
        mode: CliOutputMode,
    },
    /// `campaign inspect [--world <w>] [--json]`
    CampaignInspect { world: String, mode: CliOutputMode },
    /// `assets bake --set <set> --out <dir> [--scope sample|mythics|full] [--profile non-commercial|commercial] [--json]`
    AssetsBake {
        set: String,
        out_dir: PathBuf,
        scope: String,
        profile: String,
        mode: CliOutputMode,
    },
    /// `import bulk-benchmark [--lanes <n>] [--batch-size <n>] [--scale <n>] [--json]`
    ImportBulkBenchmark {
        lanes: Option<u64>,
        batch_size: Option<u64>,
        scale: Option<u64>,
        mode: CliOutputMode,
    },
    /// `assets lfs-plan --source <dir> --set <slug> [--stage-dir <dir>] [--json]`
    AssetsLfsPlan {
        source_dir: PathBuf,
        set_slug: String,
        stage_dir: Option<PathBuf>,
        mode: CliOutputMode,
    },
    /// `diff gpu-golden --out <dir> [--resolution <n>] [--perturbation <f>] [--json]`
    DiffGpuGolden {
        out_dir: PathBuf,
        resolution: Option<u64>,
        perturbation: Option<String>,
        mode: CliOutputMode,
    },
    /// `tournament scenarios [--category all|stack|layers|replacement|loops|commander|multiplayer] [--json]`
    TournamentScenarios {
        category: String,
        mode: CliOutputMode,
    },
    /// `tournament corpus [--games-per-format <n>] [--seed <n>] [--json]`
    TournamentCorpus {
        games_per_format: Option<u64>,
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    /// `tournament threats [--seats <n>] [--seed <n>] [--json]`
    TournamentThreats {
        seats: Option<u64>,
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    /// `tournament swiss [--players <n>] [--rounds <n>] [--format cedh|commander|duel|bo3] [--seed <n>] [--json]`
    TournamentSwiss {
        players: Option<u64>,
        rounds: Option<u64>,
        format: String,
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    /// `deck parse-mulligan [--format standard|commander|limited|bo1-wishboard|hsr-story-duel] [--seed <n>] [--mulligans <n>] [--free-first] [--file <path>] [--json]`
    DeckParseMulligan {
        format: String,
        seed: Option<u64>,
        mulligans: Option<u64>,
        free_first: bool,
        file: Option<PathBuf>,
        mode: CliOutputMode,
    },
    /// `arena layout [--mode 1v1|4p-commander] [--clarity cinematic_3d|combat_focus_3d|tactical_flat_overlay] [--stress] [--tokens <n>] [--triggers <n>] [--json]`
    ArenaLayout {
        viewport_mode: String,
        clarity_mode: String,
        stress: bool,
        tokens: Option<u64>,
        triggers: Option<u64>,
        mode: CliOutputMode,
    },
    /// `match step [--format bo3-1v1|commander-4p] [--seed <n>] [--clarity cinematic_3d|combat_focus_3d|tactical_flat_overlay] [--split <n>] [--json]`
    MatchStep {
        format: String,
        seed: Option<u64>,
        clarity_mode: String,
        split: Option<u64>,
        mode: CliOutputMode,
    },
    /// `arena parity [--json]`
    ArenaParity { mode: CliOutputMode },
    /// `bevy-3d step [--tokens <n>] [--max-hero <n>] [--max-total <n>] [--json]`
    Bevy3dStep {
        tokens: Option<u64>,
        max_hero: Option<u64>,
        max_total: Option<u64>,
        mode: CliOutputMode,
    },
    /// `mechanics verify [--json]`
    MechanicsVerify { mode: CliOutputMode },
    /// `lobby simulate [--json]`
    LobbySimulate { mode: CliOutputMode },
    /// `story run [--json]`
    StoryRun { mode: CliOutputMode },
    /// `audio step [--json]`
    AudioStep { mode: CliOutputMode },
    /// `audio license-audit [--profile commercial|non-commercial] [--json]`
    AudioLicenseAudit {
        profile: Option<String>,
        mode: CliOutputMode,
    },
    /// `voice resolve [--json]`
    VoiceResolve { mode: CliOutputMode },
    /// `vfx compile [--json]`
    VfxCompile { mode: CliOutputMode },
    /// `roguelike simulate [--seed <n>] [--ascension <n>] [--json]`
    RoguelikeSimulate {
        seed: Option<u64>,
        ascension: Option<u8>,
        mode: CliOutputMode,
    },
    /// `roguelike verify-daily [--seed-key <key>] [--actions <json>] [--json]`
    RoguelikeVerifyDaily {
        seed_key: Option<String>,
        actions_json: Option<String>,
        mode: CliOutputMode,
    },
    /// `pvpve simulate [--seed <n>] [--json]`
    PvpveSimulate {
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    /// `meta evaluate [--json]`
    MetaEvaluate { mode: CliOutputMode },
    /// `cards factory [--cards <json>] [--json]`
    CardsFactory {
        cards_json: Option<String>,
        mode: CliOutputMode,
    },
    /// `render viewport-plan [--target all|desktop|mobile|webgpu] [--width <n>] [--height <n>] [--heroes <n>] [--json]`
    RenderViewportPlan {
        target: Option<String>,
        width: Option<u64>,
        height: Option<u64>,
        heroes: Option<u64>,
        mode: CliOutputMode,
    },
    /// `qa extended-soak [--seed <n>] [--json]`
    QaExtendedSoak {
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    /// `qa readiness [--seed <n>] [--json]`
    QaReadiness {
        seed: Option<u64>,
        mode: CliOutputMode,
    },
    /// `render wgpu-descriptors [--json]`
    RenderWgpuDescriptors { mode: CliOutputMode },
    /// `import multi-set-plan [--json]`
    ImportMultiSetPlan { mode: CliOutputMode },
    /// `spectator broadcast [--json]`
    SpectatorBroadcast { mode: CliOutputMode },
    /// `qa g25-readiness [--json]`
    QaG25Readiness { mode: CliOutputMode },
    /// `client loop [--json]`
    ClientLoop { mode: CliOutputMode },
    /// `theater play [--json]`
    TheaterPlay { mode: CliOutputMode },
    /// `playtest commander-ai [--json]`
    PlaytestCommanderAi { mode: CliOutputMode },
    /// `qa g26-readiness [--json]`
    QaG26Readiness { mode: CliOutputMode },
    /// `cards expansion-audit [--json]`
    CardsExpansionAudit { mode: CliOutputMode },
    /// `net session-sync [--json]`
    NetSessionSync { mode: CliOutputMode },
    /// `arena telemetry-hud [--json]`
    ArenaTelemetryHud { mode: CliOutputMode },
    /// `qa g27-readiness [--json]`
    QaG27Readiness { mode: CliOutputMode },
    /// `gpu arena-verify [--json]`
    GpuArenaVerify { mode: CliOutputMode },
    /// `formal invariants [--json]`
    FormalInvariants { mode: CliOutputMode },
    /// `loom audit [--json]`
    LoomAudit { mode: CliOutputMode },
    /// `formal proof-ratchet [--json]`
    FormalProofRatchet { mode: CliOutputMode },
    /// `qa g28-readiness [--json]`
    QaG28Readiness { mode: CliOutputMode },
    /// `shader validate [--json]`
    ShaderValidate { mode: CliOutputMode },
    /// `render bevy-graph [--json]`
    RenderBevyGraph { mode: CliOutputMode },
    /// `gpu offscreen-capture [--json]`
    GpuOffscreenCapture { mode: CliOutputMode },
    /// `qa g29-readiness [--json]`
    QaG29Readiness { mode: CliOutputMode },
    /// `frontier dvsm [--json]`
    FrontierDvsm { mode: CliOutputMode },
    /// `frontier diffusion-relight [--json]`
    FrontierDiffusionRelight { mode: CliOutputMode },
    /// `frontier lss-brdf [--json]`
    FrontierLssBrdf { mode: CliOutputMode },
    /// `qa g30-readiness [--json]`
    QaG30Readiness { mode: CliOutputMode },
    /// `vgeom lod-cut [--json]`
    VgeomLodCut { mode: CliOutputMode },
    /// `vgeom pool-audit [--json]`
    VgeomPoolAudit { mode: CliOutputMode },
    /// `streaming vt-plan [--json]`
    StreamingVtPlan { mode: CliOutputMode },
    /// `qa g31-readiness [--json]`
    QaG31Readiness { mode: CliOutputMode },
    /// `solari policy [--json]`
    SolariPolicy { mode: CliOutputMode },
    /// `solari psr-audit [--json]`
    SolariPsrAudit { mode: CliOutputMode },
    /// `solari envmap-vrpt [--json]`
    SolariEnvmapVrpt { mode: CliOutputMode },
    /// `qa g32-readiness [--json]`
    QaG32Readiness { mode: CliOutputMode },
    /// `ecs verify-schedule [--json]`
    EcsVerifySchedule { mode: CliOutputMode },
    /// `swarms soak [--json]`
    SwarmsSoak { mode: CliOutputMode },
    /// `swarms framestat-audit [--json]`
    SwarmsFramestatAudit { mode: CliOutputMode },
    /// `qa g33-readiness [--json]`
    QaG33Readiness { mode: CliOutputMode },
    /// `rules full-audit [--json]`
    RulesFullAudit { mode: CliOutputMode },
    /// `arena playable-slice [--json]`
    ArenaPlayableSlice { mode: CliOutputMode },
    /// `story campaign-audit [--json]`
    StoryCampaignAudit { mode: CliOutputMode },
    /// `qa g34-readiness [--json]`
    QaG34Readiness { mode: CliOutputMode },
    /// `mcp list-tools [--json]`
    McpListTools { mode: CliOutputMode },
}

/// Deterministic exit code and rendered output returned by [`run_cli`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliRunResult {
    /// Exit status (`0` OK, `1` check failed, `2` usage error).
    pub exit_code: i32,
    /// Rendered stdout (or stderr message on usage error).
    pub output: String,
}

const HELP_TEXT: &str = "\
ef-cli - Unified headless developer CLI for Elysian Fields (94 MCP tools)

USAGE:
  ef-cli cr lookup <rule_id> [--rules <path>] [--json]
  ef-cli engine inspect [--json]
  ef-cli engine step [--steps <n>] [--json]
  ef-cli engine layers [--preset blood-moon|humility] [--json]
  ef-cli engine subgame [--depth <n>] [--max-depth <n>] [--json]
  ef-cli corpus run [--games-per-format <n>] [--seed <n>] [--json]
  ef-cli perf profile [--baseline <path>] [--json]
  ef-cli ci verify [--rules <path>] [--baseline <path>] [--games-per-format <n>] [--json]
  ef-cli campaign inspect [--world herta-space-station|jarilo-vi|xianzhou-luofu|penacony|amphoreus|planarcadia|all] [--json]
  ef-cli asset validate --manifest <path> [--profile commercial|non-commercial] [--json]
  ef-cli assets bake --set penacony|penacony-set2|xianzhou|amphoreus --out <dir> [--scope sample|mythics|full] [--profile non-commercial|commercial] [--json]
  ef-cli assets audit-lfs --dir <path> [--gitattributes <path>] [--virtual-prefix <prefix>] [--max-non-lfs-bytes <n>] [--json]
  ef-cli assets lfs-plan --source <dir> --set <slug> [--stage-dir <dir>] [--json]
  ef-cli scene inspect --scene <path> [--json]
  ef-cli scene edit --scene <path> --command <path> [--dry-run] [--json]
  ef-cli scene validate-script --graph <path> [--json]
  ef-cli scene gizmo --scene <path> --node <id> --mode translate|rotate|scale --axis x|y|z|xy|xz|yz|uniform --delta <f> [--snap-step <f>] [--json]
  ef-cli render check [--profile desktop-120|desktop-60|handheld|mobile] [--json]
  ef-cli rig retarget [--source-scale <f>] [--target-scale <f>] [--gesture <g>] [--json]
  ef-cli cards inspect [--set penacony|penacony-set2|xianzhou|amphoreus|hss|jarilo-vi|all] [--draft-sim] [--seed <n>] [--json]
  ef-cli cards generate [--set penacony|hss|jarilo-vi] --out <dir> [--scope mythics|full] [--profile non-commercial|commercial] [--json]
  ef-cli import set --input <path> [--format auto|mtgjson-set|mtgjson-atomic|scryfall|hsr-custom] [--out-worklist <path>] [--out-rust <path>] [--lanes <n>] [--json]
  ef-cli import worklist --input <path> [--format auto|mtgjson-set|mtgjson-atomic|scryfall|hsr-custom] [--lanes <n>] [--json]
  ef-cli import bulk-benchmark [--lanes <n>] [--batch-size <n>] [--scale <n>] [--json]
  ef-cli diff render [--resolution <n>] [--out-heatmaps <dir>] [--json]
  ef-cli diff gameplay [--fuzz-seeds <n>] [--steps <n>] [--seed <n>] [--json]
  ef-cli diff gui [--json]
  ef-cli diff compare-frames --scene card|hosiery|fishnet|boss [--mode tier1|tier3|tier4] [--resolution <n>] [--perturbation <f>] [--json]
  ef-cli diff gpu-golden --out <dir> [--resolution <n>] [--perturbation <f>] [--json]
  ef-cli tournament scenarios [--category all|stack|layers|replacement|loops|commander|multiplayer] [--json]
  ef-cli tournament corpus [--games-per-format <n>] [--seed <n>] [--json]
  ef-cli tournament threats [--seats <n>] [--seed <n>] [--json]
  ef-cli tournament swiss [--players <n>] [--rounds <n>] [--format cedh|commander|duel|bo3] [--seed <n>] [--json]
  ef-cli deck parse-mulligan [--format standard|commander|limited|bo1-wishboard|hsr-story-duel] [--seed <n>] [--mulligans <n>] [--free-first] [--file <path>] [--json]
  ef-cli arena layout [--mode 1v1|4p-commander] [--clarity cinematic_3d|combat_focus_3d|tactical_flat_overlay] [--stress] [--tokens <n>] [--triggers <n>] [--json]
  ef-cli arena parity [--json]
  ef-cli match step [--format bo3-1v1|commander-4p] [--seed <n>] [--clarity cinematic_3d|combat_focus_3d|tactical_flat_overlay] [--split <n>] [--json]
  ef-cli bevy-3d step [--tokens <n>] [--max-hero <n>] [--max-total <n>] [--json]
  ef-cli mechanics verify [--json]
  ef-cli lobby simulate [--json]
  ef-cli story run [--json]
  ef-cli audio step [--json]
  ef-cli audio license-audit [--profile commercial|non-commercial] [--json]
  ef-cli voice resolve [--json]
  ef-cli vfx compile [--json]
  ef-cli roguelike simulate [--seed <n>] [--ascension <n>] [--json]
  ef-cli roguelike verify-daily [--seed-key <key>] [--actions <json>] [--json]
  ef-cli pvpve simulate [--seed <n>] [--json]
  ef-cli meta evaluate [--json]
  ef-cli cards factory [--cards <json>] [--json]
  ef-cli render viewport-plan [--target all|desktop|mobile|webgpu] [--width <n>] [--height <n>] [--heroes <n>] [--json]
  ef-cli qa extended-soak [--seed <n>] [--json]
  ef-cli qa readiness [--seed <n>] [--json]
  ef-cli render wgpu-descriptors [--json]
  ef-cli import multi-set-plan [--json]
  ef-cli spectator broadcast [--json]
  ef-cli qa g25-readiness [--json]
  ef-cli client loop [--json]
  ef-cli theater play [--json]
  ef-cli playtest commander-ai [--json]
  ef-cli qa g26-readiness [--json]
  ef-cli cards expansion-audit [--json]
  ef-cli net session-sync [--json]
  ef-cli arena telemetry-hud [--json]
  ef-cli qa g27-readiness [--json]
  ef-cli gpu arena-verify [--json]
  ef-cli formal invariants [--json]
  ef-cli loom audit [--json]
  ef-cli formal proof-ratchet [--json]
  ef-cli qa g28-readiness [--json]
  ef-cli shader validate [--json]
  ef-cli render bevy-graph [--json]
  ef-cli gpu offscreen-capture [--json]
  ef-cli qa g29-readiness [--json]
  ef-cli frontier dvsm [--json]
  ef-cli frontier diffusion-relight [--json]
  ef-cli frontier lss-brdf [--json]
  ef-cli qa g30-readiness [--json]
  ef-cli vgeom lod-cut [--json]
  ef-cli vgeom pool-audit [--json]
  ef-cli streaming vt-plan [--json]
  ef-cli qa g31-readiness [--json]
  ef-cli solari policy [--json]
  ef-cli solari psr-audit [--json]
  ef-cli solari envmap-vrpt [--json]
  ef-cli qa g32-readiness [--json]
  ef-cli ecs verify-schedule [--json]
  ef-cli swarms soak [--json]
  ef-cli swarms framestat-audit [--json]
  ef-cli qa g33-readiness [--json]
  ef-cli rules full-audit [--json]
  ef-cli arena playable-slice [--json]
  ef-cli story campaign-audit [--json]
  ef-cli qa g34-readiness [--json]
  ef-cli mcp list-tools [--json]
  ef-cli --help | -h
";

fn take_value(args: &[String], idx: &mut usize, flag: &str) -> Result<String, String> {
    let next = args
        .get(*idx + 1)
        .ok_or_else(|| format!("missing value for flag '{flag}'"))?;
    *idx += 1;
    Ok(next.clone())
}

fn parse_u64_flag(args: &[String], idx: &mut usize, flag: &str) -> Result<u64, String> {
    let raw = take_value(args, idx, flag)?;
    raw.parse::<u64>()
        .map_err(|err| format!("invalid integer for '{flag}' ('{raw}'): {err}"))
}

fn parse_f64_flag_str(args: &[String], idx: &mut usize, flag: &str) -> Result<String, String> {
    let raw = take_value(args, idx, flag)?;
    let parsed = raw
        .parse::<f64>()
        .map_err(|err| format!("invalid number for '{flag}' ('{raw}'): {err}"))?;
    if !parsed.is_finite() {
        return Err(format!("non-finite number for '{flag}' ('{raw}')"));
    }
    Ok(raw)
}

/// Parses CLI arguments (excluding argv[0]) into a typed [`CliCommand`].
pub fn parse_args(args: &[String]) -> Result<CliCommand, String> {
    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
        return Ok(CliCommand::Help);
    }

    let first = args[0].as_str();
    let second = args.get(1).map(String::as_str);

    match (first, second) {
        ("cr", Some("lookup")) => parse_cr_lookup(&args[2..]),
        ("engine", Some("inspect")) => Ok(CliCommand::EngineInspect {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("engine", Some("step")) => parse_engine_step(&args[2..]),
        ("engine", Some("layers")) => parse_engine_layers(&args[2..]),
        ("engine", Some("subgame")) => parse_engine_subgame(&args[2..]),
        ("corpus", Some("run")) => parse_corpus_run(&args[2..]),
        ("perf", Some("profile")) => parse_perf_profile(&args[2..]),
        ("ci", Some("verify")) => parse_ci_verify(&args[2..]),
        ("asset", Some("validate")) => parse_asset_validate(&args[2..]),
        ("scene", Some("inspect")) => parse_scene_inspect(&args[2..]),
        ("scene", Some("edit")) => parse_scene_edit(&args[2..]),
        ("scene", Some("validate-script")) => parse_scene_validate_script(&args[2..]),
        ("scene", Some("gizmo")) => parse_scene_gizmo(&args[2..]),
        ("render", Some("check")) => parse_render_check(&args[2..]),
        ("render", Some("viewport-plan")) => parse_render_viewport_plan(&args[2..]),
        ("render", Some("wgpu-descriptors")) => Ok(CliCommand::RenderWgpuDescriptors {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("rig", Some("retarget")) => parse_rig_retarget(&args[2..]),
        ("cards", Some("inspect")) => parse_cards_inspect(&args[2..]),
        ("cards", Some("generate")) => parse_cards_generate(&args[2..]),
        ("cards", Some("factory")) => parse_cards_factory(&args[2..]),
        ("import", Some("set")) => parse_import_set(&args[2..]),
        ("import", Some("worklist")) => parse_import_worklist(&args[2..]),
        ("import", Some("bulk-benchmark")) => parse_import_bulk_benchmark(&args[2..]),
        ("import", Some("multi-set-plan")) => Ok(CliCommand::ImportMultiSetPlan {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("spectator", Some("broadcast")) => Ok(CliCommand::SpectatorBroadcast {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("campaign", Some("inspect")) => parse_campaign_inspect(&args[2..]),
        ("assets", Some("audit-lfs")) => parse_assets_audit_lfs(&args[2..]),
        ("assets", Some("bake")) => parse_assets_bake(&args[2..]),
        ("assets", Some("lfs-plan")) => parse_assets_lfs_plan(&args[2..]),
        ("diff", Some("render")) => parse_diff_render(&args[2..]),
        ("diff", Some("gameplay")) => parse_diff_gameplay(&args[2..]),
        ("diff", Some("gui")) => Ok(CliCommand::DiffGui {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("diff", Some("compare-frames")) => parse_diff_compare_frames(&args[2..]),
        ("diff", Some("gpu-golden")) => parse_diff_gpu_golden(&args[2..]),
        ("tournament", Some("scenarios")) => parse_tournament_scenarios(&args[2..]),
        ("tournament", Some("corpus")) => parse_tournament_corpus(&args[2..]),
        ("tournament", Some("threats")) => parse_tournament_threats(&args[2..]),
        ("tournament", Some("swiss")) => parse_tournament_swiss(&args[2..]),
        ("deck", Some("parse-mulligan")) => parse_deck_parse_mulligan(&args[2..]),
        ("arena", Some("layout")) => parse_arena_layout(&args[2..]),
        ("arena", Some("parity")) => Ok(CliCommand::ArenaParity {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("match", Some("step")) => parse_match_step(&args[2..]),
        ("bevy-3d", Some("step")) => parse_bevy_3d_step(&args[2..]),
        ("mechanics", Some("verify")) => Ok(CliCommand::MechanicsVerify {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("lobby", Some("simulate")) => Ok(CliCommand::LobbySimulate {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("story", Some("run")) => Ok(CliCommand::StoryRun {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("audio", Some("step")) => Ok(CliCommand::AudioStep {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("audio", Some("license-audit")) => parse_audio_license_audit(&args[2..]),
        ("voice", Some("resolve")) => Ok(CliCommand::VoiceResolve {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("vfx", Some("compile")) => Ok(CliCommand::VfxCompile {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("roguelike", Some("simulate")) => parse_roguelike_simulate(&args[2..]),
        ("roguelike", Some("verify-daily")) => parse_roguelike_verify_daily(&args[2..]),
        ("pvpve", Some("simulate")) => parse_pvpve_simulate(&args[2..]),
        ("meta", Some("evaluate")) => Ok(CliCommand::MetaEvaluate {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("qa", Some("extended-soak")) => parse_qa_extended_soak(&args[2..]),
        ("qa", Some("readiness")) => parse_qa_readiness(&args[2..]),
        ("qa", Some("g25-readiness")) => Ok(CliCommand::QaG25Readiness {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("client", Some("loop")) => Ok(CliCommand::ClientLoop {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("theater", Some("play")) => Ok(CliCommand::TheaterPlay {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("playtest", Some("commander-ai")) => Ok(CliCommand::PlaytestCommanderAi {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("qa", Some("g26-readiness")) => Ok(CliCommand::QaG26Readiness {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("cards", Some("expansion-audit")) => Ok(CliCommand::CardsExpansionAudit {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("net", Some("session-sync")) => Ok(CliCommand::NetSessionSync {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("arena", Some("telemetry-hud")) => Ok(CliCommand::ArenaTelemetryHud {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("qa", Some("g27-readiness")) => Ok(CliCommand::QaG27Readiness {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("gpu", Some("arena-verify")) => Ok(CliCommand::GpuArenaVerify {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("formal", Some("invariants")) => Ok(CliCommand::FormalInvariants {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("loom", Some("audit")) => Ok(CliCommand::LoomAudit {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("formal", Some("proof-ratchet")) => Ok(CliCommand::FormalProofRatchet {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("qa", Some("g28-readiness")) => Ok(CliCommand::QaG28Readiness {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("shader", Some("validate")) => Ok(CliCommand::ShaderValidate {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("render", Some("bevy-graph")) => Ok(CliCommand::RenderBevyGraph {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("gpu", Some("offscreen-capture")) => Ok(CliCommand::GpuOffscreenCapture {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("qa", Some("g29-readiness")) => Ok(CliCommand::QaG29Readiness {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("frontier", Some("dvsm")) => Ok(CliCommand::FrontierDvsm {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("frontier", Some("diffusion-relight")) => Ok(CliCommand::FrontierDiffusionRelight {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("frontier", Some("lss-brdf")) => Ok(CliCommand::FrontierLssBrdf {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("qa", Some("g30-readiness")) => Ok(CliCommand::QaG30Readiness {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("vgeom", Some("lod-cut")) => Ok(CliCommand::VgeomLodCut {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("vgeom", Some("pool-audit")) => Ok(CliCommand::VgeomPoolAudit {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("streaming", Some("vt-plan")) => Ok(CliCommand::StreamingVtPlan {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("qa", Some("g31-readiness")) => Ok(CliCommand::QaG31Readiness {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("solari", Some("policy")) => Ok(CliCommand::SolariPolicy {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("solari", Some("psr-audit")) => Ok(CliCommand::SolariPsrAudit {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("solari", Some("envmap-vrpt")) => Ok(CliCommand::SolariEnvmapVrpt {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("qa", Some("g32-readiness")) => Ok(CliCommand::QaG32Readiness {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("ecs", Some("verify-schedule")) => Ok(CliCommand::EcsVerifySchedule {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("swarms", Some("soak")) => Ok(CliCommand::SwarmsSoak {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("swarms", Some("framestat-audit")) => Ok(CliCommand::SwarmsFramestatAudit {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("qa", Some("g33-readiness")) => Ok(CliCommand::QaG33Readiness {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("rules", Some("full-audit")) => Ok(CliCommand::RulesFullAudit {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("arena", Some("playable-slice")) => Ok(CliCommand::ArenaPlayableSlice {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("story", Some("campaign-audit")) => Ok(CliCommand::StoryCampaignAudit {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("qa", Some("g34-readiness")) => Ok(CliCommand::QaG34Readiness {
            mode: parse_mode_only(&args[2..])?,
        }),
        ("mcp", Some("list-tools")) => Ok(CliCommand::McpListTools {
            mode: parse_mode_only(&args[2..])?,
        }),
        _ => Err(format!(
            "unrecognized command '{}'; run with --help for usage",
            args.join(" ")
        )),
    }
}

fn parse_mode_only(args: &[String]) -> Result<CliOutputMode, String> {
    let mut mode = CliOutputMode::Human;
    for arg in args {
        match arg.as_str() {
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unexpected argument '{other}'")),
        }
    }
    Ok(mode)
}

fn parse_audio_license_audit(args: &[String]) -> Result<CliCommand, String> {
    let mut profile: Option<String> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--profile" => {
                let raw = take_value(args, &mut i, "--profile")?;
                match raw.as_str() {
                    "commercial" | "non-commercial" | "non_commercial" => profile = Some(raw),
                    other => {
                        return Err(format!(
                            "invalid profile '{other}' (expected 'commercial' or 'non-commercial')"
                        ));
                    }
                }
            }
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'audio license-audit'")),
        }
        i += 1;
    }
    Ok(CliCommand::AudioLicenseAudit { profile, mode })
}

fn parse_roguelike_simulate(args: &[String]) -> Result<CliCommand, String> {
    let mut seed: Option<u64> = None;
    let mut ascension: Option<u8> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--seed" => seed = Some(parse_u64_flag(args, &mut i, "--seed")?),
            "--ascension" => {
                let raw = parse_u64_flag(args, &mut i, "--ascension")?;
                if raw > 20 {
                    return Err(format!(
                        "invalid integer for '--ascension' ('{raw}'): must be in 0..=20"
                    ));
                }
                ascension = Some(u8::try_from(raw).unwrap_or(0));
            }
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'roguelike simulate'")),
        }
        i += 1;
    }
    Ok(CliCommand::RoguelikeSimulate {
        seed,
        ascension,
        mode,
    })
}

fn parse_roguelike_verify_daily(args: &[String]) -> Result<CliCommand, String> {
    let mut seed_key: Option<String> = None;
    let mut actions_json: Option<String> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--seed-key" => seed_key = Some(take_value(args, &mut i, "--seed-key")?),
            "--actions" => actions_json = Some(take_value(args, &mut i, "--actions")?),
            "--json" => mode = CliOutputMode::Json,
            other => {
                return Err(format!(
                    "unknown flag '{other}' for 'roguelike verify-daily'"
                ));
            }
        }
        i += 1;
    }
    Ok(CliCommand::RoguelikeVerifyDaily {
        seed_key,
        actions_json,
        mode,
    })
}

fn parse_pvpve_simulate(args: &[String]) -> Result<CliCommand, String> {
    let mut seed: Option<u64> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--seed" => seed = Some(parse_u64_flag(args, &mut i, "--seed")?),
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'pvpve simulate'")),
        }
        i += 1;
    }
    Ok(CliCommand::PvpveSimulate { seed, mode })
}

fn parse_cards_factory(args: &[String]) -> Result<CliCommand, String> {
    let mut cards_json: Option<String> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--cards" => cards_json = Some(take_value(args, &mut i, "--cards")?),
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'cards factory'")),
        }
        i += 1;
    }
    Ok(CliCommand::CardsFactory { cards_json, mode })
}

fn parse_render_viewport_plan(args: &[String]) -> Result<CliCommand, String> {
    let mut target: Option<String> = None;
    let mut width: Option<u64> = None;
    let mut height: Option<u64> = None;
    let mut heroes: Option<u64> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--target" => target = Some(take_value(args, &mut i, "--target")?),
            "--width" => width = Some(parse_u64_flag(args, &mut i, "--width")?),
            "--height" => height = Some(parse_u64_flag(args, &mut i, "--height")?),
            "--heroes" => heroes = Some(parse_u64_flag(args, &mut i, "--heroes")?),
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'render viewport-plan'")),
        }
        i += 1;
    }
    Ok(CliCommand::RenderViewportPlan {
        target,
        width,
        height,
        heroes,
        mode,
    })
}

fn parse_qa_extended_soak(args: &[String]) -> Result<CliCommand, String> {
    let mut seed: Option<u64> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--seed" => seed = Some(parse_u64_flag(args, &mut i, "--seed")?),
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'qa extended-soak'")),
        }
        i += 1;
    }
    Ok(CliCommand::QaExtendedSoak { seed, mode })
}

fn parse_qa_readiness(args: &[String]) -> Result<CliCommand, String> {
    let mut seed: Option<u64> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--seed" => seed = Some(parse_u64_flag(args, &mut i, "--seed")?),
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'qa readiness'")),
        }
        i += 1;
    }
    Ok(CliCommand::QaReadiness { seed, mode })
}

fn parse_cr_lookup(args: &[String]) -> Result<CliCommand, String> {
    let mut query: Option<String> = None;
    let mut rules_path: Option<PathBuf> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--rules" => rules_path = Some(PathBuf::from(take_value(args, &mut i, "--rules")?)),
            "--json" => mode = CliOutputMode::Json,
            other if other.starts_with('-') => {
                return Err(format!("unknown flag '{other}' for 'cr lookup'"));
            }
            pos => {
                if query.is_some() {
                    return Err(format!("unexpected extra positional argument '{pos}'"));
                }
                query = Some(pos.to_owned());
            }
        }
        i += 1;
    }

    let query = query.ok_or_else(|| "missing required <rule_id> for 'cr lookup'".to_owned())?;
    Ok(CliCommand::CrLookup {
        query,
        rules_path,
        mode,
    })
}

fn parse_engine_step(args: &[String]) -> Result<CliCommand, String> {
    let mut steps = 1u64;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--steps" => steps = parse_u64_flag(args, &mut i, "--steps")?,
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'engine step'")),
        }
        i += 1;
    }
    Ok(CliCommand::EngineStep { steps, mode })
}

fn parse_engine_layers(args: &[String]) -> Result<CliCommand, String> {
    let mut preset = LayerPreset::BloodMoonUrborg;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--preset" => {
                let raw = take_value(args, &mut i, "--preset")?;
                preset = match raw.as_str() {
                    "blood-moon" | "blood_moon" => LayerPreset::BloodMoonUrborg,
                    "humility" | "humility_opalescence" => LayerPreset::HumilityOpalescence,
                    other => {
                        return Err(format!(
                            "invalid preset '{other}' (expected 'blood-moon' or 'humility')"
                        ));
                    }
                };
            }
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'engine layers'")),
        }
        i += 1;
    }
    Ok(CliCommand::EngineLayers { preset, mode })
}

fn parse_engine_subgame(args: &[String]) -> Result<CliCommand, String> {
    let mut depth = 2u64;
    let mut max_depth = 3u64;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--depth" => depth = parse_u64_flag(args, &mut i, "--depth")?,
            "--max-depth" => max_depth = parse_u64_flag(args, &mut i, "--max-depth")?,
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'engine subgame'")),
        }
        i += 1;
    }
    Ok(CliCommand::EngineSubgame {
        depth,
        max_depth,
        mode,
    })
}

fn parse_corpus_run(args: &[String]) -> Result<CliCommand, String> {
    let mut games_per_format = 20u64;
    let mut seed: Option<u64> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--games-per-format" => {
                games_per_format = parse_u64_flag(args, &mut i, "--games-per-format")?;
            }
            "--seed" => seed = Some(parse_u64_flag(args, &mut i, "--seed")?),
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'corpus run'")),
        }
        i += 1;
    }
    Ok(CliCommand::CorpusRun {
        games_per_format,
        seed,
        mode,
    })
}

fn parse_perf_profile(args: &[String]) -> Result<CliCommand, String> {
    let mut baseline_path: Option<PathBuf> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--baseline" => {
                baseline_path = Some(PathBuf::from(take_value(args, &mut i, "--baseline")?));
            }
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'perf profile'")),
        }
        i += 1;
    }
    Ok(CliCommand::PerfProfile {
        baseline_path,
        mode,
    })
}

fn parse_ci_verify(args: &[String]) -> Result<CliCommand, String> {
    let mut rules_path: Option<PathBuf> = None;
    let mut baseline_path: Option<PathBuf> = None;
    let mut games_per_format: Option<u64> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--rules" => rules_path = Some(PathBuf::from(take_value(args, &mut i, "--rules")?)),
            "--baseline" => {
                baseline_path = Some(PathBuf::from(take_value(args, &mut i, "--baseline")?));
            }
            "--games-per-format" => {
                games_per_format = Some(parse_u64_flag(args, &mut i, "--games-per-format")?);
            }
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'ci verify'")),
        }
        i += 1;
    }
    Ok(CliCommand::CiVerify {
        rules_path,
        baseline_path,
        games_per_format,
        mode,
    })
}

fn parse_asset_validate(args: &[String]) -> Result<CliCommand, String> {
    let mut manifest_path: Option<PathBuf> = None;
    let mut profile = "commercial".to_owned();
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--manifest" => {
                manifest_path = Some(PathBuf::from(take_value(args, &mut i, "--manifest")?));
            }
            "--profile" => {
                profile = take_value(args, &mut i, "--profile")?;
                match profile.as_str() {
                    "commercial" | "non-commercial" | "non_commercial" => {}
                    other => {
                        return Err(format!(
                            "invalid profile '{other}' (expected 'commercial' or 'non-commercial')"
                        ));
                    }
                }
            }
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'asset validate'")),
        }
        i += 1;
    }
    let manifest_path =
        manifest_path.ok_or_else(|| "missing required --manifest <path>".to_owned())?;
    Ok(CliCommand::AssetValidate {
        manifest_path,
        profile,
        mode,
    })
}

fn parse_scene_inspect(args: &[String]) -> Result<CliCommand, String> {
    let mut scene_path: Option<PathBuf> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--scene" => scene_path = Some(PathBuf::from(take_value(args, &mut i, "--scene")?)),
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'scene inspect'")),
        }
        i += 1;
    }
    let scene_path = scene_path.ok_or_else(|| "missing required --scene <path>".to_owned())?;
    Ok(CliCommand::SceneInspect { scene_path, mode })
}

fn parse_scene_edit(args: &[String]) -> Result<CliCommand, String> {
    let mut scene_path: Option<PathBuf> = None;
    let mut command_path: Option<PathBuf> = None;
    let mut execution = EditExecutionMode::Apply;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--scene" => scene_path = Some(PathBuf::from(take_value(args, &mut i, "--scene")?)),
            "--command" => {
                command_path = Some(PathBuf::from(take_value(args, &mut i, "--command")?));
            }
            "--dry-run" => execution = EditExecutionMode::DryRun,
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'scene edit'")),
        }
        i += 1;
    }
    let scene_path = scene_path.ok_or_else(|| "missing required --scene <path>".to_owned())?;
    let command_path =
        command_path.ok_or_else(|| "missing required --command <path>".to_owned())?;
    Ok(CliCommand::SceneEdit {
        scene_path,
        command_path,
        execution,
        mode,
    })
}

fn parse_scene_validate_script(args: &[String]) -> Result<CliCommand, String> {
    let mut graph_path: Option<PathBuf> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--graph" => graph_path = Some(PathBuf::from(take_value(args, &mut i, "--graph")?)),
            "--json" => mode = CliOutputMode::Json,
            other => {
                return Err(format!(
                    "unknown flag '{other}' for 'scene validate-script'"
                ));
            }
        }
        i += 1;
    }
    let graph_path = graph_path.ok_or_else(|| "missing required --graph <path>".to_owned())?;
    Ok(CliCommand::SceneValidateScript { graph_path, mode })
}

fn parse_scene_gizmo(args: &[String]) -> Result<CliCommand, String> {
    let mut scene_path: Option<PathBuf> = None;
    let mut node_id: Option<String> = None;
    let mut gizmo_mode: Option<String> = None;
    let mut axis: Option<String> = None;
    let mut delta: Option<String> = None;
    let mut snap_step: Option<String> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--scene" => scene_path = Some(PathBuf::from(take_value(args, &mut i, "--scene")?)),
            "--node" => node_id = Some(take_value(args, &mut i, "--node")?),
            "--mode" => {
                let raw = take_value(args, &mut i, "--mode")?;
                match raw.as_str() {
                    "translate" | "rotate" | "scale" => gizmo_mode = Some(raw),
                    other => {
                        return Err(format!(
                            "invalid mode '{other}' (expected 'translate', 'rotate', or 'scale')"
                        ));
                    }
                }
            }
            "--axis" => {
                let raw = take_value(args, &mut i, "--axis")?;
                match raw.as_str() {
                    "x" | "y" | "z" | "xy" | "xz" | "yz" | "uniform" => axis = Some(raw),
                    other => {
                        return Err(format!(
                            "invalid axis '{other}' (expected 'x', 'y', 'z', 'xy', 'xz', 'yz', or 'uniform')"
                        ));
                    }
                }
            }
            "--delta" => delta = Some(parse_f64_flag_str(args, &mut i, "--delta")?),
            "--snap-step" => {
                let raw = parse_f64_flag_str(args, &mut i, "--snap-step")?;
                if raw.parse::<f64>().is_ok_and(|v| v < 0.0) {
                    return Err(format!("'--snap-step' must be non-negative ('{raw}')"));
                }
                snap_step = Some(raw);
            }
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'scene gizmo'")),
        }
        i += 1;
    }

    let scene_path = scene_path.ok_or_else(|| "missing required --scene <path>".to_owned())?;
    let node_id = node_id.ok_or_else(|| "missing required --node <id>".to_owned())?;
    let gizmo_mode = gizmo_mode.ok_or_else(|| "missing required --mode <mode>".to_owned())?;
    let axis = axis.ok_or_else(|| "missing required --axis <axis>".to_owned())?;
    let delta = delta.ok_or_else(|| "missing required --delta <f>".to_owned())?;

    Ok(CliCommand::SceneGizmo {
        scene_path,
        node_id,
        gizmo_mode,
        axis,
        delta,
        snap_step,
        mode,
    })
}

fn parse_render_check(args: &[String]) -> Result<CliCommand, String> {
    let mut profile = "desktop-120".to_owned();
    let mut mode = CliOutputMode::Human;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--profile" => {
                profile = take_value(args, &mut i, "--profile")?;
                match profile.as_str() {
                    "desktop-120" | "desktop-60" | "handheld" | "mobile" => {}
                    other => {
                        return Err(format!(
                            "invalid profile '{other}' (expected 'desktop-120', 'desktop-60', 'handheld', or 'mobile')"
                        ));
                    }
                }
            }
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'render check'")),
        }
        i += 1;
    }

    Ok(CliCommand::RenderCheck { profile, mode })
}

fn parse_rig_retarget(args: &[String]) -> Result<CliCommand, String> {
    let mut source_scale: Option<String> = None;
    let mut target_scale: Option<String> = None;
    let mut gesture: Option<String> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--source-scale" => {
                source_scale = Some(parse_f64_flag_str(args, &mut i, "--source-scale")?);
            }
            "--target-scale" => {
                target_scale = Some(parse_f64_flag_str(args, &mut i, "--target-scale")?);
            }
            "--gesture" => gesture = Some(take_value(args, &mut i, "--gesture")?),
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'rig retarget'")),
        }
        i += 1;
    }

    Ok(CliCommand::RigRetarget {
        source_scale,
        target_scale,
        gesture,
        mode,
    })
}

fn parse_cards_inspect(args: &[String]) -> Result<CliCommand, String> {
    let mut set = "penacony".to_owned();
    let mut draft_sim = false;
    let mut seed: Option<u64> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--set" => {
                set = take_value(args, &mut i, "--set")?;
                match set.as_str() {
                    "penacony" | "penacony-set2" | "xianzhou" | "amphoreus" | "hss"
                    | "jarilo-vi" | "all" => {}
                    other => {
                        return Err(format!(
                            "invalid set '{other}' (expected 'penacony', 'penacony-set2', 'xianzhou', 'amphoreus', 'hss', 'jarilo-vi', or 'all')"
                        ));
                    }
                }
            }
            "--draft-sim" => draft_sim = true,
            "--seed" => seed = Some(parse_u64_flag(args, &mut i, "--seed")?),
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'cards inspect'")),
        }
        i += 1;
    }
    Ok(CliCommand::CardsInspect {
        set,
        draft_sim,
        seed,
        mode,
    })
}

fn parse_cards_generate(args: &[String]) -> Result<CliCommand, String> {
    let mut set = "penacony".to_owned();
    let mut out_dir: Option<PathBuf> = None;
    let mut scope = "mythics".to_owned();
    let mut profile = "non-commercial".to_owned();
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--set" => {
                set = take_value(args, &mut i, "--set")?;
                match set.as_str() {
                    "penacony" | "hss" | "jarilo-vi" => {}
                    other => {
                        return Err(format!(
                            "invalid set '{other}' (expected 'penacony', 'hss', or 'jarilo-vi')"
                        ));
                    }
                }
            }
            "--out" => out_dir = Some(PathBuf::from(take_value(args, &mut i, "--out")?)),
            "--scope" => {
                scope = take_value(args, &mut i, "--scope")?;
                match scope.as_str() {
                    "mythics" | "full" => {}
                    other => {
                        return Err(format!(
                            "invalid scope '{other}' (expected 'mythics' or 'full')"
                        ));
                    }
                }
            }
            "--profile" => {
                profile = take_value(args, &mut i, "--profile")?;
                match profile.as_str() {
                    "non-commercial" | "non_commercial" | "commercial" => {}
                    other => {
                        return Err(format!(
                            "invalid profile '{other}' (expected 'non-commercial' or 'commercial')"
                        ));
                    }
                }
            }
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'cards generate'")),
        }
        i += 1;
    }
    let out_dir = out_dir.ok_or_else(|| "missing required --out <dir>".to_owned())?;
    Ok(CliCommand::CardsGenerate {
        set,
        out_dir,
        scope,
        profile,
        mode,
    })
}

fn validate_format_flag(raw: &str) -> Result<(), String> {
    match raw {
        "auto" | "mtgjson-set" | "mtgjson-atomic" | "scryfall" | "hsr-custom" => Ok(()),
        other => Err(format!(
            "invalid format '{other}' (expected 'auto', 'mtgjson-set', 'mtgjson-atomic', 'scryfall', or 'hsr-custom')"
        )),
    }
}

fn parse_import_set(args: &[String]) -> Result<CliCommand, String> {
    let mut input_path: Option<PathBuf> = None;
    let mut format = "auto".to_owned();
    let mut out_worklist: Option<PathBuf> = None;
    let mut out_rust: Option<PathBuf> = None;
    let mut lanes = 4u64;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--input" => input_path = Some(PathBuf::from(take_value(args, &mut i, "--input")?)),
            "--format" => {
                format = take_value(args, &mut i, "--format")?;
                validate_format_flag(&format)?;
            }
            "--out-worklist" => {
                out_worklist = Some(PathBuf::from(take_value(args, &mut i, "--out-worklist")?));
            }
            "--out-rust" => {
                out_rust = Some(PathBuf::from(take_value(args, &mut i, "--out-rust")?));
            }
            "--lanes" => lanes = parse_u64_flag(args, &mut i, "--lanes")?,
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'import set'")),
        }
        i += 1;
    }

    let input_path = input_path.ok_or_else(|| "missing required --input <path>".to_owned())?;
    Ok(CliCommand::ImportSet {
        input_path,
        format,
        out_worklist,
        out_rust,
        lanes,
        mode,
    })
}

fn parse_import_worklist(args: &[String]) -> Result<CliCommand, String> {
    let mut input_path: Option<PathBuf> = None;
    let mut format = "auto".to_owned();
    let mut lanes = 4u64;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--input" => input_path = Some(PathBuf::from(take_value(args, &mut i, "--input")?)),
            "--format" => {
                format = take_value(args, &mut i, "--format")?;
                validate_format_flag(&format)?;
            }
            "--lanes" => lanes = parse_u64_flag(args, &mut i, "--lanes")?,
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'import worklist'")),
        }
        i += 1;
    }

    let input_path = input_path.ok_or_else(|| "missing required --input <path>".to_owned())?;
    Ok(CliCommand::ImportWorklist {
        input_path,
        format,
        lanes,
        mode,
    })
}

fn parse_assets_audit_lfs(args: &[String]) -> Result<CliCommand, String> {
    let mut dir: Option<PathBuf> = None;
    let mut gitattributes_path: Option<PathBuf> = None;
    let mut virtual_prefix: Option<String> = None;
    let mut max_non_lfs_bytes = crate::tools::DEFAULT_MAX_NON_LFS_BYTES;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--dir" => dir = Some(PathBuf::from(take_value(args, &mut i, "--dir")?)),
            "--gitattributes" => {
                gitattributes_path =
                    Some(PathBuf::from(take_value(args, &mut i, "--gitattributes")?));
            }
            "--virtual-prefix" => {
                virtual_prefix = Some(take_value(args, &mut i, "--virtual-prefix")?);
            }
            "--max-non-lfs-bytes" => {
                max_non_lfs_bytes = parse_u64_flag(args, &mut i, "--max-non-lfs-bytes")?;
            }
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'assets audit-lfs'")),
        }
        i += 1;
    }

    let dir = dir.ok_or_else(|| "missing required --dir <path>".to_owned())?;
    Ok(CliCommand::AssetsAuditLfs {
        dir,
        gitattributes_path,
        virtual_prefix,
        max_non_lfs_bytes,
        mode,
    })
}

fn parse_diff_render(args: &[String]) -> Result<CliCommand, String> {
    let mut resolution: Option<u64> = None;
    let mut out_heatmaps: Option<PathBuf> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--resolution" => resolution = Some(parse_u64_flag(args, &mut i, "--resolution")?),
            "--out-heatmaps" => {
                out_heatmaps = Some(PathBuf::from(take_value(args, &mut i, "--out-heatmaps")?));
            }
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'diff render'")),
        }
        i += 1;
    }

    Ok(CliCommand::DiffRender {
        resolution,
        out_heatmaps,
        mode,
    })
}

fn parse_diff_gameplay(args: &[String]) -> Result<CliCommand, String> {
    let mut fuzz_seeds: Option<u64> = None;
    let mut steps: Option<u64> = None;
    let mut seed: Option<u64> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--fuzz-seeds" => fuzz_seeds = Some(parse_u64_flag(args, &mut i, "--fuzz-seeds")?),
            "--steps" => steps = Some(parse_u64_flag(args, &mut i, "--steps")?),
            "--seed" => seed = Some(parse_u64_flag(args, &mut i, "--seed")?),
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'diff gameplay'")),
        }
        i += 1;
    }

    Ok(CliCommand::DiffGameplay {
        fuzz_seeds,
        steps,
        seed,
        mode,
    })
}

fn parse_diff_compare_frames(args: &[String]) -> Result<CliCommand, String> {
    let mut scene: Option<String> = None;
    let mut render_mode = "tier3".to_owned();
    let mut resolution: Option<u64> = None;
    let mut perturbation: Option<String> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--scene" => {
                let raw = take_value(args, &mut i, "--scene")?;
                match raw.as_str() {
                    "card" | "hosiery" | "fishnet" | "boss" => scene = Some(raw),
                    other => {
                        return Err(format!(
                            "invalid scene '{other}' (expected 'card', 'hosiery', 'fishnet', or 'boss')"
                        ));
                    }
                }
            }
            "--mode" => {
                let raw = take_value(args, &mut i, "--mode")?;
                match raw.as_str() {
                    "tier1" | "tier3" | "tier4" => render_mode = raw,
                    other => {
                        return Err(format!(
                            "invalid mode '{other}' (expected 'tier1', 'tier3', or 'tier4')"
                        ));
                    }
                }
            }
            "--resolution" => resolution = Some(parse_u64_flag(args, &mut i, "--resolution")?),
            "--perturbation" => {
                let raw = parse_f64_flag_str(args, &mut i, "--perturbation")?;
                if raw.parse::<f64>().is_ok_and(|v| v < 0.0) {
                    return Err(format!("'--perturbation' must be non-negative ('{raw}')"));
                }
                perturbation = Some(raw);
            }
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'diff compare-frames'")),
        }
        i += 1;
    }

    let scene = scene.ok_or_else(|| "missing required --scene <scene>".to_owned())?;
    Ok(CliCommand::DiffCompareFrames {
        scene,
        render_mode,
        resolution,
        perturbation,
        mode,
    })
}

fn parse_campaign_inspect(args: &[String]) -> Result<CliCommand, String> {
    let mut world = "all".to_owned();
    let mut mode = CliOutputMode::Human;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--world" => {
                world = take_value(args, &mut i, "--world")?;
                match world.as_str() {
                    "herta-space-station"
                    | "jarilo-vi"
                    | "xianzhou-luofu"
                    | "penacony"
                    | "amphoreus"
                    | "planarcadia"
                    | "all" => {}
                    other => {
                        return Err(format!(
                            "invalid world '{other}' (expected 'herta-space-station', 'jarilo-vi', 'xianzhou-luofu', 'penacony', 'amphoreus', 'planarcadia', or 'all')"
                        ));
                    }
                }
            }
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'campaign inspect'")),
        }
        i += 1;
    }

    Ok(CliCommand::CampaignInspect { world, mode })
}

fn parse_assets_bake(args: &[String]) -> Result<CliCommand, String> {
    let mut set = "penacony-set2".to_owned();
    let mut out_dir: Option<PathBuf> = None;
    let mut scope = "sample".to_owned();
    let mut profile = "non-commercial".to_owned();
    let mut mode = CliOutputMode::Human;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--set" => {
                set = take_value(args, &mut i, "--set")?;
                match set.as_str() {
                    "penacony" | "penacony-set2" | "xianzhou" | "amphoreus" => {}
                    other => {
                        return Err(format!(
                            "invalid set '{other}' (expected 'penacony', 'penacony-set2', 'xianzhou', or 'amphoreus')"
                        ));
                    }
                }
            }
            "--out" => out_dir = Some(PathBuf::from(take_value(args, &mut i, "--out")?)),
            "--scope" => {
                scope = take_value(args, &mut i, "--scope")?;
                match scope.as_str() {
                    "sample" | "mythics" | "full" => {}
                    other => {
                        return Err(format!(
                            "invalid scope '{other}' (expected 'sample', 'mythics', or 'full')"
                        ));
                    }
                }
            }
            "--profile" => {
                profile = take_value(args, &mut i, "--profile")?;
                match profile.as_str() {
                    "non-commercial" | "non_commercial" | "commercial" => {}
                    other => {
                        return Err(format!(
                            "invalid profile '{other}' (expected 'non-commercial' or 'commercial')"
                        ));
                    }
                }
            }
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'assets bake'")),
        }
        i += 1;
    }

    let out_dir = out_dir.ok_or_else(|| "missing required --out <dir>".to_owned())?;
    Ok(CliCommand::AssetsBake {
        set,
        out_dir,
        scope,
        profile,
        mode,
    })
}

fn parse_import_bulk_benchmark(args: &[String]) -> Result<CliCommand, String> {
    let mut lanes: Option<u64> = None;
    let mut batch_size: Option<u64> = None;
    let mut scale: Option<u64> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--lanes" => lanes = Some(parse_u64_flag(args, &mut i, "--lanes")?),
            "--batch-size" => batch_size = Some(parse_u64_flag(args, &mut i, "--batch-size")?),
            "--scale" => scale = Some(parse_u64_flag(args, &mut i, "--scale")?),
            "--json" => mode = CliOutputMode::Json,
            other => {
                return Err(format!(
                    "unknown flag '{other}' for 'import bulk-benchmark'"
                ));
            }
        }
        i += 1;
    }

    Ok(CliCommand::ImportBulkBenchmark {
        lanes,
        batch_size,
        scale,
        mode,
    })
}

fn parse_assets_lfs_plan(args: &[String]) -> Result<CliCommand, String> {
    let mut source_dir: Option<PathBuf> = None;
    let mut set_slug: Option<String> = None;
    let mut stage_dir: Option<PathBuf> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--source" => source_dir = Some(PathBuf::from(take_value(args, &mut i, "--source")?)),
            "--set" => set_slug = Some(take_value(args, &mut i, "--set")?),
            "--stage-dir" => {
                stage_dir = Some(PathBuf::from(take_value(args, &mut i, "--stage-dir")?));
            }
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'assets lfs-plan'")),
        }
        i += 1;
    }

    let source_dir = source_dir.ok_or_else(|| "missing required --source <dir>".to_owned())?;
    let set_slug = set_slug.ok_or_else(|| "missing required --set <slug>".to_owned())?;
    Ok(CliCommand::AssetsLfsPlan {
        source_dir,
        set_slug,
        stage_dir,
        mode,
    })
}

fn parse_diff_gpu_golden(args: &[String]) -> Result<CliCommand, String> {
    let mut out_dir: Option<PathBuf> = None;
    let mut resolution: Option<u64> = None;
    let mut perturbation: Option<String> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--out" => out_dir = Some(PathBuf::from(take_value(args, &mut i, "--out")?)),
            "--resolution" => resolution = Some(parse_u64_flag(args, &mut i, "--resolution")?),
            "--perturbation" => {
                let raw = parse_f64_flag_str(args, &mut i, "--perturbation")?;
                if raw.parse::<f64>().is_ok_and(|v| v < 0.0) {
                    return Err(format!("'--perturbation' must be non-negative ('{raw}')"));
                }
                perturbation = Some(raw);
            }
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'diff gpu-golden'")),
        }
        i += 1;
    }

    let out_dir = out_dir.ok_or_else(|| "missing required --out <dir>".to_owned())?;
    Ok(CliCommand::DiffGpuGolden {
        out_dir,
        resolution,
        perturbation,
        mode,
    })
}

fn parse_tournament_scenarios(args: &[String]) -> Result<CliCommand, String> {
    let mut category = "all".to_owned();
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--category" => {
                let raw = take_value(args, &mut i, "--category")?;
                match raw.as_str() {
                    "all" | "stack" | "layers" | "replacement" | "loops" | "commander"
                    | "multiplayer" => category = raw,
                    other => {
                        return Err(format!(
                            "invalid category '{other}' (expected 'all', 'stack', 'layers', 'replacement', 'loops', 'commander', or 'multiplayer')"
                        ));
                    }
                }
            }
            "--json" => mode = CliOutputMode::Json,
            other => {
                return Err(format!("unknown flag '{other}' for 'tournament scenarios'"));
            }
        }
        i += 1;
    }
    Ok(CliCommand::TournamentScenarios { category, mode })
}

fn parse_tournament_corpus(args: &[String]) -> Result<CliCommand, String> {
    let mut games_per_format: Option<u64> = None;
    let mut seed: Option<u64> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--games-per-format" => {
                games_per_format = Some(parse_u64_flag(args, &mut i, "--games-per-format")?);
            }
            "--seed" => seed = Some(parse_u64_flag(args, &mut i, "--seed")?),
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'tournament corpus'")),
        }
        i += 1;
    }
    Ok(CliCommand::TournamentCorpus {
        games_per_format,
        seed,
        mode,
    })
}

fn parse_tournament_threats(args: &[String]) -> Result<CliCommand, String> {
    let mut seats: Option<u64> = None;
    let mut seed: Option<u64> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--seats" => seats = Some(parse_u64_flag(args, &mut i, "--seats")?),
            "--seed" => seed = Some(parse_u64_flag(args, &mut i, "--seed")?),
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'tournament threats'")),
        }
        i += 1;
    }
    Ok(CliCommand::TournamentThreats { seats, seed, mode })
}

fn parse_tournament_swiss(args: &[String]) -> Result<CliCommand, String> {
    let mut players: Option<u64> = None;
    let mut rounds: Option<u64> = None;
    let mut format = "cedh".to_owned();
    let mut seed: Option<u64> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--players" => players = Some(parse_u64_flag(args, &mut i, "--players")?),
            "--rounds" => rounds = Some(parse_u64_flag(args, &mut i, "--rounds")?),
            "--format" => {
                let raw = take_value(args, &mut i, "--format")?;
                match raw.as_str() {
                    "cedh" | "commander" | "duel" | "bo3" => format = raw,
                    other => {
                        return Err(format!(
                            "invalid format '{other}' (expected 'cedh', 'commander', 'duel', or 'bo3')"
                        ));
                    }
                }
            }
            "--seed" => seed = Some(parse_u64_flag(args, &mut i, "--seed")?),
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'tournament swiss'")),
        }
        i += 1;
    }
    Ok(CliCommand::TournamentSwiss {
        players,
        rounds,
        format,
        seed,
        mode,
    })
}

fn parse_deck_parse_mulligan(args: &[String]) -> Result<CliCommand, String> {
    let mut format = "standard".to_owned();
    let mut seed: Option<u64> = None;
    let mut mulligans: Option<u64> = None;
    let mut free_first = false;
    let mut file: Option<PathBuf> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--format" => format = take_value(args, &mut i, "--format")?,
            "--seed" => seed = Some(parse_u64_flag(args, &mut i, "--seed")?),
            "--mulligans" => mulligans = Some(parse_u64_flag(args, &mut i, "--mulligans")?),
            "--free-first" => free_first = true,
            "--file" => file = Some(PathBuf::from(take_value(args, &mut i, "--file")?)),
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'deck parse-mulligan'")),
        }
        i += 1;
    }
    Ok(CliCommand::DeckParseMulligan {
        format,
        seed,
        mulligans,
        free_first,
        file,
        mode,
    })
}

fn parse_arena_layout(args: &[String]) -> Result<CliCommand, String> {
    let mut viewport_mode = "4p-commander".to_owned();
    let mut clarity_mode = "cinematic_3d".to_owned();
    let mut stress = true;
    let mut tokens: Option<u64> = None;
    let mut triggers: Option<u64> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--mode" => viewport_mode = take_value(args, &mut i, "--mode")?,
            "--clarity" => clarity_mode = take_value(args, &mut i, "--clarity")?,
            "--stress" => stress = true,
            "--no-stress" => stress = false,
            "--tokens" => tokens = Some(parse_u64_flag(args, &mut i, "--tokens")?),
            "--triggers" => triggers = Some(parse_u64_flag(args, &mut i, "--triggers")?),
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'arena layout'")),
        }
        i += 1;
    }
    Ok(CliCommand::ArenaLayout {
        viewport_mode,
        clarity_mode,
        stress,
        tokens,
        triggers,
        mode,
    })
}

fn parse_match_step(args: &[String]) -> Result<CliCommand, String> {
    let mut format = "bo3-1v1".to_owned();
    let mut seed: Option<u64> = None;
    let mut clarity_mode = "tactical_flat_overlay".to_owned();
    let mut split: Option<u64> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--format" => format = take_value(args, &mut i, "--format")?,
            "--seed" => seed = Some(parse_u64_flag(args, &mut i, "--seed")?),
            "--clarity" => clarity_mode = take_value(args, &mut i, "--clarity")?,
            "--split" => split = Some(parse_u64_flag(args, &mut i, "--split")?),
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'match step'")),
        }
        i += 1;
    }
    Ok(CliCommand::MatchStep {
        format,
        seed,
        clarity_mode,
        split,
        mode,
    })
}

fn parse_bevy_3d_step(args: &[String]) -> Result<CliCommand, String> {
    let mut tokens: Option<u64> = None;
    let mut max_hero: Option<u64> = None;
    let mut max_total: Option<u64> = None;
    let mut mode = CliOutputMode::Human;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--tokens" => tokens = Some(parse_u64_flag(args, &mut i, "--tokens")?),
            "--max-hero" => max_hero = Some(parse_u64_flag(args, &mut i, "--max-hero")?),
            "--max-total" => max_total = Some(parse_u64_flag(args, &mut i, "--max-total")?),
            "--json" => mode = CliOutputMode::Json,
            other => return Err(format!("unknown flag '{other}' for 'bevy-3d step'")),
        }
        i += 1;
    }
    Ok(CliCommand::Bevy3dStep {
        tokens,
        max_hero,
        max_total,
        mode,
    })
}

fn render_output(value: &Value, mode: CliOutputMode, label: &str) -> String {
    match mode {
        CliOutputMode::Json => {
            serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".to_owned())
        }
        CliOutputMode::Human => {
            let pretty = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".to_owned());
            format!("[{label}]\n{pretty}")
        }
    }
}

fn check_passed_exit(value: &Value, keys: &[&str]) -> i32 {
    for key in keys {
        if let Some(flag) = value.get(*key).and_then(Value::as_bool) {
            return if flag { 0 } else { 1 };
        }
    }
    0
}

/// Parses and executes a CLI invocation, returning a deterministic exit code and output string.
#[must_use]
pub fn run_cli(args: &[String]) -> CliRunResult {
    let cmd = match parse_args(args) {
        Ok(c) => c,
        Err(msg) => {
            return CliRunResult {
                exit_code: 2,
                output: format!("usage error: {msg}"),
            };
        }
    };

    match cmd {
        CliCommand::Help => CliRunResult {
            exit_code: 0,
            output: HELP_TEXT.to_owned(),
        },
        CliCommand::McpListTools { mode } => {
            let defs = list_tool_definitions();
            let val = json!({
                "count": defs.len(),
                "tools": defs,
            });
            CliRunResult {
                exit_code: 0,
                output: render_output(&val, mode, "mcp list-tools"),
            }
        }
        CliCommand::CrLookup {
            query,
            rules_path,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            let _ = payload.insert("query".to_owned(), json!(query));
            if let Some(p) = rules_path {
                let _ = payload.insert("rules_path".to_owned(), json!(p.display().to_string()));
            }
            exec_tool("lookup_cr_rule", Value::Object(payload), mode, &[])
        }
        CliCommand::EngineInspect { mode } => exec_tool("inspect_game_state", json!({}), mode, &[]),
        CliCommand::EngineStep { steps, mode } => {
            exec_tool("step_simulation", json!({ "steps": steps }), mode, &[])
        }
        CliCommand::EngineLayers { preset, mode } => exec_tool(
            "explain_layers",
            json!({ "preset": preset.as_tool_str() }),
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
        } => {
            let mut payload = serde_json::Map::new();
            let _ = payload.insert("games_per_format".to_owned(), json!(games_per_format));
            if let Some(s) = seed {
                let _ = payload.insert("seed".to_owned(), json!(s));
            }
            exec_tool(
                "run_corpus_suite",
                Value::Object(payload),
                mode,
                &["all_passed"],
            )
        }
        CliCommand::PerfProfile {
            baseline_path,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            if let Some(p) = baseline_path {
                let _ = payload.insert("baseline_path".to_owned(), json!(p.display().to_string()));
            }
            exec_tool(
                "profile_engine_perf",
                Value::Object(payload),
                mode,
                &["within_budget"],
            )
        }
        CliCommand::CiVerify {
            rules_path,
            baseline_path,
            games_per_format,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            if let Some(p) = rules_path {
                let _ = payload.insert("rules_path".to_owned(), json!(p.display().to_string()));
            }
            if let Some(p) = baseline_path {
                let _ = payload.insert("baseline_path".to_owned(), json!(p.display().to_string()));
            }
            if let Some(g) = games_per_format {
                let _ = payload.insert("games_per_format".to_owned(), json!(g));
            }
            exec_tool("verify_ci_gate", Value::Object(payload), mode, &["passed"])
        }
        CliCommand::AssetValidate {
            manifest_path,
            profile,
            mode,
        } => match fs::read_to_string(&manifest_path) {
            Ok(raw) => exec_tool(
                "validate_asset_manifest",
                json!({ "manifest_json": raw, "distribution_profile": profile }),
                mode,
                &["passed"],
            ),
            Err(err) => CliRunResult {
                exit_code: 2,
                output: format!(
                    "usage error: failed to read manifest '{}': {err}",
                    manifest_path.display()
                ),
            },
        },
        CliCommand::SceneInspect { scene_path, mode } => match fs::read_to_string(&scene_path) {
            Ok(raw) => exec_tool(
                "inspect_scene",
                json!({ "scene_json": raw }),
                mode,
                &["valid"],
            ),
            Err(err) => CliRunResult {
                exit_code: 2,
                output: format!(
                    "usage error: failed to read scene '{}': {err}",
                    scene_path.display()
                ),
            },
        },
        CliCommand::SceneEdit {
            scene_path,
            command_path,
            execution,
            mode,
        } => {
            let scene_raw = match fs::read_to_string(&scene_path) {
                Ok(s) => s,
                Err(err) => {
                    return CliRunResult {
                        exit_code: 2,
                        output: format!(
                            "usage error: failed to read scene '{}': {err}",
                            scene_path.display()
                        ),
                    };
                }
            };
            let cmd_raw = match fs::read_to_string(&command_path) {
                Ok(s) => s,
                Err(err) => {
                    return CliRunResult {
                        exit_code: 2,
                        output: format!(
                            "usage error: failed to read command '{}': {err}",
                            command_path.display()
                        ),
                    };
                }
            };
            exec_tool(
                "apply_scene_edit",
                json!({
                    "scene_json": scene_raw,
                    "command_json": cmd_raw,
                    "dry_run": execution == EditExecutionMode::DryRun,
                }),
                mode,
                &[],
            )
        }
        CliCommand::SceneValidateScript { graph_path, mode } => {
            match fs::read_to_string(&graph_path) {
                Ok(raw) => exec_tool(
                    "validate_script_graph",
                    json!({ "script_graph_json": raw }),
                    mode,
                    &["valid"],
                ),
                Err(err) => CliRunResult {
                    exit_code: 2,
                    output: format!(
                        "usage error: failed to read script graph '{}': {err}",
                        graph_path.display()
                    ),
                },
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
            let delta_num = match delta.parse::<f64>() {
                Ok(v) if v.is_finite() => v,
                _ => {
                    return CliRunResult {
                        exit_code: 2,
                        output: format!("usage error: invalid finite number for --delta '{delta}'"),
                    };
                }
            };
            let mut payload = serde_json::Map::new();
            let _ = payload.insert(
                "scene_path".to_owned(),
                json!(scene_path.display().to_string()),
            );
            let _ = payload.insert("node_id".to_owned(), json!(node_id));
            let _ = payload.insert("mode".to_owned(), json!(gizmo_mode));
            let _ = payload.insert("axis".to_owned(), json!(axis));
            let _ = payload.insert("delta".to_owned(), json!(delta_num));
            if let Some(step_raw) = snap_step {
                let step_num = match step_raw.parse::<f64>() {
                    Ok(v) if v.is_finite() && v >= 0.0 => v,
                    _ => {
                        return CliRunResult {
                            exit_code: 2,
                            output: format!(
                                "usage error: invalid non-negative number for --snap-step '{step_raw}'"
                            ),
                        };
                    }
                };
                let _ = payload.insert("snap_step".to_owned(), json!(step_num));
            }
            exec_tool("apply_gizmo_edit", Value::Object(payload), mode, &[])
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
            let mut payload = serde_json::Map::new();
            if let Some(raw) = source_scale {
                let val = match raw.parse::<f64>() {
                    Ok(v) if v.is_finite() => v,
                    _ => {
                        return CliRunResult {
                            exit_code: 2,
                            output: format!(
                                "usage error: invalid finite number for --source-scale '{raw}'"
                            ),
                        };
                    }
                };
                let _ = payload.insert("source_scale".to_owned(), json!(val));
            }
            if let Some(raw) = target_scale {
                let val = match raw.parse::<f64>() {
                    Ok(v) if v.is_finite() => v,
                    _ => {
                        return CliRunResult {
                            exit_code: 2,
                            output: format!(
                                "usage error: invalid finite number for --target-scale '{raw}'"
                            ),
                        };
                    }
                };
                let _ = payload.insert("target_scale".to_owned(), json!(val));
            }
            if let Some(g) = gesture {
                let _ = payload.insert("gesture".to_owned(), json!(g));
            }
            exec_tool(
                "retarget_humanoid_clip",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::CardsInspect {
            set,
            draft_sim,
            seed,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            let _ = payload.insert("set".to_owned(), json!(set));
            let _ = payload.insert("draft_sim".to_owned(), json!(draft_sim));
            if let Some(s) = seed {
                let _ = payload.insert("seed".to_owned(), json!(s));
            }
            exec_tool("inspect_hsr_set", Value::Object(payload), mode, &[])
        }
        CliCommand::CardsGenerate {
            set,
            out_dir,
            scope,
            profile,
            mode,
        } => exec_tool(
            "generate_card_assets",
            json!({
                "set": set,
                "out_dir": out_dir.display().to_string(),
                "scope": scope,
                "profile": profile,
            }),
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
        } => {
            let mut payload = serde_json::Map::new();
            let _ = payload.insert(
                "input_path".to_owned(),
                json!(input_path.display().to_string()),
            );
            let _ = payload.insert("format".to_owned(), json!(format));
            let _ = payload.insert("lane_count".to_owned(), json!(lanes));
            if let Some(p) = out_worklist {
                let _ = payload.insert("out_worklist".to_owned(), json!(p.display().to_string()));
            }
            if let Some(p) = out_rust {
                let _ = payload.insert("out_rust".to_owned(), json!(p.display().to_string()));
            }
            exec_tool("import_mtg_set", Value::Object(payload), mode, &[])
        }
        CliCommand::ImportWorklist {
            input_path,
            format,
            lanes,
            mode,
        } => exec_tool(
            "plan_swarm_rule_worklist",
            json!({
                "input_path": input_path.display().to_string(),
                "format": format,
                "lanes": lanes,
            }),
            mode,
            &[],
        ),
        CliCommand::AssetsAuditLfs {
            dir,
            gitattributes_path,
            virtual_prefix,
            max_non_lfs_bytes,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            let _ = payload.insert("dir".to_owned(), json!(dir.display().to_string()));
            let _ = payload.insert("max_non_lfs_bytes".to_owned(), json!(max_non_lfs_bytes));
            if let Some(p) = gitattributes_path {
                let _ = payload.insert(
                    "gitattributes_path".to_owned(),
                    json!(p.display().to_string()),
                );
            }
            if let Some(prefix) = virtual_prefix {
                let _ = payload.insert("virtual_prefix".to_owned(), json!(prefix));
            }
            exec_tool(
                "audit_lfs_assets",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::DiffRender {
            resolution,
            out_heatmaps,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            if let Some(res) = resolution {
                let _ = payload.insert("resolution".to_owned(), json!(res));
            }
            if let Some(dir) = out_heatmaps {
                let _ = payload.insert(
                    "heatmap_out_dir".to_owned(),
                    json!(dir.display().to_string()),
                );
            }
            exec_tool(
                "run_render_diff_suite",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::DiffGameplay {
            fuzz_seeds,
            steps,
            seed,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            if let Some(n) = fuzz_seeds {
                let _ = payload.insert("seed_count".to_owned(), json!(n));
            }
            if let Some(s) = steps {
                let _ = payload.insert("steps_per_seed".to_owned(), json!(s));
            }
            if let Some(b) = seed {
                let _ = payload.insert("base_seed".to_owned(), json!(b));
            }
            exec_tool(
                "run_gameplay_diff_suite",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::DiffGui { mode } => {
            exec_tool("run_gui_diff_suite", json!({}), mode, &["passed"])
        }
        CliCommand::DiffCompareFrames {
            scene,
            render_mode,
            resolution,
            perturbation,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            let _ = payload.insert("scene".to_owned(), json!(scene));
            let _ = payload.insert("mode".to_owned(), json!(render_mode));
            if let Some(res) = resolution {
                let _ = payload.insert("resolution".to_owned(), json!(res));
            }
            if let Some(p_raw) = perturbation {
                let p_num = match p_raw.parse::<f64>() {
                    Ok(v) if v.is_finite() && v >= 0.0 => v,
                    _ => {
                        return CliRunResult {
                            exit_code: 2,
                            output: format!(
                                "usage error: invalid non-negative number for --perturbation '{p_raw}'"
                            ),
                        };
                    }
                };
                let _ = payload.insert("perturbation".to_owned(), json!(p_num));
            }
            exec_tool(
                "compare_render_frames",
                Value::Object(payload),
                mode,
                &["passed"],
            )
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
            json!({
                "set": set,
                "out_dir": out_dir.display().to_string(),
                "scope": scope,
                "profile": profile,
            }),
            mode,
            &["passed"],
        ),
        CliCommand::ImportBulkBenchmark {
            lanes,
            batch_size,
            scale,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            if let Some(n) = lanes {
                let _ = payload.insert("lanes".to_owned(), json!(n));
            }
            if let Some(b) = batch_size {
                let _ = payload.insert("batch_size".to_owned(), json!(b));
            }
            if let Some(s) = scale {
                let _ = payload.insert("scale".to_owned(), json!(s));
            }
            exec_tool(
                "run_bulk_mtg_campaign",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::AssetsLfsPlan {
            source_dir,
            set_slug,
            stage_dir,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            let _ = payload.insert(
                "source_dir".to_owned(),
                json!(source_dir.display().to_string()),
            );
            let _ = payload.insert("set_slug".to_owned(), json!(set_slug));
            if let Some(sd) = stage_dir {
                let _ = payload.insert("stage_dir".to_owned(), json!(sd.display().to_string()));
            }
            exec_tool(
                "plan_lfs_publish",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::DiffGpuGolden {
            out_dir,
            resolution,
            perturbation,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            let _ = payload.insert("out_dir".to_owned(), json!(out_dir.display().to_string()));
            if let Some(res) = resolution {
                let _ = payload.insert("resolution".to_owned(), json!(res));
            }
            if let Some(p_raw) = perturbation {
                let p_num = match p_raw.parse::<f64>() {
                    Ok(v) if v.is_finite() && v >= 0.0 => v,
                    _ => {
                        return CliRunResult {
                            exit_code: 2,
                            output: format!(
                                "usage error: invalid non-negative number for --perturbation '{p_raw}'"
                            ),
                        };
                    }
                };
                let _ = payload.insert("perturbation".to_owned(), json!(p_num));
            }
            exec_tool(
                "ratchet_gpu_goldens",
                Value::Object(payload),
                mode,
                &["passed"],
            )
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
        } => {
            let mut payload = serde_json::Map::new();
            if let Some(g) = games_per_format {
                let _ = payload.insert("games_per_format".to_owned(), json!(g));
            }
            if let Some(s) = seed {
                let _ = payload.insert("seed".to_owned(), json!(s));
            }
            exec_tool(
                "run_multiplayer_corpus",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::TournamentThreats { seats, seed, mode } => {
            let mut payload = serde_json::Map::new();
            if let Some(n) = seats {
                let _ = payload.insert("seats".to_owned(), json!(n));
            }
            if let Some(s) = seed {
                let _ = payload.insert("seed".to_owned(), json!(s));
            }
            exec_tool(
                "evaluate_table_threats",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::TournamentSwiss {
            players,
            rounds,
            format,
            seed,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            if let Some(p) = players {
                let _ = payload.insert("players".to_owned(), json!(p));
            }
            if let Some(r) = rounds {
                let _ = payload.insert("rounds".to_owned(), json!(r));
            }
            let _ = payload.insert("format".to_owned(), json!(format));
            if let Some(s) = seed {
                let _ = payload.insert("seed".to_owned(), json!(s));
            }
            exec_tool(
                "run_swiss_tournament",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::DeckParseMulligan {
            format,
            seed,
            mulligans,
            free_first,
            file,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            let _ = payload.insert("format".to_owned(), json!(format));
            if let Some(s) = seed {
                let _ = payload.insert("seed".to_owned(), json!(s));
            }
            if let Some(m) = mulligans {
                let _ = payload.insert("mulligans".to_owned(), json!(m));
            }
            if free_first {
                let _ = payload.insert("free_first_mulligan".to_owned(), json!(true));
            }
            if let Some(path) = file {
                match fs::read_to_string(&path) {
                    Ok(text) => {
                        let _ = payload.insert("decklist_text".to_owned(), json!(text));
                    }
                    Err(err) => {
                        return CliRunResult {
                            exit_code: 1,
                            output: format!("error reading decklist '{}': {err}", path.display()),
                        };
                    }
                }
            }
            exec_tool(
                "parse_decklist_and_mulligan",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::ArenaLayout {
            viewport_mode,
            clarity_mode,
            stress,
            tokens,
            triggers,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            let _ = payload.insert("mode".to_owned(), json!(viewport_mode));
            let _ = payload.insert("clarity_mode".to_owned(), json!(clarity_mode));
            let _ = payload.insert("token_swarm_stress".to_owned(), json!(stress));
            if let Some(t) = tokens {
                let _ = payload.insert("token_count".to_owned(), json!(t));
            }
            if let Some(tr) = triggers {
                let _ = payload.insert("stacked_triggers".to_owned(), json!(tr));
            }
            exec_tool(
                "render_arena_table_layout",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::MatchStep {
            format,
            seed,
            clarity_mode,
            split,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            let _ = payload.insert("format".to_owned(), json!(format));
            if let Some(s) = seed {
                let _ = payload.insert("seed".to_owned(), json!(s));
            }
            let _ = payload.insert("clarity_mode".to_owned(), json!(clarity_mode));
            if let Some(sp) = split {
                let _ = payload.insert("split_token_count".to_owned(), json!(sp));
            }
            exec_tool(
                "step_interactive_match",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::ArenaParity { mode } => {
            exec_tool("check_arena_parity_matrix", json!({}), mode, &["passed"])
        }
        CliCommand::Bevy3dStep {
            tokens,
            max_hero,
            max_total,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            if let Some(t) = tokens {
                let _ = payload.insert("token_count".to_owned(), json!(t));
            }
            if let Some(h) = max_hero {
                let _ = payload.insert("max_hero_3d_models".to_owned(), json!(h));
            }
            if let Some(tot) = max_total {
                let _ = payload.insert("max_total_3d_entities".to_owned(), json!(tot));
            }
            exec_tool(
                "step_bevy_table_3d_scene",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::MechanicsVerify { mode } => {
            exec_tool("verify_rules_mechanics_suite", json!({}), mode, &["passed"])
        }
        CliCommand::LobbySimulate { mode } => exec_tool(
            "simulate_commander_lobby_session",
            json!({}),
            mode,
            &["passed"],
        ),
        CliCommand::StoryRun { mode } => {
            exec_tool("run_story_tutorial_encounter", json!({}), mode, &["passed"])
        }
        CliCommand::AudioStep { mode } => {
            exec_tool("step_audio_director", json!({}), mode, &["passed"])
        }
        CliCommand::AudioLicenseAudit { profile, mode } => {
            let mut payload = serde_json::Map::new();
            if let Some(p) = profile {
                let _ = payload.insert("distribution_profile".to_owned(), json!(p));
            }
            exec_tool(
                "audit_commercial_audio_gate",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::VoiceResolve { mode } => {
            exec_tool("resolve_voice_cast_cue", json!({}), mode, &["passed"])
        }
        CliCommand::VfxCompile { mode } => {
            exec_tool("compile_vfx_choreography", json!({}), mode, &["passed"])
        }
        CliCommand::RoguelikeSimulate {
            seed,
            ascension,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            if let Some(s) = seed {
                let _ = payload.insert("seed".to_owned(), json!(s));
            }
            if let Some(a) = ascension {
                let _ = payload.insert("ascension".to_owned(), json!(a));
            }
            exec_tool(
                "simulate_roguelike_run",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::RoguelikeVerifyDaily {
            seed_key,
            actions_json,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            if let Some(key) = seed_key {
                let _ = payload.insert("seed_key".to_owned(), json!(key));
            }
            if let Some(raw) = actions_json {
                let parsed: Value = match serde_json::from_str(&raw) {
                    Ok(v) => v,
                    Err(err) => {
                        return CliRunResult {
                            exit_code: 2,
                            output: format!("usage error: invalid JSON for '--actions': {err}"),
                        };
                    }
                };
                let _ = payload.insert("actions".to_owned(), parsed);
            }
            exec_tool(
                "verify_daily_challenge_seed",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::PvpveSimulate { seed, mode } => {
            let mut payload = serde_json::Map::new();
            if let Some(s) = seed {
                let _ = payload.insert("seed".to_owned(), json!(s));
            }
            exec_tool(
                "simulate_pvpve_raccoon_betrayal",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::MetaEvaluate { mode } => {
            exec_tool("evaluate_meta_progression", json!({}), mode, &["passed"])
        }
        CliCommand::CardsFactory { cards_json, mode } => {
            let mut payload = serde_json::Map::new();
            if let Some(raw) = cards_json {
                let parsed: Value = match serde_json::from_str(&raw) {
                    Ok(v) => v,
                    Err(err) => {
                        return CliRunResult {
                            exit_code: 2,
                            output: format!("usage error: invalid JSON for '--cards': {err}"),
                        };
                    }
                };
                let _ = payload.insert("cards".to_owned(), parsed);
            }
            exec_tool(
                "compile_universal_card_batch",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::RenderViewportPlan {
            target,
            width,
            height,
            heroes,
            mode,
        } => {
            let mut payload = serde_json::Map::new();
            if let Some(t) = target {
                let _ = payload.insert("target".to_owned(), json!(t));
            }
            if let Some(w) = width {
                let _ = payload.insert("width".to_owned(), json!(w));
            }
            if let Some(h) = height {
                let _ = payload.insert("height".to_owned(), json!(h));
            }
            if let Some(hc) = heroes {
                let _ = payload.insert("hero_3d_count".to_owned(), json!(hc));
            }
            exec_tool(
                "plan_viewport_render_graph",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::QaExtendedSoak { seed, mode } => {
            let mut payload = serde_json::Map::new();
            if let Some(s) = seed {
                let _ = payload.insert("seed".to_owned(), json!(s));
            }
            exec_tool(
                "run_extended_qa_soak",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::QaReadiness { seed, mode } => {
            let mut payload = serde_json::Map::new();
            if let Some(s) = seed {
                let _ = payload.insert("seed".to_owned(), json!(s));
            }
            exec_tool(
                "check_release_readiness_scorecard",
                Value::Object(payload),
                mode,
                &["passed"],
            )
        }
        CliCommand::RenderWgpuDescriptors { mode } => {
            exec_tool("build_wgpu_pass_descriptors", json!({}), mode, &["passed"])
        }
        CliCommand::ImportMultiSetPlan { mode } => {
            exec_tool("run_multi_set_ingest_plan", json!({}), mode, &["passed"])
        }
        CliCommand::SpectatorBroadcast { mode } => {
            exec_tool("simulate_spectator_broadcast", json!({}), mode, &["passed"])
        }
        CliCommand::QaG25Readiness { mode } => {
            exec_tool("check_g25_platform_readiness", json!({}), mode, &["passed"])
        }
        CliCommand::ClientLoop { mode } => {
            exec_tool("run_live_client_loop", json!({}), mode, &["passed"])
        }
        CliCommand::TheaterPlay { mode } => {
            exec_tool("run_stage3d_theater_player", json!({}), mode, &["passed"])
        }
        CliCommand::PlaytestCommanderAi { mode } => {
            exec_tool("run_commander_ai_playtest", json!({}), mode, &["passed"])
        }
        CliCommand::QaG26Readiness { mode } => exec_tool(
            "check_g26_playable_vertical_readiness",
            json!({}),
            mode,
            &["passed"],
        ),
        CliCommand::CardsExpansionAudit { mode } => {
            exec_tool("audit_hsr_planar_expansion", json!({}), mode, &["passed"])
        }
        CliCommand::NetSessionSync { mode } => {
            exec_tool("run_net_session_sync", json!({}), mode, &["passed"])
        }
        CliCommand::ArenaTelemetryHud { mode } => {
            exec_tool("run_arena_telemetry_hud", json!({}), mode, &["passed"])
        }
        CliCommand::QaG27Readiness { mode } => exec_tool(
            "check_g27_expansion_sync_hud_readiness",
            json!({}),
            mode,
            &["passed"],
        ),
        CliCommand::GpuArenaVerify { mode } => {
            exec_tool("verify_gpu_arena_lifecycle", json!({}), mode, &["passed"])
        }
        CliCommand::FormalInvariants { mode } => {
            exec_tool("run_formal_invariant_suite", json!({}), mode, &["passed"])
        }
        CliCommand::LoomAudit { mode } => {
            exec_tool("run_loom_concurrency_audit", json!({}), mode, &["passed"])
        }
        CliCommand::FormalProofRatchet { mode } => {
            exec_tool("check_proof_ratchet_summary", json!({}), mode, &["passed"])
        }
        CliCommand::QaG28Readiness { mode } => exec_tool(
            "check_g28_formal_verification_readiness",
            json!({}),
            mode,
            &["passed"],
        ),
        CliCommand::ShaderValidate { mode } => {
            exec_tool("validate_all_wgsl_shaders", json!({}), mode, &["passed"])
        }
        CliCommand::RenderBevyGraph { mode } => {
            exec_tool("inspect_bevy_render_graph", json!({}), mode, &["passed"])
        }
        CliCommand::GpuOffscreenCapture { mode } => {
            exec_tool("run_offscreen_gpu_capture", json!({}), mode, &["passed"])
        }
        CliCommand::QaG29Readiness { mode } => {
            exec_tool("check_g29_renderer_readiness", json!({}), mode, &["passed"])
        }
        CliCommand::FrontierDvsm { mode } => {
            exec_tool("evaluate_dvsm_view_synthesis", json!({}), mode, &["passed"])
        }
        CliCommand::FrontierDiffusionRelight { mode } => exec_tool(
            "build_diffusion_relight_manifest",
            json!({}),
            mode,
            &["passed"],
        ),
        CliCommand::FrontierLssBrdf { mode } => {
            exec_tool("audit_lss_and_coop_vec_brdf", json!({}), mode, &["passed"])
        }
        CliCommand::QaG30Readiness { mode } => exec_tool(
            "check_g30_neural_frontier_readiness",
            json!({}),
            mode,
            &["passed"],
        ),
        CliCommand::VgeomLodCut { mode } => exec_tool(
            "build_meshlet_dag_and_lod_cut",
            json!({}),
            mode,
            &["passed"],
        ),
        CliCommand::VgeomPoolAudit { mode } => {
            exec_tool("audit_skinned_meshlet_pool", json!({}), mode, &["passed"])
        }
        CliCommand::StreamingVtPlan { mode } => exec_tool(
            "plan_virtual_texture_streaming",
            json!({}),
            mode,
            &["passed"],
        ),
        CliCommand::QaG31Readiness { mode } => exec_tool(
            "check_g31_vgeom_streaming_readiness",
            json!({}),
            mode,
            &["passed"],
        ),
        CliCommand::SolariPolicy { mode } => exec_tool(
            "evaluate_solari_lighting_policy",
            json!({}),
            mode,
            &["passed"],
        ),
        CliCommand::SolariPsrAudit { mode } => exec_tool(
            "audit_solari_dual_tlas_and_psr",
            json!({}),
            mode,
            &["passed"],
        ),
        CliCommand::SolariEnvmapVrpt { mode } => exec_tool(
            "plan_envmap_cdf_and_vrpt_clusters",
            json!({}),
            mode,
            &["passed"],
        ),
        CliCommand::QaG32Readiness { mode } => exec_tool(
            "check_g32_solari_lighting_readiness",
            json!({}),
            mode,
            &["passed"],
        ),
        CliCommand::EcsVerifySchedule { mode } => exec_tool(
            "verify_ecs_schedule_soundness",
            json!({}),
            mode,
            &["passed"],
        ),
        CliCommand::SwarmsSoak { mode } => {
            exec_tool("simulate_gpu_ecs_swarm_soak", json!({}), mode, &["passed"])
        }
        CliCommand::SwarmsFramestatAudit { mode } => {
            exec_tool("audit_gpu_ecs_framestat_ring", json!({}), mode, &["passed"])
        }
        CliCommand::QaG33Readiness { mode } => exec_tool(
            "check_g33_formal_ecs_swarms_readiness",
            json!({}),
            mode,
            &["passed"],
        ),
        CliCommand::RulesFullAudit { mode } => {
            exec_tool("audit_mtg_full_rules_parity", json!({}), mode, &["passed"])
        }
        CliCommand::ArenaPlayableSlice { mode } => exec_tool(
            "run_playable_arena_vertical_slice",
            json!({}),
            mode,
            &["passed"],
        ),
        CliCommand::StoryCampaignAudit { mode } => exec_tool(
            "audit_hsr_story_campaign_complete",
            json!({}),
            mode,
            &["passed"],
        ),
        CliCommand::QaG34Readiness { mode } => exec_tool(
            "check_g34_full_rules_and_campaign_readiness",
            json!({}),
            mode,
            &["passed"],
        ),
    }
}

fn exec_tool(
    tool_name: &str,
    args: Value,
    mode: CliOutputMode,
    pass_keys: &[&str],
) -> CliRunResult {
    match call_tool(tool_name, args) {
        Ok(val) => {
            let exit_code = check_passed_exit(&val, pass_keys);
            CliRunResult {
                exit_code,
                output: render_output(&val, mode, tool_name),
            }
        }
        Err(err) => CliRunResult {
            exit_code: 1,
            output: match mode {
                CliOutputMode::Json => json!({ "error": err.to_string() }).to_string(),
                CliOutputMode::Human => format!("error ({tool_name}): {err}"),
            },
        },
    }
}
