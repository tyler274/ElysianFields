# Recursive Subgames, Layer Dependency Solver & Wild-Card Permutation Matrix

Authoritative engineering specification for Milestone **G48** (`DAB-1545` / `DAB-1546` / `DAB-1547`), uniting deep nested **CR 727** recursive subgames ([`ef-recursive-subgame-engine`](../../crates/ef-recursive-subgame-engine/src/lib.rs)), full **CR 613.1–613.11 / CR 613.8** continuous-effect dependency solving ([`ef-layer-dependency-solver`](../../crates/ef-layer-dependency-solver/src/lib.rs)), and the cross-card wild-card interaction permutation matrix (`t=2` complete + targeted `t=3` triples) with XMage/Forge/MTGO differential parity and a monotonic ratchet ([`ef-commander-permutation-matrix`](../../crates/ef-commander-permutation-matrix/src/lib.rs)).

Related specifications:

- [ARCHITECTURE.md](ARCHITECTURE.md)
- [FULL_CARD_COMMANDER_CORPUS_AND_LOG_ORACLES.md](FULL_CARD_COMMANDER_CORPUS_AND_LOG_ORACLES.md)
- [ORACLE_COMPILER_CHAOS_SIM_AND_FV5.md](ORACLE_COMPILER_CHAOS_SIM_AND_FV5.md)
- [PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md](PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md)
- [DIFFERENTIAL_TESTING_FRAMEWORK.md](DIFFERENTIAL_TESTING_FRAMEWORK.md)
- [TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md](TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md)
- [FORMAL_VERIFICATION_STANDARDS.md](FORMAL_VERIFICATION_STANDARDS.md)

---

## 1. Architecture Overview

All three G48 runtime crates are pure-Rust (`#![forbid(unsafe_code)]`), deterministic (FNV-1a 64-bit digests and `BTreeMap`/`BTreeSet` ordering), `serde`-serializable, `wasm32-unknown-unknown`-clean, and zero new external dependencies.

```mermaid
flowchart LR
    subgraph SUB["ef-recursive-subgame-engine (no unsafe, wasm32)"]
        STK["stack.rs\nRecursiveSubgameEngine\nCR 727 depth 0..=4"]
        STYP["types.rs\nCommanderScope, PlayerZones,\nSideboardCard &amp; Life Penalties"]
        SRPT["report.rs\nrun_recursive_subgame_showcase"]
    end

    subgraph LAY["ef-layer-dependency-solver (no unsafe, wasm32)"]
        DEP["dependency.rs\nCR 613.8 Dependency Graph\n&amp; Timestamp Cycle Breaks"]
        SLV["solver.rs\nsolve_layers (Layers 1..7e,\nCDAs first)"]
        LTYP["types.rs\nLayer, BoardState,\nContinuousEffect &amp; Filters"]
    end

    subgraph PERM["ef-commander-permutation-matrix (no unsafe, wasm32)"]
        AXES["axes.rs\n12 Wild-Card Axes,\n4 Politics Submodes &amp; Oracles"]
        GEN["generator.rs\n66/132 t=2 Complete Matrix\n&amp; 24 Targeted t=3 Triples"]
        ORC["oracle.rs\nXMage / Forge / MTGO\nFirst-Divergence Parity"]
        BRG["bridge.rs\nFull-Corpus &amp; Log-Oracle\nLive Bridges"]
        RAT["ratchet.rs\nMonotonic Ratchet Gate\n(permutation-corpus-ratchet.json)"]
        PRPT["report.rs\nrun_commander_permutation_matrix_showcase"]
    end

    subgraph ANCHORS["Existing Workspace Bridges"]
        CORP["ef-commander-full-corpus\n28k Cards / 57 Pods /\n364 Pairwise Pairs"]
        XMG["ef-xmage-log-oracle\nXMage DSL &amp; Forge / MTGO /\nCockatrice Logs"]
        CRAT["formal/commander-corpus-ratchet.json"]
        PRAT["formal/permutation-corpus-ratchet.json"]
    end

    STYP --> STK --> SRPT
    LTYP --> DEP --> SLV
    AXES --> GEN --> ORC --> PRPT
    CORP --> BRG
    CRAT --> CORP
    XMG --> BRG
    BRG --> PRPT
    PRAT --> RAT --> PRPT
```

