# Oracle Rule Compiler, 1,000-Pod Chaos Simulator & Formal Proof Ratchet V

Authoritative engineering specification for Milestone **G44** (`DAB-1527` / `DAB-1528` / `DAB-1529`), uniting deterministic Oracle-text compilation, a 1,000-pod headless multiplayer Commander chaos simulator, and **Formal Proof Ratchet V** across Lean 4.35, Verus, and Kani 0.68.0.

Related specifications: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md) · [`PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md`](./PLAYABLE_ARENA_AND_FULL_RULES_PARITY.md) · [`TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md`](./TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md) · [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md) · [`RELEASE_PACKAGING_AND_28K_CATALOG.md`](./RELEASE_PACKAGING_AND_28K_CATALOG.md)

---

## 1. Architecture Overview

All three G44 pillars are pure-Rust (`#![forbid(unsafe_code)]`), deterministic (FNV-1a 64-bit digests and `BTreeMap`/`BTreeSet` ordering), offline-verified, and free of external dependencies beyond the locked workspace manifest. Both runtime crates (`ef-oracle-rule-compiler` and `ef-commander-chaos-simulator`) are strictly `wasm32-unknown-unknown`-clean with zero wall-clock calls in library code.

```mermaid
flowchart LR
    subgraph Oracle["ef-oracle-rule-compiler"]
        TOK["compiler\nTokenizer & self-name normalization"]
        AST["ast\nTyped IR & CR citations"]
        AUD["audit\nCatalog-scale corpus audit"]
        OREP["report\nOracleRuleCompilerReport JSON"]
    end

    subgraph Chaos["ef-commander-chaos-simulator"]
        SIM["sim\n1,000-pod SplitMix64 runner\n(4p / 5p Star / 6p Grand Melee)"]
        INV["invariants\nCard, mana, stack, elim,\nloop, tax & damage checks"]
        CREP["report\nCommanderChaosSimReport\n+ 5-crate bridge check"]
    end

    subgraph Bridges["Verified Workspace Bridges"]
        TOUR["ef-mtg-tournament\n14-format specs & corpus"]
        FRA["ef-mtg-full-rules-audit\nCR 104.4b loop guard\n& CR 727 audit"]
        AIP["ef-commander-ai-playtest\n4p seeded fairness\n& bps conservation"]
        POL["ef-mtg-politics\nCR 724 Monarch, CR 701.15 Goad,\nCR 725 Undercity"]
        SUB["ef-mtg-subgames\nCR 727 depth cap\n& life-loss math"]
    end

    subgraph FV5["Formal Proof Ratchet V"]
        LEAN["Lean 4.35\nPodReplayAndCompilerBounds.lean\n(+21 theorems)"]
        VERUS["Verus\npod_replay_and_compiler_invariants.rs\n(+12 proof fns)"]
        KANI["Kani 0.68.0\npod_replay_compiler_proofs.rs\n(+4 harnesses)"]
        GATE["proof-ratchet.json\nZero escapes, monotonic"]
    end

    TOK --> AST --> AUD --> OREP
    SIM --> INV --> CREP

    TOUR --> SIM
    FRA --> SIM
    POL --> SIM
    SUB --> SIM
    TOUR --> CREP
    FRA --> CREP
    AIP --> CREP
    POL --> CREP
    SUB --> CREP

    AST -. "compile & CR bounds" .-> LEAN
    SIM -. "loop & lethal monotonicity" .-> LEAN
    INV -. "zone card conservation" .-> VERUS
    SIM -. "loop cap & clock bounds" .-> KANI

    LEAN --> GATE
    VERUS --> GATE
    KANI --> GATE
```

---

## 2. Deterministic Oracle Rule Compiler (`ef-oracle-rule-compiler`)

Located at [`crates/ef-oracle-rule-compiler/src/lib.rs`](../../crates/ef-oracle-rule-compiler/src/lib.rs), this crate compiles raw card Oracle text into typed, serializable intermediate representation (IR) anchored to [`MagicCompRules-20261106.txt`](../../assets/rules/MagicCompRules-20261106.txt). It bridges `ef-mtg-oracle`, `ef-mtg-cr`, `ef-mtg-mechanics`, `ef-mtg-card-factory`, and `ef-mtg-catalog-scale`.

