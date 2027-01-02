use super::*;

/// Returns all 164 registered typed tool definitions with JSON Schemas.
#[must_use]
pub fn list_tool_definitions() -> Vec<ToolDefinition> {
    vec![
        ToolDefinition {
            name: "lookup_cr_rule",
            description: "Query local MagicCompRules-20261106.txt for an exact rule, major section, extended subrule, glossary term, or keyword.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Rule number (e.g. 613.8b), major section (e.g. 613), glossary term, or keyword." },
                    "rule_id": { "type": "string", "description": "Alias for query." },
                    "rules_path": { "type": "string", "description": "Optional override path to local CR text file." },
                    "include_examples": { "type": "boolean", "description": "Include Example blocks in matches (default true)." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200, "description": "Maximum matches returned (default 20)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "inspect_game_state",
            description: "Inspect a GameState or SimulationState JSON snapshot (or default starter fixture), reporting players, zones, stack, priority, legal actions, and hash.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "snapshot_json": { "type": "string", "description": "Optional serialized SimulationState or GameState JSON." },
                    "game_state": { "type": "object", "description": "Optional inline GameState or SimulationState JSON object." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "step_simulation",
            description: "Apply a deterministic action sequence or advance turn phases on ef-mtg-rules, returning before/after snapshots and FNV-1a state hashes.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "snapshot_json": { "type": "string", "description": "Optional serialized SimulationState JSON." },
                    "steps": { "type": "integer", "minimum": 0, "maximum": 200, "description": "Number of deterministic phase steps to advance when actions is omitted (default 1)." },
                    "actions": { "type": "array", "description": "Optional typed GameAction list executed in sequence." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "explain_layers",
            description: "Run ef-mtg-subgames CR 613.8 dependency solver on a showcase preset (blood-moon, humility) or supplied base/effects.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "preset": { "type": "string", "enum": ["blood-moon", "blood_moon", "humility", "humility_opalescence"], "description": "Showcase interaction preset (default blood-moon)." },
                    "base": { "type": "object", "description": "Optional BaseCharacteristics JSON." },
                    "effects": { "type": "array", "description": "Optional DependentEffect JSON array." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_subgame_test",
            description: "Run nested Shahrazad CR 727/730 subgame scenario with configurable depth and max_depth guard.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "depth": { "type": "integer", "minimum": 1, "maximum": 16, "description": "Requested nesting depth (default 2)." },
                    "max_depth": { "type": "integer", "minimum": 0, "maximum": 16, "description": "Configured fail-closed max_depth limit (default 3)." },
                    "starting_life": { "type": "integer", "minimum": 1, "maximum": 1000, "description": "Subgame starting life total (default 20)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_corpus_suite",
            description: "Execute ef-mtg-corpus 20 Judge Scenarios and/or simulated games across all 6 multiplayer formats, emitting deterministic corpus_hash.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "games_per_format": { "type": "integer", "minimum": 0, "maximum": 500, "description": "Games per multiplayer format (default 20; 0 skips simulated corpus)." },
                    "seed": { "type": "integer", "description": "Deterministic root PRNG seed." },
                    "max_turns_per_game": { "type": "integer", "minimum": 1, "maximum": 200, "description": "Maximum turns per simulated game (default 24)." },
                    "include_judge_scenarios": { "type": "boolean", "description": "Run all 20 Judge Scenarios (default true)." },
                    "expected_hash": { "type": "string", "description": "Optional expected 16-char hex FNV-1a corpus_hash." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "profile_engine_perf",
            description: "Time deterministic CR parse/lookup, layer dependency resolution, Oracle showcase compile, Judge Scenarios, and corpus mini-run with optional baseline ratchet.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "baseline_path": { "type": "string", "description": "Optional path to perf-baseline.json for regression ratchet checks." },
                    "games_per_format": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Games per format for the timed corpus run (default 5)." },
                    "seed": { "type": "integer", "description": "Deterministic PRNG seed." },
                    "max_regression_pct": { "type": "number", "minimum": 0.0, "description": "Allowed percentage regression above baseline (default 10.0)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "verify_ci_gate",
            description: "Run full 137-check headless CI verification: CR SHA-256 mirror integrity, 26 wild showcase Oracle cards >= 80% coverage, 20/20 Judge Scenarios, deterministic corpus with 0 violations, sample asset manifest validation, sample Scene Studio validation, Penacony 246-card set + Mythic asset smoke pass, offline importer + Git-LFS hygiene gate, path-trace + hosiery ray gate, rig retarget + gizmo edit gate, render diff gate, gameplay diff gate, GUI interaction diff gate, campaign meta gate, production baker gate, bulk MTG ratchet gate, LFS + GPU golden gate, 40/40 tournament scenarios gate, multiplayer bot threat & Goad gate, 14-format tournament corpus + Swiss gate, deckbuilder/mulligan/sideboard gate, Arena table UX 3D/swarm/clarity gate, interactive match replay parity gate, Bevy 3D tabletop runtime gate, extended MTG mechanics suite gate, Commander lobby redaction/reconnect gate, 5-world / 356-card story campaign gate, audio director ducking & commercial licensing gate, voice cast bridge tags & subtitles gate, VFX choreography turbo/skip modes gate, roguelike run engine & daily seed gate, PvPvE Trashy Raccoon betrayal conservation gate, meta-progression ladder/ascension/save gate, universal card factory 12-family compilation gate, multi-platform render viewport budget & hosiery pass plan gate, 11-axis extended QA soak + release readiness scorecard gate, cross-platform pass-descriptor IR & 48 B hosiery uniform alignment gate, resumable multi-set ingest & LFS OID dedup gate, delayed spectator broadcast + integer win-prob + clip bookmark gate, live client loop 10-screen FSM + pause/resume/reconnect lifecycle gate, Stage3D theater player visemes + Spoiler Firewall + commercial gate + 0 ms skip gate, 24-pod seeded 4p Commander AI fairness + 10_000 bps conservation + replay parity gate, HSR +60 planar expansion + 416 unique IDs + Spoiler Firewall gate, authoritative net session sync redaction + reconnect + desync recovery gate, Arena telemetry HUD 5-profile WCAG a11y + shape-glyph uniqueness + 1,000-token LOD budget gate, GPU arena lifecycle conservation & zero-leak soak gate, formal engine/net/UI invariant proof suite gate, Loom async concurrency audit gate, proof-ratchet zero-escapes contract gate, shader lab 9 WGSL naga & ABI gate, Bevy renderer 6-node graph & RTXDI 3.0 gate, offscreen GPU 4-scene zero-leak capture gate, G29 live renderer readiness gate, TTB-DVSM zero-KV-cache O(1) view synthesis gate, DiffusionRenderer 5-channel G-buffer & 4-preset relight manifest gate, LSS hair/hosiery + coop-vec BRDF & multi-layer reservoir splat gate, G30 neural rendering frontier readiness gate, virtual-geometry meshlet DAG & LOD cut gate, skinned meshlet 64 KB residency pool audit gate, virtual texture streaming & fence-pinned LRU gate, G31 virtual-geometry/streaming readiness gate, Solari 0.20 DLSS-RR policy & specular boost gate, dual-TLAS ping-pong & PSR/hosiery routing gate, planetary 2D envmap CDF NEE & VRPT ray conservation gate, G32 Solari lighting readiness gate, static archetype ECS schedule conflict & wave-plan gate, GPU-resident sub-ECS 120-frame swarm soak gate, 48 B FrameStatGpu ring & arena conservation audit gate, G33 formal ECS/swarms readiness gate, full CR 613/614-616/727 rules parity 112-fixture gate, playable arena slice & 1,000-token swarm clarity gate, complete 51-act / 416-card HSR story campaign Spoiler Firewall & Commercial voice gate, G34 full-rules/playable/campaign readiness gate, 6-mode playable shell & SaveProfileV1 recovery gate, exact CR 616 replacement DAG solver gate, G35 formal expansion (15 Kani / 12 Loom / 7 async) gate, G35 clap/shell/exact-DAG readiness gate, interactive 6-mode duel showcase gate, live Bevy 0.20.1 window bridge showcase gate, 6-scene GPU offscreen compute & hosiery PSR audit gate, G36 interactive playable & GPU compute readiness gate, framed 4p Commander/PvPvE net transport & chaos soak gate, offline HOYO-MiX & Voicebox audio playback bridge gate, Formal Proof Ratchet III (26 Kani / 44 Verus / 67 Lean) gate, G37 multiplayer/audio/FV3 readiness gate, 28,000-card 23-layout catalog scale audit & ratchet gate, 4-platform release packager & SPDX SBOM gate, 5-profile desktop/Wasm runner gate, G38 catalog/packaging/runner readiness gate, live AI director 5-tier & explainability gate, 8-player Booster Draft & 6-pack Sealed Pool gate, ranked season ops & telemetry gate, G39 live AI/draft/ranked readiness gate, RTX 4090 / CPU fallback Scenes 7 & 8 XPBD cloth and LSS hair compute gate, declarative Asset Studio CLI bridge workflow gate, Formal Proof Ratchet IV (30 Kani / 54 Verus / 88 VCs / 84 Lean) gate, G40 cloth/studio/FV4 readiness gate, offline Commander deck harvester gate, XMage Java DSL & multi-log differential oracle gate, 28k+ full-card Commander set-cover & pairwise t=2 corpus gate, G41 Commander corpus readiness gate, authoritative 4-6p Commander pod server gate, 3D VBAP/ITD spatial audio director gate, versioned replay theater format gate, G42 multiplayer pod/audio/replay readiness gate, RTX 4090 / CPU fallback Scenes 9 & 10 path-traced tabletop and hosiery optics II gate, vendor-agnostic upscaler/frame-generation bridge gate, VRM summon rig/spring-bone/material bridge gate, G43 pathtrace/upscaler/VRM readiness gate, deterministic Oracle rule compiler showcase gate, 1,000-pod headless Commander chaos simulator showcase gate, Formal Proof Ratchet V (34 Kani / 66 Verus / 105 Lean) gate, G44 Oracle compiler/chaos sim/FV5 readiness gate, tabletop HUD UX showcase gate, 5-lesson tutorial campaign coach showcase gate, 5-source offline corpus ingestor bridge showcase gate, G45 HUD/coach/corpus readiness gate, dual-format HSR-MD Stage3D compiler showcase gate, calibre-studio audiobook cast export showcase gate, Inscryption-style 6-node genre transition bridge showcase gate, G46 HSR-MD/audiobook/genre readiness gate, holographic summon director showcase gate, RTX 4090 Scene 11 volumetric holographic summon & hosiery/foil compute gate, dynamic board clarity governor showcase gate, G47 holographic summon/Scene 11/board clarity readiness gate, deep nested CR 727 recursive subgame engine showcase gate, full CR 613.1-613.11 / CR 613.8 layer dependency solver showcase gate, wild-card Commander permutation matrix showcase gate, G48 recursive subgames/layers/permutations readiness gate, Divergent Universe 12-Path equation engine showcase gate, Currency Wars conserved integer market & blind auction showcase gate, Trashy Raccoon 1v3 betrayal director & 200-raid fairness soak showcase gate, G49 Divergent/Currency/Raccoon readiness gate, Formal Proof Ratchet VI (38 Kani / 76 Verus / 123 Lean / 15 Loom / 10 async) gate, unified 3-domain differential triad harness gate, end-to-end live release gate scorecard gate, and G50 FV6/triad/release-gate readiness gate.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "rules_path": { "type": "string", "description": "Optional override path to local CR text file." },
                    "baseline_path": { "type": "string", "description": "Optional path to perf-baseline.json." },
                    "games_per_format": { "type": "integer", "minimum": 1, "maximum": 200, "description": "Games per multiplayer format (default 20)." },
                    "seed": { "type": "integer", "description": "Deterministic root PRNG seed." },
                    "expected_corpus_hash": { "type": "string", "description": "Optional expected 16-char hex FNV-1a corpus_hash." },
                    "min_showcase_coverage_pct": { "type": "number", "minimum": 0.0, "maximum": 100.0, "description": "Minimum average clause coverage across the 26 showcase cards (default 80.0)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "validate_asset_manifest",
            description: "Parse an AssetPipelineManifest JSON and DistributionProfile, run ef_asset_pipeline::validate_asset_manifest, and return a structured report.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "manifest_json": { "type": "string", "description": "Serialized AssetPipelineManifest JSON." },
                    "manifest": { "type": "object", "description": "Inline AssetPipelineManifest JSON object." },
                    "distribution_profile": { "type": "string", "enum": ["commercial", "non_commercial", "non-commercial"], "description": "Distribution profile for audio licensing (default commercial)." },
                    "profile": { "type": "string", "enum": ["commercial", "non_commercial", "non-commercial"], "description": "Alias for distribution_profile." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "inspect_scene",
            description: "Parse an EfSceneDoc JSON, run validate_scene_doc and compute_scene_digest, and return node counts, digest, and diagnostics.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "scene_json": { "type": "string", "description": "Serialized EfSceneDoc JSON." },
                    "scene": { "type": "object", "description": "Inline EfSceneDoc JSON object." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "apply_scene_edit",
            description: "Parse EfSceneDoc and SceneEditCommand JSON, apply via ef_scene_studio::apply_edit, and return updated doc, digests before/after, and edit outcome.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "scene_json": { "type": "string", "description": "Serialized EfSceneDoc JSON." },
                    "scene": { "type": "object", "description": "Inline EfSceneDoc JSON object." },
                    "command_json": { "type": "string", "description": "Serialized SceneEditCommand JSON." },
                    "command": { "type": "object", "description": "Inline SceneEditCommand JSON object." },
                    "dry_run": { "type": "boolean", "description": "Validate and compute resulting digest without committing the edit flag (default false)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "validate_script_graph",
            description: "Parse a SceneScriptGraph JSON (or EfSceneDoc containing script_graph), run validate_script_graph, and return topological order, cycle nodes, and diagnostics.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "script_graph_json": { "type": "string", "description": "Serialized SceneScriptGraph JSON (or EfSceneDoc with script_graph)." },
                    "script_graph": { "type": "object", "description": "Inline SceneScriptGraph JSON object." },
                    "graph": { "type": "object", "description": "Alias for script_graph." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "inspect_hsr_set",
            description: "Inspect HSR card set counts (penacony, penacony-set2, xianzhou, amphoreus, hss, jarilo-vi, or all -- 356 full-descriptor records + 37 core catalog stats), sample commanders, hosiery-tagged count, and optionally run a deterministic 4-player Penacony Commander Draft simulation.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "set": { "type": "string", "enum": ["penacony", "penacony-set2", "xianzhou", "amphoreus", "hss", "jarilo-vi", "all"], "description": "Target HSR set identifier (default penacony)." },
                    "draft_sim": { "type": "boolean", "description": "Run deterministic 4-player Penacony Commander Draft simulation (default false)." },
                    "seed": { "type": "integer", "minimum": 0, "description": "Deterministic SplitMix64 seed for draft simulation." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "generate_card_assets",
            description: "Generate deterministic 2D (SVG/PNG/PoT atlas), 3D (GLB slabs + 5-bone summon rigs + hosiery sidecars), and Audio (PCM WAV cues) card assets for an HSR set into out_dir and return the build report summary.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "set": { "type": "string", "enum": ["penacony", "hss", "jarilo-vi"], "description": "Target HSR set identifier (default penacony)." },
                    "out_dir": { "type": "string", "description": "Output directory path (non-empty, rejects '..' traversal)." },
                    "scope": { "type": "string", "enum": ["mythics", "full"], "description": "Generation scope: mythics only or full set (default mythics)." },
                    "profile": { "type": "string", "enum": ["non-commercial", "non_commercial", "commercial"], "description": "Distribution licensing profile for audio gating (default non-commercial)." }
                },
                "required": ["out_dir"],
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "import_mtg_set",
            description: "Parse an offline MTG/HSR set JSON payload (MTGJSON set, MTGJSON AtomicCards, Scryfall list, or custom HSR set), run 3-tier rule synthesis with CR citations, and optionally emit a sharded SwarmWorklist JSON and/or Rust module file.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "input_path": { "type": "string", "description": "Path to local JSON set export (rejects '..' traversal). Mutually exclusive with 'json'." },
                    "json": { "type": "string", "description": "Inline JSON set export string. Mutually exclusive with 'input_path'." },
                    "format": { "type": "string", "enum": ["auto", "mtgjson-set", "mtgjson-atomic", "scryfall", "hsr-custom"], "description": "Input format override (default auto)." },
                    "out_worklist": { "type": "string", "description": "Optional output path for deterministic SwarmWorklist JSON (rejects '..' traversal)." },
                    "out_rust": { "type": "string", "description": "Optional output path for generated Rust set module .rs file (rejects '..' traversal)." },
                    "lane_count": { "type": "integer", "minimum": 1, "maximum": 64, "description": "Parallel worker lanes when writing out_worklist (default 4)." },
                    "cr_rules_path": { "type": "string", "description": "Optional local MagicCompRules text file override for live CR excerpts." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "plan_swarm_rule_worklist",
            description: "Build a deterministic, priority-sorted, round-robin sharded SwarmWorklist for all PartialAssist and ManualSwarmRequired cards in an offline set import.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "input_path": { "type": "string", "description": "Path to local JSON set export (rejects '..' traversal). Mutually exclusive with 'json'." },
                    "json": { "type": "string", "description": "Inline JSON set export string. Mutually exclusive with 'input_path'." },
                    "format": { "type": "string", "enum": ["auto", "mtgjson-set", "mtgjson-atomic", "scryfall", "hsr-custom"], "description": "Input format override (default auto)." },
                    "lanes": { "type": "integer", "minimum": 1, "maximum": 64, "description": "Number of disjoint parallel worker lanes (default 4)." },
                    "cr_rules_path": { "type": "string", "description": "Optional local MagicCompRules text file override for live CR excerpts." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "audit_lfs_assets",
            description: "Audit a local asset directory against .gitattributes Git-LFS rules and the fail-closed non-LFS binary size guard, returning summary stats (entries omitted by default unless include_entries=true).",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "dir": { "type": "string", "description": "Target directory to audit (non-empty, rejects '..' traversal)." },
                    "gitattributes_path": { "type": "string", "description": "Optional .gitattributes file override (defaults to workspace root .gitattributes or canonical policy)." },
                    "virtual_prefix": { "type": "string", "description": "Optional repo-relative prefix prepended before rule matching (e.g. 'assets/generated_cards/penacony')." },
                    "max_non_lfs_bytes": { "type": "integer", "minimum": 0, "description": "Maximum allowed byte size for untracked non-LFS binary files (default 102400)." },
                    "include_entries": { "type": "boolean", "description": "Include per-file audit entries array in response (default false)." }
                },
                "required": ["dir"],
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "select_render_tier",
            description: "Run deterministic path-tracing tier selection for a target hardware profile, execute a smoke BVH ray query, evaluate an energy-conserving hosiery ray bounce (energy_sum <= 1.0 + 1e-5), and audit frame/VRAM budgets.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "profile": { "type": "string", "enum": ["desktop-120", "desktop-60", "handheld", "mobile"], "description": "Target hardware/performance profile (default desktop-120)." },
                    "vram_mb": { "type": "integer", "minimum": 0, "description": "Optional VRAM capacity override in MiB." },
                    "hosiery_denier": { "type": "number", "exclusiveMinimum": 0.0, "description": "Optional hosiery denier value for optical ray-bounce verification (default 15.0)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "retarget_humanoid_clip",
            description: "Build source and target 19-bone VRM humanoid skeletons, synthesize a Stage3D beat gesture clip, retarget across proportions, solve FK world poses, and export 8 cloth-collider capsules.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "source_scale": { "type": "number", "exclusiveMinimum": 0.0, "description": "Source skeleton height scale in meters (default 1.80)." },
                    "target_scale": { "type": "number", "exclusiveMinimum": 0.0, "description": "Target skeleton height scale in meters (default 1.52)." },
                    "gesture": { "type": "string", "description": "Optional Stage3D beat gesture identifier (default speak_calm)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "apply_gizmo_edit",
            description: "Apply a snapped, validated transform gizmo edit to a node in an EfSceneDoc (supplied via scene_path or scene_json), returning before/after digests, transforms, hierarchy inspector snapshot, and updated_scene.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "scene_path": { "type": "string", "description": "Path to EfSceneDoc JSON file (rejects '..' traversal). Mutually exclusive with 'scene_json'." },
                    "scene_json": { "type": "string", "description": "Inline serialized EfSceneDoc JSON string. Mutually exclusive with 'scene_path'." },
                    "node_id": { "type": "string", "description": "Target node identifier inside the scene document." },
                    "mode": { "type": "string", "enum": ["translate", "rotate", "scale"], "description": "Gizmo transform manipulation mode." },
                    "axis": { "type": "string", "enum": ["x", "y", "z", "xy", "xz", "yz", "uniform"], "description": "Gizmo axis or plane constraint." },
                    "delta": { "type": "number", "description": "Signed drag delta (units for translate/scale, degrees for rotate)." },
                    "snap_step": { "type": "number", "minimum": 0.0, "description": "Optional grid snapping step size for the active mode." }
                },
                "required": ["node_id", "mode", "axis", "delta"],
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_render_diff_suite",
            description: "Execute all four canonical differential rendering scenes comparing SupersampledReference against Tier1PathTrace, Tier3NeuralAssisted, and Tier4MobileWebGpu, optionally emitting diff-heatmap PNG files.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "resolution": { "type": "integer", "minimum": 1, "maximum": 1024, "description": "Square render resolution for canonical scenes (default 32)." },
                    "heatmap_out_dir": { "type": "string", "description": "Optional output directory for <scene>.heatmap.png files (rejects '..' traversal)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_gameplay_diff_suite",
            description: "Execute all 5 independent gameplay/rules differential oracles plus the deterministic SplitMix64 differential fuzzer and return GameplayDiffSuiteReport JSON.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "seed_count": { "type": "integer", "minimum": 1, "maximum": 1000, "description": "Number of deterministic fuzz seeds (default 10)." },
                    "steps_per_seed": { "type": "integer", "minimum": 1, "maximum": 500, "description": "Differential fuzz steps per seed (default 15)." },
                    "base_seed": { "type": "integer", "minimum": 0, "description": "Base SplitMix64 seed (default 3523211298 / 0xD1FFF022)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_gui_diff_suite",
            description: "Boot headless Bevy 0.20.1 + AccessKit 0.24.1 shell across all 4 canonical GUI differential scenarios, verifying guidance-matrix distinction and zero a11y/isolation violations.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "compare_render_frames",
            description: "Render SupersampledReference vs the selected tier (tier1, tier3, or tier4) with optional perturbation amplitude and return perceptual/HDR RenderDiffReport metrics.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "scene": { "type": "string", "enum": ["card", "hosiery", "fishnet", "boss"], "description": "Canonical scene selector (default hosiery)." },
                    "mode": { "type": "string", "enum": ["tier1", "tier3", "tier4"], "description": "Candidate render tier (default tier3)." },
                    "resolution": { "type": "integer", "minimum": 1, "maximum": 1024, "description": "Square render resolution (default 32)." },
                    "perturbation": { "type": "number", "minimum": 0.0, "description": "Deterministic artifact perturbation amplitude for negative testing (default 0.0)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "inspect_campaign_state",
            description: "Inspect the 6-world / 23-volume / 51-act Astral Express meta-campaign DAG, Parlor Car hub stations (verifying DormantClinicCartridgeSlot is DormantDecoupled), Spoiler Firewall status, and checksummed save round-trip digest.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "world": { "type": "string", "enum": ["herta-space-station", "jarilo-vi", "xianzhou-luofu", "penacony", "amphoreus", "planarcadia", "all"], "description": "Optional world filter (default all)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "bake_production_assets",
            description: "Run ef-asset-baker to produce layered key-art PNGs + PBR foil maps, validated 19-bone VRM glTF 2.0 summon rigs with 8 capsules and hosiery sidecars, and offline Voicebox PCM WAV line packs, returning AssetBakeReport JSON.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "set": { "type": "string", "enum": ["penacony", "penacony-set2", "xianzhou", "amphoreus"], "description": "Target expanded HSR planar set (default penacony-set2)." },
                    "out_dir": { "type": "string", "description": "Output directory path (non-empty, rejects '..' traversal)." },
                    "scope": { "type": "string", "enum": ["sample", "mythics", "full"], "description": "Baking scope (default sample)." },
                    "profile": { "type": "string", "enum": ["non-commercial", "non_commercial", "commercial"], "description": "Distribution licensing profile for audio gating (default non-commercial)." }
                },
                "required": ["out_dir"],
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_bulk_mtg_campaign",
            description: "Execute a chunked bulk MTGJSON AtomicCards synthesis campaign with honest coverage ratchet enforcement and disjoint lane sharding over the built-in 100-card archetype corpus or a deterministic synthetic scale corpus.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "lanes": { "type": "integer", "minimum": 1, "maximum": 64, "description": "Balanced disjoint worker lane count (default 4)." },
                    "batch_size": { "type": "integer", "minimum": 1, "maximum": 10000, "description": "Cards synthesized per bounded chunk (default 25)." },
                    "scale": { "type": "integer", "minimum": 0, "maximum": 50000, "description": "Optional synthetic scale corpus size; when omitted uses the built-in 100-card archetype corpus." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "plan_lfs_publish",
            description: "Audit source_dir against root .gitattributes (optionally promoting to stage_dir via promote_dist_to_lfs_stage), emit a content-addressed CdnPackIndex summary, zero-duplicate LfsDeltaPlan, and injection-proof argv-only git lfs LfsUploadPlan (zero shell execution, zero auto-push).",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "source_dir": { "type": "string", "description": "Source asset directory to audit or promote (rejects '..' traversal)." },
                    "set_slug": { "type": "string", "description": "Strictly validated lowercase set slug matching [a-z0-9_-]." },
                    "stage_dir": { "type": "string", "description": "Optional destination stage root directory for audited promotion (rejects '..' traversal)." }
                },
                "required": ["source_dir", "set_slug"],
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "ratchet_gpu_goldens",
            description: "Capture a multi-backend GPU golden PNG baseline if missing under out_dir and verify fresh canonical renders against monotonic PSNR/SSIM/OKLab-Edge floors, HDR finiteness, and root .gitattributes LFS policy.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "out_dir": { "type": "string", "description": "Golden baseline directory path (non-empty, rejects '..' traversal)." },
                    "resolution": { "type": "integer", "minimum": 1, "maximum": 1024, "description": "Square capture resolution (default 16)." },
                    "perturbation": { "type": "number", "minimum": 0.0, "description": "Deterministic artifact perturbation amplitude for negative regression testing (default 0.0)." },
                    "backends": { "type": "array", "items": { "type": "string" }, "description": "Optional backend targets (default all 5 backends)." }
                },
                "required": ["out_dir"],
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_tournament_scenarios",
            description: "Execute ef-mtg-scenario-dsl 40 tournament & judge scenarios (TS-01..TS-40) with CR 104.4b loop guard and zone conservation checks, returning structured TournamentScenarioSuiteReport JSON.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "category": { "type": "string", "enum": ["all", "stack", "layers", "replacement", "loops", "commander", "multiplayer"], "description": "Scenario category filter (default all)." },
                    "include_outcomes": { "type": "boolean", "description": "Include full per-scenario ScenarioOutcome array instead of compact summaries (default false)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_multiplayer_corpus",
            description: "Execute ef-mtg-tournament deterministic multiplayer corpus across all 14 formats (2p-6p), returning TournamentCorpusReport JSON with elimination, commander kill, loop draw, and violation stats.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "games_per_format": { "type": "integer", "minimum": 1, "maximum": 200, "description": "Games per format across all 14 formats (default 5)." },
                    "seed": { "type": "integer", "minimum": 0, "description": "Optional deterministic root PRNG seed." },
                    "max_turns_per_game": { "type": "integer", "minimum": 1, "maximum": 200, "description": "Optional maximum turns per simulated game." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "evaluate_table_threats",
            description: "Validate all 10 ef-mtg-bot-ai DeckArchetype blueprints and run multiplayer threat assessment and action policy on a representative 2..=6 player Commander/cEDH pod (Voltron near-21 commander damage, combo threat, Goad obligation, Monarch/Initiative).",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "seats": { "type": "integer", "minimum": 2, "maximum": 6, "description": "Representative pod seat count (default 4)." },
                    "seed": { "type": "integer", "minimum": 0, "description": "Optional deterministic seed for blueprint generation and policy evaluation." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_swiss_tournament",
            description: "Run a deterministic ef-mtg-tournament Swiss bracket (2p Bo3 or 4p pod) with rematch avoidance and OMW% tiebreakers, returning SwissTournamentReport JSON.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "players": { "type": "integer", "minimum": 2, "maximum": 128, "description": "Registered player count, must be a multiple of the format table size (default 8)." },
                    "rounds": { "type": "integer", "minimum": 1, "maximum": 16, "description": "Number of Swiss rounds (default 3)." },
                    "format": { "type": "string", "enum": ["cedh", "commander", "duel", "bo3"], "description": "Swiss tournament format (default cedh)." },
                    "seed": { "type": "integer", "minimum": 0, "description": "Optional deterministic seed for seating and match simulation." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "parse_decklist_and_mulligan",
            description: "Parse an MTGA/Commander decklist (or built-in sample if omitted), verify lossless export round-trip and format legality, run a deterministic CR 103.5 London Mulligan (with optional free_first_mulligan), and verify a CR 100.4a Bo3 sideboard swap.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "decklist_text": { "type": "string", "description": "Optional MTGA/Commander plain-text decklist; uses a built-in legal sample when omitted." },
                    "format": { "type": "string", "enum": ["standard", "commander", "limited", "bo1-wishboard", "hsr-story-duel"], "description": "Target deck legality format (default standard)." },
                    "seed": { "type": "integer", "minimum": 0, "description": "Deterministic SplitMix64 seed for London Mulligan shuffle (default 1337)." },
                    "mulligans": { "type": "integer", "minimum": 0, "maximum": 6, "description": "Number of mulligan redraws to execute (default 1)." },
                    "free_first_mulligan": { "type": "boolean", "description": "Whether the first mulligan requires zero bottomed cards (default false for standard, true when format is commander and omitted)." },
                    "sideboard_out": { "type": "string", "description": "Optional card name swapped from mainboard to sideboard for CR 100.4a verification." },
                    "sideboard_in": { "type": "string", "description": "Optional card name swapped from sideboard to mainboard for CR 100.4a verification." },
                    "perform_sideboard_swap": { "type": "boolean", "description": "Run a CR 100.4a Bo3 sideboard swap check when supported by the format (default true)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "render_arena_table_layout",
            description: "Build a 1v1 or 4p Commander ArenaTableLayoutFrame with optional token_swarm_stress (1,000+ tokens and 40 stacked combo triggers) and TacticalClarityMode, returning 3D model budget counts, cluster counts, stack compression, combo loop banners, and arrow filter stats.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "mode": { "type": "string", "enum": ["1v1", "4p-commander"], "description": "Viewport seating mode (default 4p-commander)." },
                    "clarity_mode": { "type": "string", "enum": ["cinematic_3d", "combat_focus_3d", "tactical_flat_overlay"], "description": "3D vs tactical flat overlay mode (default cinematic_3d)." },
                    "token_swarm_stress": { "type": "boolean", "description": "Populate 1,000+ Scute-style tokens and 40 stacked combo triggers (default true)." },
                    "token_count": { "type": "integer", "minimum": 0, "maximum": 10000, "description": "Token count generated when token_swarm_stress is enabled (default 1024)." },
                    "stacked_triggers": { "type": "integer", "minimum": 0, "maximum": 500, "description": "Consecutive identical combo triggers stacked when token_swarm_stress is enabled (default 40)." },
                    "max_hero_3d_models": { "type": "integer", "minimum": 1, "maximum": 64, "description": "Maximum simultaneous Hero3dFull models (default 12)." },
                    "max_total_3d_entities": { "type": "integer", "minimum": 1, "maximum": 128, "description": "Maximum simultaneous elevated 3D entities (default 32)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "step_interactive_match",
            description: "Drive a scripted interactive 1v1 Bo3 or 4p Commander match session through ef-match-controller (incl. SetTacticalClarityMode, SplitTokenClusterForAttack, and CR 800.4a ConcedeMatch) and verify bit-for-bit replay_transcript digest parity.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "format": { "type": "string", "enum": ["bo3-1v1", "commander-4p"], "description": "Interactive match format (default bo3-1v1)." },
                    "seed": { "type": "integer", "minimum": 0, "description": "Deterministic seed governing coin flip, shuffles, and bot AI (default 42)." },
                    "clarity_mode": { "type": "string", "enum": ["cinematic_3d", "combat_focus_3d", "tactical_flat_overlay"], "description": "Target TacticalClarityMode applied mid-match (default tactical_flat_overlay)." },
                    "split_token_count": { "type": "integer", "minimum": 1, "maximum": 7, "description": "Tokens peeled from the 8-token cluster into attackers (default 3)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_arena_parity_matrix",
            description: "Run ef-match-controller::evaluate_arena_parity_matrix() and emit structured JSON scorecard across all 6 Arena UX, Beyond-Arena 3D/swarm, and Rules Parity axes.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "step_bevy_table_3d_scene",
            description: "Drive headless Bevy 0.20.1 Tabletop3dRuntimePlugin across a 1,000+ token swarm, TacticalFlatOverlay 150ms convergence, and 4-player Commander camera pan, reporting BudgetTelemetryResource and sync events.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "token_count": { "type": "integer", "minimum": 0, "maximum": 10000, "description": "Token count spawned alongside 24 distinct permanents (default 1024)." },
                    "max_hero_3d_models": { "type": "integer", "minimum": 1, "maximum": 64, "description": "Maximum simultaneous Hero3dFull models (default 8)." },
                    "max_total_3d_entities": { "type": "integer", "minimum": 1, "maximum": 128, "description": "Maximum simultaneous elevated 3D entities (default 20)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "verify_rules_mechanics_suite",
            description: "Run ef_mtg_mechanics::run_mechanics_parity_suite() across all 7 extended MTG CR modules (planeswalkers, sagas, battles, dfcs, attachments, legend_rule, alt_costs).",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "simulate_commander_lobby_session",
            description: "Run ef_commander_lobby::simulate_commander_lobby_session() verifying 4p Rule 0 consensus, hidden-zone redaction, turn rope/extension timers, emote muting, token-verified reconnect catch-up, and delayed spectator gating.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_story_tutorial_encounter",
            description: "Run ef_story_campaign_ux::run_story_campaign_showcase() across all 5 HSR worlds (356 full-descriptor cards) verifying adaptive GuidanceLevel tips, safe undos, and single-fire Boss Phase 2 triggers.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "step_audio_director",
            description: "Run ef_audio_director::step_audio_director_showcase() exercising adaptive HOYO-MiX combat states, -6.0 dB ducking envelope with recovery, mandatory Boss Phase 2 stinger, and licensing audit snapshots.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "resolve_voice_cast_cue",
            description: "Run ef_voice_cast_bridge::resolve_voice_cast_cue_showcase() across the 9 canonical offline speakers, OmniVoice non-verbal tags, pronunciation lexicon overrides, commercial fallback routing, and monotonic subtitle timeline.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "compile_vfx_choreography",
            description: "Run ef_vfx_timeline::compile_vfx_choreography_showcase() compiling all 5 choreography kinds across Cinematic, FastTurbo (0.35x), and InstantTacticalSkip (0ms blocking) pace modes.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "audit_commercial_audio_gate",
            description: "Audit DistributionProfile::Commercial (fail-closed + OmniVoice/narrator fallback resolution) vs NonCommercial licensing gate via ef_audio_director::audit_commercial_audio_gate.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "distribution_profile": { "type": "string", "enum": ["commercial", "non_commercial", "non-commercial"], "description": "Distribution profile for audio licensing (default commercial)." },
                    "profile": { "type": "string", "enum": ["commercial", "non_commercial", "non-commercial"], "description": "Alias for distribution_profile." },
                    "assets": { "type": "array", "description": "Optional AudioAssetLicense array to audit instead of the canonical showcase fixture." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "simulate_roguelike_run",
            description: "Run ef_roguelike_run_engine::simulate_roguelike_run(seed) (or with optional ascension tier 0..=20) from layer 0 through DomainBoss and FinalAeonBoss, verifying DAG clearance and deterministic FNV-1a replay digest.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "seed": { "type": "integer", "minimum": 0, "description": "Deterministic 64-bit run seed (default 20261225)." },
                    "ascension": { "type": "integer", "minimum": 0, "maximum": 20, "description": "Optional ascension tier 0..=20 (default 0)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "simulate_pvpve_raccoon_betrayal",
            description: "Run ef_pvpve_betrayal_engine::simulate_pvpve_raccoon_betrayal(seed) across a 4-player Co-Op raid culminating in Trashy Raccoon betrayal, bounty escrow, terminal settlement, and strict economy conservation.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "seed": { "type": "integer", "minimum": 0, "description": "Deterministic 64-bit raid seed selecting betrayer seat, heist pct, and outcome branch (default 0)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "evaluate_meta_progression",
            description: "Run ef_meta_progression::evaluate_meta_progression_showcase() verifying ranked ladder updates into Mythic, Ascension progression, cosmetic unlock, wildcard rewards, and tamper-evident v2 save round-trip.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "verify_daily_challenge_seed",
            description: "Run ef_roguelike_run_engine::verify_daily_challenge_seed(seed_key, action_log) verifying deterministic FNV-1a replay digest, score computation, and causal action-log validity.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "seed_key": { "type": "string", "description": "Daily or weekly challenge seed key (default 'daily:2026-12-25')." },
                    "actions": { "type": "array", "description": "Optional ChallengeAction log array to verify instead of the canonical 4-action showcase log." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "compile_universal_card_batch",
            description: "Drive ef_mtg_card_factory across the 12 mechanic binding families (or an optional custom CardBlueprintInput array), returning deterministic coverage metrics, CR citations, prioritized outlier worklist, and engine binding health.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "cards": { "type": "array", "description": "Optional CardBlueprintInput array to compile instead of the canonical 12-family showcase batch." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "plan_viewport_render_graph",
            description: "Drive ef_render_viewport_plan for Desktop hardware RT, Mobile hybrid RT, and Browser WebGPU PBR targets (including the anisotropic stockings/fishnets optical pass validation), returning DAG and frame/VRAM budget summary JSON.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "target": {
                        "type": "string",
                        "enum": ["all", "desktop", "mobile", "webgpu", "desktop_hardware_rt", "mobile_hybrid_rt", "browser_webgpu_pbr"],
                        "description": "Platform render target to plan (default 'all')."
                    },
                    "width": { "type": "integer", "minimum": 64, "description": "Optional viewport width in pixels for single-target planning." },
                    "height": { "type": "integer", "minimum": 64, "description": "Optional viewport height in pixels for single-target planning." },
                    "hero_3d_count": { "type": "integer", "minimum": 0, "description": "Optional active 3D hero rig count for single-target planning." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_extended_qa_soak",
            description: "Drive ef_qa_corpus_extended::run_extended_qa_soak(seed) across all 11 cross-subsystem QA soak axes and return the deterministic soak report JSON.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "seed": { "type": "integer", "minimum": 0, "description": "Deterministic 64-bit soak seed (default 20261225)." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_release_readiness_scorecard",
            description: "Run ef_qa_corpus_extended::compute_release_readiness_scorecard on an extended QA soak run (or an optional supplied ExtendedQaSoakReport) and return the fail-closed release readiness scorecard JSON.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "seed": { "type": "integer", "minimum": 0, "description": "Deterministic 64-bit soak seed used when 'report' is omitted (default 20261225)." },
                    "report": { "type": "object", "description": "Optional ExtendedQaSoakReport JSON object to score directly instead of executing a fresh soak run." }
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "build_wgpu_pass_descriptors",
            description: "Drive ef-viewport-wgpu-bridge::build_wgpu_pass_descriptors_showcase() and validate compiled Desktop/Mobile/Browser pass descriptors, WebGPU resource compatibility, and 48-byte 16-byte-aligned hosiery uniform blocks.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_multi_set_ingest_plan",
            description: "Drive ef-set-ingest-cli::run_multi_set_ingest_showcase() and verify resumable checkpoint completion, monotonic coverage ratchet enforcement, and zero-duplicate LFS OID deduplication.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "simulate_spectator_broadcast",
            description: "Drive ef-spectator-broadcast-ui::simulate_spectator_broadcast_showcase() and verify strict delay-gated caster hand reveal, zero live hidden-zone leakage, exact 10_000 bps integer win-probability curves, and chronological clip bookmark reel export.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g25_platform_readiness",
            description: "Aggregate G25 pass-descriptor bridge, resumable multi-set ingest, and delayed spectator broadcast invariants into one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_live_client_loop",
            description: "Drive ef-live-client-loop::run_live_client_loop_showcase() and verify all 10 client screens, pause/resume/reconnect lifecycle guards, mode smoke checks, and replay determinism.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_stage3d_theater_player",
            description: "Drive ef-stage3d-theater-player::run_stage3d_theater_showcase() and verify synchronized act playback, visemes, camera shots, Spoiler Firewall safety, commercial audio licensing gate, and 0 ms SkipInstant blocking.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_commander_ai_playtest",
            description: "Drive ef-commander-ai-playtest::run_commander_ai_playtest_showcase() and verify 24-pod seeded 4-player Commander AI fairness, exact 10_000 bps win-rate conservation, CR 104.4b loop-guard reporting, zero hidden-zone leaks, and replay determinism.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g26_playable_vertical_readiness",
            description: "Aggregate G26 live client loop, Stage3D theater player, and 4-player Commander AI playtest invariants into one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "audit_hsr_planar_expansion",
            description: "Drive ef-hsr-planar-expansion::run_hsr_planar_expansion_showcase() and verify +60 cards across BLB/XZA/AMC/AEC, 416 combined unique IDs, Spoiler Firewall cleanliness, zero stub outliers, and factory health.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_net_session_sync",
            description: "Drive ef-net-session-sync::run_net_session_sync_showcase() and verify monotonic sequence numbers, per-seat hidden-zone redaction, reconnect catch-up, desync auto-recovery, and delayed spectator gating.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_arena_telemetry_hud",
            description: "Drive ef-arena-telemetry-hud::run_arena_telemetry_hud_showcase() and verify 5 color-vision profiles, WCAG contrast >= 450 (AAA >= 700 for HighContrast), unique shape glyphs, 1,000-token LOD draw-call budget, and hesitation hints.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g27_expansion_sync_hud_readiness",
            description: "Aggregate G27 HSR planar expansion, authoritative net session sync, and Arena telemetry HUD invariants into one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "verify_gpu_arena_lifecycle",
            description: "Drive ef-gpu-arena-verifier::run_gpu_arena_verifier_showcase() and verify multi-platform VRAM tier caps, 48 B / 16 B-aligned hosiery uniforms, byte conservation, and 300-frame zero-leak soak stability.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_formal_invariant_suite",
            description: "Drive ef-formal-proofs::run_formal_proofs_showcase() and verify all 10 deterministic engine, network redaction, and UI state invariant models alongside Kani harness metadata.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_loom_concurrency_audit",
            description: "Drive ef-loom-concurrency::run_loom_concurrency_showcase() and verify GPU handoff, network command queue, asset residency, and UI mode arbiter concurrency invariants with zero unsafe blocks.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_proof_ratchet_summary",
            description: "Report verified proof counts across all 5 provers (17 Kani harnesses, 24 Verus proof fns / 49 VCs, 10 Loom models / 5 async, 17 Lean 4.35 theorems, Miri Tree Borrows + Strict Provenance, 0 escapes) validated against formal ratchet baselines.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g28_formal_verification_readiness",
            description: "Aggregate G28 GPU arena lifecycle verifier, formal engine/net/UI invariant suite, Loom async concurrency audit, and proof-ratchet summary into one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "validate_all_wgsl_shaders",
            description: "Drive ef-shader-lab::run_shader_lab_showcase() validating all 9 naga-checked WGSL shaders across WGSL/SPIR-V/MSL backends plus 48 B HosieryUniformBlock and 64 B UnifiedPathReservoir ABI layouts.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "inspect_bevy_render_graph",
            description: "Drive ef-bevy-renderer::run_bevy_renderer_showcase() verifying the 6-node Bevy 0.20.1 RenderGraph, double-buffer zero-growth extraction, 300-frame profiler, RTXDI 3.0 ReconnectionMode::Footprint, and DLSS-RR auto-decorrelation.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_offscreen_gpu_capture",
            description: "Drive ef-gpu-offscreen::run_gpu_offscreen_showcase() across the 4 canonical 512x512 optical scenes on a live GPU adapter (or clean CPU/WebGPU fallback) with 0 leaked staging arena bytes.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g29_renderer_readiness",
            description: "Aggregate G29 shader lab, Bevy 0.20.1 render-graph/RTXDI 3.0, and offscreen GPU capture invariants into one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "evaluate_dvsm_view_synthesis",
            description: "Evaluate TTB-DVSM O(1) fast-weight MLP novel-view synthesis while enforcing the strict zero-KV-cache invariant (kv_cache_bytes == 0), finite bounded radiance, and deterministic per-ray FLOPs.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "build_diffusion_relight_manifest",
            description: "Build and validate a DiffusionRenderer offline inverse G-buffer (5 channels) and 4-preset forward relighting manifest (BelobogTwilight, PenaconyNeon, XianzhouLantern, BossPhaseEnrage).",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "audit_lss_and_coop_vec_brdf",
            description: "Audit Linear Swept Sphere (LSS) hair and hosiery-cord ray intersection primitives, 8-wide coop-vec neural BRDF MLP bounds across all 4 fiber archetypes, and multi-layer reservoir splat disocclusion thresholds.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g30_neural_frontier_readiness",
            description: "Drive ef-neural-render-frontier::run_neural_frontier_showcase() and aggregate G30 DVSM, DiffusionRenderer, LSS, coop-vec BRDF, and multi-layer reservoir splatting invariants into one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "build_meshlet_dag_and_lod_cut",
            description: "Build a hierarchical meshlet DAG (64-128 tris/cluster, monotonic error, bounding spheres, normal cones) and select a deterministic <= 1.0 px SSE gap-free LOD cut with frustum and backface normal-cone culling.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "audit_skinned_meshlet_pool",
            description: "Build a skinned meshlet assembly (bounded bone palettes, conservative animation-envelope bounds) and audit a 64 KB demand-paged cluster residency pool backed by ef-gpu-arena-verifier.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "plan_virtual_texture_streaming",
            description: "Plan GPU-driven virtual texturing (16x anisotropic border >= 4 px, sparse page table, feedback decode), enforce per-frame upload caps (<= 4 MiB Desktop, <= 1.5 MiB Mobile/WebGPU), and audit fence-pinned LRU eviction plus OfflinePackArchive checksums.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g31_vgeom_streaming_readiness",
            description: "Drive ef-virtual-geometry::run_virtual_geometry_showcase() and ef-asset-streaming::run_asset_streaming_showcase() to emit one deterministic G31 virtual-geometry and asset-streaming readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "evaluate_solari_lighting_policy",
            description: "Evaluate Solari 0.20 ReSTIR policy selection (OffWithDlssRr45 default vs UnifiedOptIn / DisabledMobileWebGpu), dielectric specular-lobe boost, primary-vertex roughness gating, viewport-plan mappings, and hard-banned spatial radius halving.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "audit_solari_dual_tlas_and_psr",
            description: "Run the DualTlasArena 60-frame zero-leak ping-pong audit (with overflow rejection and upstream hook descriptors) and validate extended PSR routing across metal, dielectric, holographic card foil, and all HosieryPreset weaves.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "plan_envmap_cdf_and_vrpt_clusters",
            description: "Build normalized hierarchical 2D CDF EnvironmentMapLight NEE tables over upstream bevy::light presets for all 4 HSR planetary arenas and allocate an exact-conserved VRPT ray budget coupled to visible skinned meshlet clusters.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g32_solari_lighting_readiness",
            description: "Drive ef-solari-lighting::run_solari_lighting_showcase() and aggregate policy, dual-TLAS/PSR, and envmap-CDF/VRPT checks into one deterministic G32 Solari lighting readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "verify_ecs_schedule_soundness",
            description: "Drive ef-ecs-verifier static concurrent and residual dirty-set conflict detection plus wave partitioning across the 6-stage EfRenderGraph and 10-screen ef-live-client-loop schedules.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "simulate_gpu_ecs_swarm_soak",
            description: "Drive ef-gpu-ecs-swarms 120-frame 1,024-token + 2,048-VFX SoA ping-pong compaction soak verifying determinism, sync barriers, skipped dispatches, CPU overhead under 5%, and zero arena leaks.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "audit_gpu_ecs_framestat_ring",
            description: "Audit the 48-byte 16-byte-aligned FrameStatGpu ring buffer (LE round-trip, wrap-around chronological bulk read-back) and ef-gpu-arena-verifier exact byte-conservation zero-leak audit.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g33_formal_ecs_swarms_readiness",
            description: "Drive ef_ecs_verifier::run_ecs_verifier_showcase() and ef_gpu_ecs_swarms::run_gpu_ecs_swarm_showcase() into one deterministic G33 formal ECS and GPU swarms readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "audit_mtg_full_rules_parity",
            description: "Drive ef-mtg-full-rules-audit across CR 613 layers 1-7d, CR 614-616 replacement/prevention ordering, CR 727 recursive subgames, CR 104.4b loop guard, and 112 deterministic tournament and 4-6 player Commander fixtures.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_playable_arena_vertical_slice",
            description: "Drive ef-arena-playable-slice covering onboarding, tutorial hand-holding, live match table, victory/rematch loop, 1,000-token GPU swarm clarity across 5 WCAG profiles, and static/runtime Bevy ECS schedule soundness verification.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "audit_hsr_story_campaign_complete",
            description: "Drive ef-hsr-story-campaign-complete verifying all 7 Main Books and 16 Novellas (51 stage-play acts), 416 unique planar cards, strict early-volume Spoiler Firewall, replayability, 0 ms skip latency, and fail-closed Commercial voice licensing.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g34_full_rules_and_campaign_readiness",
            description: "Run all three G34 showcase audits (full MTG rules parity, playable arena vertical slice, and complete HSR story campaign) and return one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_playable_shell_showcase",
            description: "Drive ef-playable-shell verifying SaveProfileV1 atomic backup recovery, fail-closed payload/schema checks, keyboard parity, 0 ms instant skip, Desktop and Mobile/WebGPU streaming budgets, Spoiler Firewall archive blocking, and all 6 launcher modes.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "verify_exact_replacement_dag",
            description: "Verify the exact CR 616 replacement DAG solver in ef-mtg-subgames for Doubling Season + Hardened Scales across amount=3 (8 max / 7 min) and amount=1 (4 max / 3 min) with deterministic rule application ordering.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "audit_g35_formal_expansion",
            description: "Verify the G35 formal verification expansion counts across ef-formal-proofs (KANI_HARNESS_COUNT == 15) and ef-loom-concurrency (LOOM_MODEL_COUNT == 12, LOOM_ASYNC_FUTURE_COUNT == 7) with zero unsafe blocks.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g35_clap_shell_and_exact_dag_readiness",
            description: "Run all three G35 showcase checks (playable shell, exact CR 616 replacement DAG solver, and expanded Kani/Loom formal counts) and return one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_interactive_duel_showcase",
            description: "Drive ef-interactive-duel across all 6 play modes verifying scripted playthroughs, guidance toggling, replay determinism, and checksummed SaveProfileV1 round-trips.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_live_window_bridge_showcase",
            description: "Drive ef-live-window-bridge for 6 headless Bevy 0.20.1 ticks verifying AccessKit HUD tree snapshots, all 5 input device families, 0 ms instant skip, Tabletop3dRuntimePlugin, and EfRendererPlugin.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "audit_gpu_offscreen_6_scenes",
            description: "Run and audit all 6 ef-gpu-offscreen scenes (4 canonical optical captures, Scene 5 1,024-entity GPU-ECS swarm compute + 48 B FrameStatGpu, and Scene 6 512x512 hosiery/foil PSR) with zero leaked bytes; safe on headless CI without a GPU adapter.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g36_interactive_playable_and_gpu_compute_readiness",
            description: "Run all three G36 checks (interactive 6-mode duel showcase, live Bevy 0.20.1 window bridge showcase, and 6-scene GPU offscreen compute & hosiery PSR audit) and return one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_net_transport_showcase",
            description: "Drive ef-net-transport across the framed 4-player Commander loop, 4-player PvPvE Trashy Raccoon betrayal loop, reconnect delta catch-up, and multi-seed SplitMix64 chaos soak verifying zero hidden-info leaks and exact state-digest parity.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_audio_playback_bridge_showcase",
            description: "Drive ef-audio-playback-bridge offline over embedded HOYO-MiX & Voicebox manifests verifying equal-power Phase 1->2 crossfade, -6.0 dB ducking, 288,044 B 24 kHz stereo RIFF/WAV export, and fail-closed Commercial voice fallback to Aha.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "audit_formal_ratchet_3",
            description: "Audit Formal Proof Ratchet III counts across ef-formal-proofs (19 Kani harnesses / 26 workspace total), Verus (44 proof fns / 72 VCs across 6 modules), and Lean 4.35.0 (67 theorems across 3 modules) with zero escapes.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g37_multiplayer_audio_fv3_readiness",
            description: "Run all three G37 checks (ef-net-transport showcase, ef-audio-playback-bridge showcase, and Formal Proof Ratchet III audit) and return one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_28k_catalog_audit_showcase",
            description: "Drive ef-mtg-catalog-scale across 28,000 streamed cards, all 23 official MTG layouts, and all 12 mechanic families, verifying deterministic chunk digests and the monotonic formal/mtg-catalog-ratchet.json coverage floor.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_release_packager_showcase",
            description: "Drive ef-release-packager across Linux, macOS, Windows, and Wasm (/elysianfields) bundle manifests, FIPS 180-4 SHA-256 checksums, path-traversal guards, and CycloneDX 1.5 SPDX-allowlisted SBOM auditing.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_desktop_wasm_runner_showcase",
            description: "Drive ef-desktop-wasm-runner across all 5 desktop and Wasm (/elysianfields) launch profiles plus 5 fail-closed validation probes covering argv parsing, subpath traversal, resolution bounds, streaming upload caps, and 0 ms instant skip.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g38_catalog_packaging_runner_readiness",
            description: "Run all three G38 checks (ef-mtg-catalog-scale 28k audit, ef-release-packager 4-platform SBOM showcase, and ef-desktop-wasm-runner 5-profile showcase) and return one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_live_ai_director_showcase",
            description: "Drive ef-live-ai-director across all 5 difficulty tiers with bounded lookahead budgets, lethal detection, explainable decision traces, a live InteractiveSession Commander loop, and a 4-pod ef-commander-ai-playtest check.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_draft_sealed_showcase",
            description: "Drive ef-draft-sealed-engine across an 8-player Booster Draft (360 unique cards, L-R-L passing, wheeled cards, hate drafting, legal 40+ card decks), a 6-pack 90-card Sealed Pool, an HSR Planar Expansion draft, and MTG archetype pack collation.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_ranked_season_ops_showcase",
            description: "Drive ef-ranked-season-ops across Glicko-2 1v1 climbing, inactivity RD decay, 4p Commander zero-sum placements, promotion shields, idempotent rewards, soft season rollover, checksummed shell save sync, widening pod matchmaking, and offline telemetry rollups.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g39_ai_draft_ranked_readiness",
            description: "Run all three G39 checks (ef-live-ai-director showcase, ef-draft-sealed-engine showcase, and ef-ranked-season-ops showcase) and return one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_gpu_cloth_hair_showcase",
            description: "Drive ef-gpu-cloth-hair-compute Scenes 7 & 8 (16x16 XPBD cloth + 32x8 LSS hair compute over wgpu 30.0.2 on live GPU or graceful skipped_no_adapter CPU fallback on GPU-less CI runners) with strict naga 30.0.2 validation, zero NaN, and zero leaked arena bytes.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_studio_cli_bridge_showcase",
            description: "Drive ef-studio-cli-bridge across all 7 declarative clap 4.6 subcommands and 7 bridged studio crates with signed workflow manifest verification, VFX 0 ms skip checks, and fail-closed Commercial audio licensing gate.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g40_formal_ratchet_iv_summary",
            description: "Audit Formal Proof Ratchet IV (kani >= 30, verus >= 54 / 88 VCs, lean >= 84, zero escapes) across formal/proof-ratchet.json, ef-formal-proofs, ef-gpu-arena-verifier, formal/verus, and formal/lean.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g40_cloth_studio_fv4_readiness",
            description: "Run all three G40 checks (GPU cloth/hair Scenes 7 & 8 showcase, Asset Studio CLI bridge workflow showcase, and Formal Proof Ratchet IV summary) and return one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_deck_harvester_showcase",
            description: "Run ef-commander-deck-harvester offline across Moxfield v2/v3, Archidekt, EDHREC average decks, and Commander Spellbook combo linking, bridging all 4 validated 100-card decks into ef-mtg-deckbuilder with SHA-256 provenance digests.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_xmage_log_oracle_showcase",
            description: "Run ef-xmage-log-oracle offline across XMage Java DSL tests (transpiled into ef-mtg-scenario-dsl) and Card-Forge / MTGO / Cockatrice game logs, verifying cross-log parity and first-divergence detection.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_full_card_commander_corpus_showcase",
            description: "Run ef-commander-full-corpus to cover 28,000/28,000 unique cards in legal 4-player Commander pods with zero legality violations, 364/364 pairwise t=2 interaction coverage, and monotonic formal/commander-corpus-ratchet.json evaluation.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g41_commander_corpus_readiness",
            description: "Run all three G41 checks (Commander deck harvester showcase, XMage/log differential oracle showcase, and 28k+ full-card Commander set-cover & pairwise t=2 corpus showcase) and return one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_multiplayer_pod_server_showcase",
            description: "Run ef-multiplayer-pod-server offline across concurrent 4-player and 6-player Commander pods, verifying Fischer clocks, constant-time resume tokens, reconnect catch-up/grace expiry, timeout auto-pass/elimination, politics/duel bridging, and zero hidden-info leaks.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_spatial_audio_director_showcase",
            description: "Run ef-spatial-audio-director offline under DistributionProfile::Commercial, verifying 3D VBAP 5.1 surround + Woodworth ITD panning, -6.0 dB dialogue ducking, equal-power boss-phase crossfade, 24 kHz stereo WAV export, zero clipped/NaN samples, and Aha narrator fallback.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_replay_theater_showcase",
            description: "Run ef-replay-theater-format offline over an EFRP ReplayArchiveV1 container, verifying binary round-trip, corruption and schema-version rejection, O(log K) keyframe seek parity across all ticks, view-scoped redaction, commentary markers, and highlight reel export.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g42_pod_audio_replay_readiness",
            description: "Run all three G42 checks (multiplayer pod server showcase, 3D spatial audio director showcase, and replay theater format showcase) and return one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_gpu_pathtrace_tabletop_showcase",
            description: "Run ef-gpu-pathtrace-tabletop Scenes 9 & 10 (path-traced beveled foil tabletop card & sheer/fishnet hosiery optics II over denier sweep) using a live Vulkan/wgpu adapter when present or graceful skipped_no_adapter CPU fallback, verifying parity, Solari PSR routing, zero NaN, and zero leaked arena bytes.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_upscaler_framegen_showcase",
            description: "Run ef-upscaler-framegen-bridge offline across Desktop RTX, Mobile hybrid, and Browser WebGPU profiles, verifying all 7 upscaler backends, Halton (2, 3) jitter schedules, hosiery reactive-mask protection, G32 Solari ReSTIR-off-by-default under DLSS-RR, zero KV-cache DVSM bridge, UI bypass, and VRAM/latency budgets.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_vrm_summon_rig_showcase",
            description: "Run ef-vrm-summon-rig-bridge offline across humanoid VRM summon bindings, spring-bone chains, collider capsules, 7 hosiery presets, 4 card-foil finishes, and entry/idle/attack/dismiss choreography, verifying zero NaN and 0 ms InstantTacticalSkip enforcement.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g43_pathtrace_upscaler_vrm_readiness",
            description: "Run all three G43 checks (RTX 4090 / CPU fallback Scenes 9 & 10 path-traced tabletop & hosiery optics II showcase, vendor-agnostic upscaler/frame-generation bridge showcase, and VRM summon rig/spring-bone/material bridge showcase) and return one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_oracle_rule_compiler_showcase",
            description: "Run ef-oracle-rule-compiler offline over the combined card-factory/Oracle/catalog-scale corpus and template showcase blueprints, returning typed IR compilation coverage, CR section counts, deterministic FNV-1a digest, and clean showcase status.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_commander_chaos_sim_showcase",
            description: "Run ef-commander-chaos-simulator offline across 1,000 deterministic SplitMix64-seeded multiplayer Commander pods (4p/5p Star/6p Grand Melee) covering 7 stress scenarios and 5 bridged workspace crates, verifying zero invariant violations and deterministic FNV-1a digests.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g44_formal_ratchet_v_summary",
            description: "Verify Formal Proof Ratchet V across ef-formal-proofs, ef-gpu-arena-verifier, formal/verus, formal/lean, and formal/proof-ratchet.json (kani>=34, verus>=66, lean>=105, zero proof escapes, monotonic baseline, and deterministic report digest).",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g44_oracle_chaos_fv5_readiness",
            description: "Run all three G44 checks (Oracle rule compiler showcase, 1,000-pod Commander chaos simulator showcase, and Formal Proof Ratchet V summary) and return one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_tabletop_hud_ux_showcase",
            description: "Run ef-tabletop-hud-ux offline across 1,024-token lossless grouping, auto-tapper preview/override/undo, LIFO stack/priority hints, ef-arena-telemetry-hud WCAG contrast, and ef-interactive-duel, verifying determinism.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_tutorial_campaign_coach_showcase",
            description: "Run ef-tutorial-campaign-coach offline across all 5 progressive lessons (20 steps), verifying 4-tier adaptive hint escalation, unlimited zero-punishment undo digest parity, mastery tracking, and SaveProfileV1 checksum sync.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_corpus_ingestor_bridge_showcase",
            description: "Run ef-corpus-ingestor-bridge offline across the 5-source SHA-256 bundle (MTGJSON, Moxfield, Archidekt, EDHREC, XMage), tamper/network rejection, monotonic snapshot diff guard, and bridged corpus metrics.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g45_hud_coach_corpus_readiness",
            description: "Run all three G45 checks (tabletop HUD UX showcase, tutorial campaign coach showcase, and offline corpus ingestor bridge showcase) and return one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_hsrmd_stage_compiler_showcase",
            description: "Run ef-hsrmd-stage-compiler offline across dual-format HSR-MD parsing, OmniVoice tags, boss phase transitions, Chapter-Indexed Spoiler Firewall positive/negative probes, Commercial voice fallback, 0 ms skip safety, and determinism.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_audiobook_cast_export_showcase",
            description: "Run ef-audiobook-cast-export offline emitting StudioSnapshotV1 under Commercial and NonCommercial profiles with locked Aha narrator UUID, pronunciation gap audit, HOYO-MiX StemTrack cues, FIPS 180-4 SHA-256 verification, and determinism.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_inscryption_genre_bridge_showcase",
            description: "Run ef-inscryption-genre-bridge offline across the 6-node genre matrix, preserved RunContext, 0 ms skip transitions, atomic rollback, snapshot restore, dormant ClinicMinigame isolation, and all 5 bridged crate showcases.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g46_hsrmd_audiobook_genre_readiness",
            description: "Run all three G46 checks (HSR-MD Stage3D compiler showcase, audiobook cast export showcase, and Inscryption genre bridge showcase) and return one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_holo_summon_director_showcase",
            description: "Run ef-holo-summon-director offline across all 5 summon tiers x 3 pace modes (Standard/Signature/Ultimate/BossPhase2/AeonEpiphany), validating safe-zone Catmull-Rom camera rails, clipping rejection, hitstop/particle budgets, Boss Phase 2 transformation, 0 ms instant tactical skip bit-exact board parity, and determinism.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_gpu_holo_summon_showcase",
            description: "Run ef-gpu-holo-summon-render Scene 11 (volumetric holographic summon silhouette, dual-layer sheer/fishnet hosiery anisotropy, and iridescent foil pedestal) over live Vulkan/wgpu 30.0.2 or graceful skipped_no_adapter CPU fallback, verifying CPU parity, zero NaN pixels, zero leaked arena bytes, and determinism.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_board_clarity_governor_showcase",
            description: "Run ef-board-clarity-governor offline across 1,024+ token swarm hitboxes, WCAG AA/AAA contrast halos over 5 color-vision profiles, 4-player stack/target arrow decluttering (<= 6 visible), summon-silhouette occlusion clamping, <= 600 ms combo-storm compression with 0 ms instant-skip parity, and upstream HUD/telemetry/GPU-swarm bridges.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g47_holo_summon_clarity_readiness",
            description: "Run all three G47 checks (holographic summon director showcase, GPU Scene 11 volumetric holographic summon showcase, and dynamic board clarity governor showcase) and return one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_recursive_subgame_showcase",
            description: "Run ef-recursive-subgame-engine offline across nested CR 727 depths 0..=4 with independent 4p Commander scopes, verifying fail-closed depth-5 rejection, sideboard wish boundaries, exact parent-state digest restoration, CR 727.4 rounded-up life-halving math, and determinism.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_layer_dependency_solver_showcase",
            description: "Run ef-layer-dependency-solver offline across all 15 canonical CR 613.1-613.11 / CR 613.8 judge stress fixture variants (Humility+Opalescence, Blood Moon+Urborg, Dress Down+Magus, Lattice+March, Painter+Grindstone, Dryad+Blood Moon, Yixlid+Humility+Auras, 3-way cycles), verifying cycle breaks, invariants, and determinism.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_commander_permutation_matrix_showcase",
            description: "Run ef-commander-permutation-matrix offline across all 12 wild-card axes (66 unordered / 132 ordered t=2 pairs + 24 targeted t=3 triples), XMage/Forge/MTGO differential oracle parity, live full-corpus & log-oracle bridges, monotonic permutation-corpus-ratchet.json enforcement, and determinism.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g48_recursive_layers_permutations_readiness",
            description: "Run all three G48 checks (CR 727 recursive subgame engine showcase, CR 613 layer dependency solver showcase, and cross-card wild-card Commander permutation matrix showcase) and return one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_divergent_universe_equations_showcase",
            description: "Run ef-divergent-universe-equations offline across all 12 Paths, 3-tier Equations, Curios, branching Occurrences, Ascension A0-A20 scaling, and SplitMix64 replay digest parity.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_currency_wars_market_showcase",
            description: "Run ef-currency-wars-market offline across interest tiers, shop odds levels 3-10, 9x1-to-1x3 cascade Star-Merge, Bronze/Silver/Gold faction Bonds, and 4-player blind auction settlement backed by a conserved zero-float integer GoldLedger.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_raccoon_betrayal_director_showcase",
            description: "Run ef-raccoon-betrayal-director offline across a featured 1v3 raid (CoOpRaid -> HeelTurnBetrayal -> FinalHeist audio progression, zero-leak redaction, conserved payouts) and the deterministic 200-raid fairness soak.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g49_divergent_currency_raccoon_readiness",
            description: "Run all three G49 checks (Divergent Universe 12-Path equations showcase, Currency Wars conserved market showcase, and Trashy Raccoon 1v3 betrayal director & 200-raid soak showcase) and return one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_formal_ratchet_vi_showcase",
            description: "Audit Formal Proof Ratchet VI (FV6) offline across Kani (38 workspace harnesses including FV6 subgame/betrayal proofs), Verus (76 proof fns), Lean 4 (123 theorems), Loom 0.7 (15 models / 10 async futures), zero proof escapes, and monotonic ratchet baselines.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_diff_triad_harness_showcase",
            description: "Run ef-diff-triad-harness offline across all three differential regression domains (render, gameplay, GUI/AccessKit) and emit a fail-closed deterministic JSON diff report and FNV-1a digest.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "run_live_release_gate_showcase",
            description: "Run ef-live-release-gate offline across monotonic surface counts, FV6 proof floors, 28,000-card Commander corpus and pairwise t=2 floors, 4-platform packaging SHA-256 and CycloneDX 1.5 SPDX SBOM verification, and Commercial voice licensing.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "check_g50_formal_triad_release_gate_readiness",
            description: "Run all three G50 checks (Formal Proof Ratchet VI summary, unified 3-domain differential triad harness, and end-to-end live release gate scorecard) and return one deterministic readiness JSON report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "decklist_import_report",
            description: "Run ef-decklist-import showcase across supported external Commander decklist formats and return format-detection and round-trip verification JSON.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "dedicated_server_report",
            description: "Run ef-commander-dedicated-server loopback showcase verifying multi-room hosting, Rule-0 hash sync, spectator redaction, reconnect catch-up, and replay determinism.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "worktree_orchestrator_report",
            description: "Return ef-swarm-worktree orchestrator showcase metadata, subcommands, safety invariants, and sample parallel wave specification.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "design_workbench_report",
            description: "Run ef-design-workbench showcase merging parallel custom card packs and emitting validation and deterministic balance analytics.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "card_renderer_and_explainer_report",
            description: "Run ef-card-renderer-core, ef-rich-card-text, and ef-mechanic-explainer showcases and emit combined layout, contrast, tooltip, and rejection-code telemetry.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "playable_modes_hub_report",
            description: "Run ef-hsr-story-mode-campaign, ef-divergent-roguelike-session, ef-pvpve-raccoon-mode, ef-commander-smart-bots, and ef-interactive-tutorial-flow showcases in one combined report.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
    ]
}