---

## 2. Recursive Subgame Engine (`ef-recursive-subgame-engine`, `[G48.1]`)

[`ef-recursive-subgame-engine`](../../crates/ef-recursive-subgame-engine/src/lib.rs) enforces strict **CR 727** nesting boundaries across multiplayer Commander tables while guaranteeing bit-exact parent state suspension and restoration on unwind.

| Module | Key Exports | Core Guarantee |
| --- | --- | --- |
| [`error.rs`](../../crates/ef-recursive-subgame-engine/src/error.rs) | `SubgameEngineError` | Typed rejection for depth overflow (`> MAX_SUBGAME_DEPTH`), invalid unwind order, and illegal wish claims. |
| [`hash.rs`](../../crates/ef-recursive-subgame-engine/src/hash.rs) | `Fnv1a64`, `SplitMix64`, `FNV1A_64_OFFSET_BASIS`, `FNV1A_64_PRIME` | Deterministic hashing and seeded PRNG primitives without wall-clock entropy. |
| [`types.rs`](../../crates/ef-recursive-subgame-engine/src/types.rs) | `MAX_SUBGAME_DEPTH`, `COMMANDER_STARTING_LIFE`, `COMMANDER_TAX_PER_CAST`, `LETHAL_COMMANDER_DAMAGE`, `CommanderScope`, `DepthScope`, `PlayerZones`, `SideboardCard`, `StackFrameEntry`, `SubgameConfig`, `SubgameOutcome`, `SubgameUnwindReport`, `LossPenalty`, `apply_life_penalty`, `compute_life_loss` | Isolated per-depth 4-player Commander tax, commander damage ledger, graveyard/exile/hand/library zones, stack frames, sideboard wish boundary validation, and rounded-up CR 727.4 life-halving return math. |
| [`stack.rs`](../../crates/ef-recursive-subgame-engine/src/stack.rs) | `RecursiveSubgameEngine`, `SuspendedParentFrame` | Nested subgame stack supporting depths `0..=4`, rejecting depth `5`, isolating every seat scope per frame, and restoring exact parent-game state digests upon unwind (including draws and concessions). |
| [`report.rs`](../../crates/ef-recursive-subgame-engine/src/report.rs) | `HalvingCheckEntry`, `RecursiveSubgameShowcaseReport`, `run_recursive_subgame_showcase`, `run_recursive_subgame_showcase_json` | Deterministic JSON showcase API ready for `[G48.4]` MCP/CLI/app wiring. |

### 2.1 Key Invariants

- **Bounded Recursion**: Enforces `depth 0..=4` (`MAX_SUBGAME_DEPTH`); attempting to open depth `5` fails closed with `SubgameEngineError`.
- **Scope Isolation**: Each active subgame frame owns an independent `DepthScope` covering 4-player zones, stack entries, Commander tax, and lethal commander damage (`21`).
- **CR 727.4 Return Math**: Non-winners suffer rounded-up half-life loss via `compute_life_loss` / `apply_life_penalty`, handling even, odd, `1`, and `0` life edge cases cleanly without underflow.
- **Exact Parent Restoration**: `SuspendedParentFrame` snapshots guarantee bit-exact parent state digest equality before entry and after unwind.

---

## 3. Continuous-Effect & Dependency Solver (`ef-layer-dependency-solver`, `[G48.2]`)

[`ef-layer-dependency-solver`](../../crates/ef-layer-dependency-solver/src/lib.rs) implements the full **CR 613.1–613.11** layer pipeline (Layers `1` through `7e`) with **CR 613.8** dependency graph scheduling and deterministic timestamp cycle breaking.