| Module | Primary Symbols | Responsibility |
| --- | --- | --- |
| [`ast.rs`](../../crates/ef-oracle-rule-compiler/src/ast.rs) | `CompiledRule`, `CompiledCardRules`, `TriggerCondition`, `ActivatedCost`, `StaticLayerEffect`, `ReplacementTemplate`, `ModalChoice`, `XCostSpec`, `CrCitation`, `UnsupportedClause` | Typed IR for triggered, activated, CR 613 static layer, CR 614–616 replacement/prevention, modal, and X-cost clauses, plus explicit fallback diagnostics and CR citation checks. |
| [`compiler.rs`](../../crates/ef-oracle-rule-compiler/src/compiler.rs) | `tokenize_oracle_line`, `tokenize_oracle_line_strict`, `normalize_self_name`, `compile_card_rules`, `compile_oracle_card` | Deterministic self-name normalization (`CARDNAME_TOKEN`), lexical tokenization, and clause-level IR lowering without regular-expression backtracking or external crates. |
| [`audit.rs`](../../crates/ef-oracle-rule-compiler/src/audit.rs) | `BatchCompilationAudit`, `audit_blueprints`, `audit_catalog_chunks`, `audit_catalog_scale_corpus`, `combined_reference_corpus` | Batch coverage auditing over combined card-factory, Oracle, and catalog-scale reference corpora with basis-point accounting (`compiled_bps`, `partial_bps`, `fallback_bps`). |
| [`error.rs`](../../crates/ef-oracle-rule-compiler/src/error.rs) | `OracleCompilerError` | Typed error enum covering compilation and serialization failures. |
| [`report.rs`](../../crates/ef-oracle-rule-compiler/src/report.rs) | `OracleRuleCompilerReport`, `run_oracle_rule_compiler_showcase`, `run_oracle_rule_compiler_showcase_json`, `template_showcase_blueprints` | Representative template showcase (Planeswalker loyalty, X-cost instant, modal sorcery, replacement artifact) plus deterministic FNV-1a JSON emission. |

---

## 3. 1,000-Pod Headless Commander Chaos Simulator (`ef-commander-chaos-simulator`)

Located at [`crates/ef-commander-chaos-simulator/src/lib.rs`](../../crates/ef-commander-chaos-simulator/src/lib.rs), this crate stress-tests multiplayer Commander rules invariants across **1,000 deterministic SplitMix64-seeded pods** covering **4-player (`Commander4p`, 60%)**, **5-player Star (`Commander5pStar`, 25%)**, and **6-player Grand Melee (`Commander6pGrandMelee`, 15%)** tables.

### 3.1 Crate Modules

| Module | Primary Symbols | Responsibility |
| --- | --- | --- |
| [`error.rs`](../../crates/ef-commander-chaos-simulator/src/error.rs) | `ChaosSimError` | Typed error enum wrapping configuration validation, invariant violations, `RulesAuditError`, `PlaytestError`, `SubgameError`, politics bridge errors, and JSON errors. |
| [`sim.rs`](../../crates/ef-commander-chaos-simulator/src/sim.rs) | `ChaosSimConfig`, `ChaosScenario`, `PodState`, `PodResult`, `ChaosBatchMetrics`, `SplitMix64`, `run_chaos_simulation`, `simulate_chaos_pod`, `valid_goad_attack_targets` | Lightweight pure-Rust pod simulator running 1,000 pods across 7 stress scenarios with deterministic `SplitMix64` PRNG and FNV-1a 64-bit per-pod and batch digests. |
| [`invariants.rs`](../../crates/ef-commander-chaos-simulator/src/invariants.rs) | `InvariantKind`, `InvariantViolation`, `InvariantAuditSummary`, `check_pod_invariants` | Strict post-pod verifier enforcing zero card loss/duplication, zero negative mana, zero orphaned stack items, exact elimination ordering, bounded loops/subgames, exact commander tax, and commander damage sanity. |
| [`report.rs`](../../crates/ef-commander-chaos-simulator/src/report.rs) | `BridgedCratesSummary`, `CommanderChaosSimReport`, `verify_bridged_crates`, `run_commander_chaos_sim_showcase`, `run_commander_chaos_sim_showcase_json` | Combines the 1,000-pod simulation with deterministic live verification of all five bridged workspace crates and emits a reproducible JSON showcase report. |

### 3.2 Chaos Stress Scenarios & Comprehensive Rules Mapping