| Module | Key Exports | Core Guarantee |
| --- | --- | --- |
| [`error.rs`](../../crates/ef-layer-dependency-solver/src/error.rs) | `LayerSolverError` | Typed rejection for duplicate effect/object IDs and serialization failures. |
| [`types.rs`](../../crates/ef-layer-dependency-solver/src/types.rs) | `Layer`, `Color`, `ColorSet`, `Zone`, `CounterKind`, `BASIC_LAND_TYPES`, `GameObject`, `PlayerState`, `GameRuleState`, `BoardState`, `ObjectFilter`, `BoardCondition`, `TextReplacement`, `EffectOperation`, `ContinuousEffect` | Complete typed representation of all 14 ordered layers/sublayers (`Layer1a`–`Layer7e` plus `Layer10Player`/`Layer11Rule`), CDA partitioning flags (`partitions_cda_first()`), CR citations, and board/object predicates. |
| [`dependency.rs`](../../crates/ef-layer-dependency-solver/src/dependency.rs) | `DependencyReason`, `DependencyEdge`, `CycleBreakRecord`, `DependencyGraph`, `effect_exists`, `affected_object_ids`, `evaluate_dependency`, `build_dependency_graph`, `pick_next_effect` | CR 613.8a semantic counterfactual dependency evaluation, Tarjan SCC detection, and CR 613.8b deterministic sink-SCC cycle breaking via `(timestamp, effect_id)`. |
| [`solver.rs`](../../crates/ef-layer-dependency-solver/src/solver.rs) | `AppliedStep`, `SkippedEffect`, `SolveResult`, `solve_layers`, `apply_effect`, `objects_share_color`, `board_matching_ids` | Full CR 613.1–613.11 pipeline with CR 613.2c copiable snapshots after Layer 1b, CR 613.3 CDA-first partitioning, CR 613.6 multi-layer persistence, CR 613.8c per-step re-evaluation, zero-toughness SBA output, and FNV-1a replay digest. |
| [`fixtures.rs`](../../crates/ef-layer-dependency-solver/src/fixtures.rs) | Canonical judge stress fixtures (`humility_and_opalescence`, `blood_moon_and_urborg`, `dress_down_and_magus_of_the_moon`, `mycosynth_lattice_and_march_of_the_machines`, `painters_servant_and_grindstone`, `dryad_and_blood_moon`, `yixlid_jailer_and_humility_auras`, `three_way_layer4_cycle`, `multi_layer_three_way_cycle_stress`) | Reusable stress fixtures verifying both timestamp orders, Layer 3->5 swaps, and multi-layer cycles. |
| [`report.rs`](../../crates/ef-layer-dependency-solver/src/report.rs) | `FixtureSummary`, `LayerDependencySolverReport`, `run_layer_dependency_solver_showcase`, `run_layer_dependency_solver_showcase_json` | Deterministic JSON showcase API covering 15 fixture variants (`all_invariants_passed: true`) for `[G48.4]` wiring. |

### 3.1 Canonical Judge Fixtures

The solver models and validates canonical multi-layer judge interactions including:

- **Humility + Opalescence** (both timestamp orders)
- **Blood Moon + Urborg, Tomb of Yawgmoth**
- **Dress Down + Magus of the Moon**
- **Mycosynth Lattice + March of the Machines**
- **Painter's Servant + color-hosing / Grindstone**
- **Dryad of the Ilysian Grove + Blood Moon**
- **Yixlid Jailer / Humility + ability-granting Auras**
- **Multi-layer 3-way dependency cycles** resolved deterministically via timestamp order

---

## 4. Wild-Card Permutation Matrix & Oracle Parity (`ef-commander-permutation-matrix`, `[G48.3]`)

[`ef-commander-permutation-matrix`](../../crates/ef-commander-permutation-matrix/src/lib.rs) generates a deterministic cross-card wild-card interaction matrix spanning all **12 rules axes**, executes differential parity verification across **XMage**, **Card-Forge**, and **MTGO/MORT**, bridges live into [`ef-commander-full-corpus`](../../crates/ef-commander-full-corpus/src/lib.rs) and [`ef-xmage-log-oracle`](../../crates/ef-xmage-log-oracle/src/lib.rs), and enforces the monotonic [`formal/permutation-corpus-ratchet.json`](../../formal/permutation-corpus-ratchet.json) contract.

| Module | Key Exports | Core Guarantee |
| --- | --- | --- |
| [`error.rs`](../../crates/ef-commander-permutation-matrix/src/error.rs) | `PermutationMatrixError` | Typed failures for JSON parsing, invalid ratchets, ratchet regressions, invalid cases, and bridge anchor mismatches. |
| [`axes.rs`](../../crates/ef-commander-permutation-matrix/src/axes.rs) | `MechanicAxis`, `PoliticsSubmode`, `SeatRotation`, `OracleEngine`, `BPS_SCALE`, `fnv1a_64`, `fnv1a_hex`, `ratio_bps` | Defines all 12 axes (`Copy`, `Blink`, `Mutate`, `Meld`, `Subgame`, `Replacement`, `LayerConflict`, `4p_politics`, `CommanderTax`, `AltCost`, `MorphManifest`, `Phasing`), all 4 political submodes (`Goad`, `Monarch`, `Initiative`, `Vote`), 4 seat rotations, and oracle engine identifiers. |
| [`generator.rs`](../../crates/ef-commander-permutation-matrix/src/generator.rs) | `UNORDERED_T2_PAIR_COUNT` (`66`), `ORDERED_T2_PAIR_COUNT` (`132`), `TARGETED_T3_TRIPLE_COUNT` (`24`), `generate_t2_matrix`, `generate_targeted_t3_triples`, `verify_t2_coverage`, `verify_t3_coverage`, `validate_pair_case`, `digest_t2_matrix`, `digest_t3_triples` | Generates every unordered pair `C(12, 2) = 66` and ordered timestamp/stack pair `12 × 11 = 132` at `10,000` bps completeness, plus `24` curated judge-call `t=3` triples spanning all 12 axes and all 4 political submodes. |
| [`oracle.rs`](../../crates/ef-commander-permutation-matrix/src/oracle.rs) | `OracleDivergenceKind`, `OracleDivergence`, `OracleSourceVerdict`, `CaseParityRecord`, `MatrixOracleParitySummary`, `compare_state_snapshots`, `verify_case_against_oracles`, `verify_matrix_oracle_parity`, `run_divergence_detection_self_test` | Evaluates `156 × 3 = 468` XMage/Forge/MTGO comparisons with `0` unverified mismatches (`10,000` bps parity) and proves live first-divergence detection on an injected MTGO life-total drift. |
| [`bridge.rs`](../../crates/ef-commander-permutation-matrix/src/bridge.rs) | `CorpusBridgeSummary`, `XmageOracleBridgeSummary`, `collect_corpus_bridge_summary`, `collect_xmage_oracle_bridge_summary`, `verify_bundled_cross_log_parity`, `verify_corpus_report_json`, `map_trace_source`, `divergence_kind_slug` | Live read-only bridge into `ef-commander-full-corpus` (`28,000` cards / `57` pods / `364` pairwise pairs) and `ef-xmage-log-oracle` (XMage DSL transpilation + Forge/MTGO/Cockatrice cross-log parity). |
| [`ratchet.rs`](../../crates/ef-commander-permutation-matrix/src/ratchet.rs) | `COMMITTED_PERMUTATION_RATCHET_JSON`, `PermutationCorpusRatchet`, `PermutationRatchetMetrics`, `PermutationRatchetCheckResult`, `load_committed_permutation_ratchet`, `parse_permutation_ratchet_json`, `evaluate_permutation_ratchet`, `enforce_permutation_ratchet` | Embeds and validates `formal/permutation-corpus-ratchet.json` fail-closed at compile time (`wasm32`-clean). |
| [`report.rs`](../../crates/ef-commander-permutation-matrix/src/report.rs) | `REPORT_SCHEMA_VERSION`, `CommanderPermutationMatrixReport`, `run_commander_permutation_matrix_showcase`, `run_commander_permutation_matrix_showcase_result`, `run_commander_permutation_matrix_showcase_json` | Deterministic JSON showcase API uniting `t=2`, `t=3`, oracle parity, live bridges, and ratchet status with FNV-1a digests and zero wall-clock fields. |

### 4.1 Twelve Wild-Card Mechanics Axes