Every pod is deterministically assigned one of seven stress scenarios (`ChaosScenario::ALL`) so every edge condition is heavily exercised across the 1,000-pod sweep:

1. **`MandatoryLoopDraw` (CR 104.4b)** — Constructs repeating state-fingerprint traces and routes them through `ef_mtg_full_rules_audit::evaluate_mandatory_loop_guard`, confirming `DrawByLoop` terminates cleanly without exceeding `max_loop_steps`.
2. **`SimultaneousElimination` (CR 704.5a, CR 800.4a)** — Applies symmetric lethal drain removing 2+ seats in the same state-based action batch, recording exact `(turn, step, player_id)` elimination order and distinguishing all-out `SimultaneousDraw` from sole-survivor `WinnerDecided`.
3. **`CommanderDamageLethal` (CR 903.10a)** — Accumulates per-source commander combat damage against the threshold returned by `ef_mtg_tournament::format_spec` (`21` for 4p, 5p Star, and 6p Grand Melee), triggering `EliminationCause::LethalCommanderDamage`.
4. **`CommanderTaxDrift` (CR 903.8)** — Cycles commanders through `command_zone → battlefield → command_zone`, verifying `commander_tax == 2 * command_zone_casts` monotonically with zero drift.
5. **`PoliticsMonarchGoad` (CR 724, CR 701.15, CR 725)** — Drives Monarch crown transfers and end-step draws, Goad mandatory attack filtering (including fallback to goaders when all remaining opponents have goaded the creature), and Undercity dungeon progression via `ef_mtg_politics::UndercityRoom`.
6. **`RecursiveSubgameCap` (CR 727)** — Pushes nested subgame frames to `max_subgame_depth` (`3`), asserts overflow entry attempts are rejected, unwinds LIFO while applying `ef_mtg_subgames::compute_life_loss` (`HalveLifeRoundedUp`, `FixedLifeLoss`), restores parent commander tax/damage with zero bleed, and checks optional loop exits (`OptionalExitAvailable`).
7. **`CombinedChaos`** — Interleaves all six stress mechanisms inside a single chaotic pod with randomized SplitMix64 branching.

### 3.3 Strict Runtime Invariants

`check_pod_invariants` audits every single pod and classifies failures into eight typed `InvariantKind` variants:

- **`CardLoss` / `CardDuplication`** — Every registered `ObjectId` (7 cards per seat: 1 commander + 2 hand + 2 battlefield + 2 library) appears in **at most and exactly one** zone (`library`, `hand`, `battlefield`, `graveyard`, `command_zone`, `stack`, or `departed_exile` after CR 800.4a departure cleanup).
- **`NegativeMana`** — Every seat's mana pool stays `>= 0` across generation, checked spending, and CR 500.4 phase emptying.
- **`OrphanedStackItem`** — Every stack entry belongs to an active, known controller; non-loop pod terminations leave the stack empty.
- **`EliminationOrdering`** — Elimination records contain only valid departed players, have zero duplicates, are monotonically non-decreasing by `(turn, step, player_id)`, and match `alive == false` seat counts and any `winner_player_id`.
- **`UnboundedLoop`** — `loop_steps_executed <= max_loop_steps`, `turns_played <= max_turns_per_pod`, `max_subgame_depth_reached <= max_subgame_depth`, and `active_subgame_depth == 0` on pod exit.
- **`CommanderTaxDrift`** — `commander_tax == 2 * command_zone_casts` for every seat.
- **`CommanderDamageInvariant`** — Flags unexpected self-commander damage entries.

### 3.4 Five-Crate Bridge Verification

`verify_bridged_crates` confirms live compatibility across all five workspace dependencies:

| Bridged Crate | Live Verification Executed |
| --- | --- |
| `ef-mtg-tournament` | Reads `Commander4p`, `Commander5pStar`, and `Commander6pGrandMelee` specs (life, 21 threshold, CR 801 range of influence) and runs a 14-format corpus sweep (`games_per_format: 1`, `max_turns_per_game: 6`) confirming zero violations. |
| `ef-mtg-full-rules-audit` | Uses `evaluate_mandatory_loop_guard` and `DEFAULT_AUDIT_MAX_DEPTH` in the hot loop and verifies `run_subgames_audit()` passes all 10 CR 727 / CR 104.4b cases. |
| `ef-commander-ai-playtest` | Executes 4 seeded 4-player AI playtest pods confirming `all_checks_passed`, zero hidden-info leaks, and exact `TOTAL_BASIS_POINTS` (`10_000`) conservation. |
| `ef-mtg-politics` | Exercises live `MonarchState` combat steal and end-step draw, `GoadTracker` mandatory targeting fallback and expiry, and `InitiativeState` / `UndercityRoom` progression (`SecretEntrance → Forge`). |
| `ef-mtg-subgames` | Verifies `SubgameSession::new().current_depth() == 0` and exact `compute_life_loss` results for `HalveLifeRoundedUp`, `FixedLifeLoss`, and `None`. |

---

## 4. Formal Proof Ratchet V (`DAB-1529`)

Milestone G44 extends the zero-escape formal verification stack documented in [`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md) on top of the G40 baseline recorded in [`formal/proof-ratchet.json`](../../formal/proof-ratchet.json) (`kani_harnesses: 30`, `verus_proof_fns: 54`, `lean_theorems: 84`).

| Engine | New Artifact | Added Proof Items | Verified Properties |
| --- | --- | --- | --- |
| **Lean 4.35** (core `Init`) | [`PodReplayAndCompilerBounds.lean`](../../formal/lean/PodReplayAndCompilerBounds.lean) | **+21 theorems** (`84 → 105`) | Pod turn-clock non-negativity, antitonic ticking, increment ceiling, timeout monotonicity/absorption (`6`); replay keyframe seek bounds, empty-archive zero, idempotency, monotonicity, version monotonicity (`6`); audio gain clamp & symmetric peak-limiter safety/idempotency (`4`); chaos-sim loop-guard bound, trip-at-cap, commander damage monotonicity, lethal monotonicity, and exact threshold `21` (`5`). |
| **Verus** | [`pod_replay_and_compiler_invariants.rs`](../../formal/verus/pod_replay_and_compiler_invariants.rs) | **+12 proof fns** (`54 → 66`) | Spectator & player hidden-info non-interference and broadcast delay (`3`); reconnect-window monotonic expiration and seat preservation (`2`); replay seek bounds, monotonicity, and version monotonicity (`3`); spatial audio bus gain clamp and symmetric peak limiter (`2`); chaos-pod zone transfer card conservation, loop cap, and commander lethality (`2`). |
| **Kani 0.68.0** | [`pod_replay_compiler_proofs.rs`](../../crates/ef-formal-proofs/src/pod_replay_compiler_proofs.rs) | **+4 harnesses** (`30 → 34`) | Zero-assumption constructive bounded model checks: `verify_pod_chess_clock_bounds`, `verify_replay_keyframe_seek_bounds`, `verify_spatial_audio_limiter_clamp`, and `verify_chaos_sim_loop_cap_and_lethal_monotonicity`. |

All proof artifacts maintain **zero proof escapes**: no `sorry`, `axiom`, `admit(`, `assume(`, `#[verifier::external_body]`, `kani::assume`, `kani::any_where`, or `kani::stub`.

---

## 5. Offline Verification Commands

```bash
export PATH="$HOME/.rustup/toolchains/1.99.1-x86_64-unknown-linux-gnu/bin:$PATH"
export CARGO_NET_OFFLINE=true

# Oracle rule compiler checks
cargo fmt -p ef-oracle-rule-compiler -- --check
cargo clippy -p ef-oracle-rule-compiler --all-targets --offline -- -D warnings
cargo clippy -p ef-oracle-rule-compiler --target wasm32-unknown-unknown --offline -- -D warnings
cargo test --offline -p ef-oracle-rule-compiler

# 1,000-pod Commander chaos simulator checks (< 5s debug budget)
cargo fmt -p ef-commander-chaos-simulator -- --check
cargo clippy -p ef-commander-chaos-simulator --all-targets --offline -- -D warnings
cargo clippy -p ef-commander-chaos-simulator --target wasm32-unknown-unknown --offline -- -D warnings
cargo test --offline -p ef-commander-chaos-simulator -- --nocapture

# Formal proof ratchet gate
cargo fmt -p ef-formal-proofs -- --check
cargo clippy -p ef-formal-proofs --all-targets --offline -- -D warnings
cargo test --offline -p ef-formal-proofs
python3 scripts/check_proof_ratchet.py --json
```