| Index | Axis | Slug | Primary CR Anchor |
| --- | --- | --- | --- |
| `0` | `Copy` | `copy` | `CR 707` |
| `1` | `Blink` | `blink` | `CR 400.7` |
| `2` | `Mutate` | `mutate` | `CR 702.140` |
| `3` | `Meld` | `meld` | `CR 712` |
| `4` | `Subgame` | `subgame` | `CR 727` |
| `5` | `Replacement` | `replacement` | `CR 614` |
| `6` | `LayerConflict` | `layer_conflict` | `CR 613` |
| `7` | `Politics4p` | `4p_politics` | `CR 701.15/724/725/701.39` |
| `8` | `CommanderTax` | `commander_tax` | `CR 903.8` |
| `9` | `AltCost` | `alt_cost` | `CR 118.9` |
| `10` | `MorphManifest` | `morph_manifest` | `CR 708` |
| `11` | `Phasing` | `phasing` | `CR 702.26` |

### 4.2 Monotonic Ratchet (`formal/permutation-corpus-ratchet.json`)

Committed at [`formal/permutation-corpus-ratchet.json`](../../formal/permutation-corpus-ratchet.json) alongside [`formal/commander-corpus-ratchet.json`](../../formal/commander-corpus-ratchet.json):

```json
{
  "schema_version": 1,
  "axes_covered": 12,
  "unordered_t2_pairs_covered": 66,
  "ordered_t2_pairs_covered": 132,
  "targeted_t3_triples_covered": 24,
  "politics_submodes_covered": 4,
  "oracle_engines_verified": 3,
  "min_t2_coverage_bps": 10000,
  "min_t3_coverage_bps": 10000,
  "min_oracle_parity_bps": 10000,
  "max_unverified_mismatches": 0
}
```

Any drop in axis count, unordered/ordered `t=2` pair count, targeted `t=3` triple count, political submode count, oracle engine count, basis-point coverage floor, or any unverified mismatch (`> 0`) fails closed via `enforce_permutation_ratchet` with `PermutationMatrixError::RatchetRegression`.

---

## 5. Showcase APIs & Downstream `[G48.4]` Wiring

All three crates expose pure, `wasm32`-clean showcase functions with zero circular dependencies so `[G48.4]` can wire them directly into `ef-engine-mcp` and `ef-game-app`:

- `ef_recursive_subgame_engine::run_recursive_subgame_showcase()` / `run_recursive_subgame_showcase_json()`
- `ef_layer_dependency_solver::run_layer_dependency_solver_showcase()` / `run_layer_dependency_solver_showcase_json()`
- `ef_commander_permutation_matrix::run_commander_permutation_matrix_showcase()` / `run_commander_permutation_matrix_showcase_json()`

---

## 6. Verification Checklist

- Zero `unsafe` code (`#![forbid(unsafe_code)]`) across all three G48 crates
- Zero new external dependencies beyond the locked workspace manifest
- `wasm32-unknown-unknown` clean (`cargo clippy --offline -p ef-commander-permutation-matrix --target wasm32-unknown-unknown -- -D warnings`)
- Integration test suites across G48:
  - [`crates/ef-recursive-subgame-engine/tests/recursive_subgame_tests.rs`](../../crates/ef-recursive-subgame-engine/tests/recursive_subgame_tests.rs): `23` tests
  - [`crates/ef-layer-dependency-solver/tests/layer_solver_tests.rs`](../../crates/ef-layer-dependency-solver/tests/layer_solver_tests.rs): `26` tests
  - [`crates/ef-commander-permutation-matrix/tests/permutation_matrix.rs`](../../crates/ef-commander-permutation-matrix/tests/permutation_matrix.rs): `22` tests (covering `t=2` completeness at `10,000` bps, ordered stack reversal, targeted `t=3` spread across all 12 axes & 4 political submodes, XMage/Forge/MTGO parity, live corpus & log-oracle bridges, deliberate divergence detection, monotonic ratchet regression rejection, and deterministic digest replay)
- Relative markdown links verified (`0` broken) and zero hardcoded user-home paths
