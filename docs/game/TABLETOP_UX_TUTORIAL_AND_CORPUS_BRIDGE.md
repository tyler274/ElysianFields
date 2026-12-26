# Tabletop HUD UX, Guided Tutorial Coach, and Offline Corpus Bridge

Architecture, deterministic invariants, and offline verification specification uniting the three G45 headless crates:

- [`ef-tabletop-hud-ux`](../../crates/ef-tabletop-hud-ux/src/lib.rs) — Arena-grade board-clarity grouping (`1,000+` tokens), deterministic mana auto-tapper preview, stack/priority visualizer, and contextual hints for new players.
- [`ef-tutorial-campaign-coach`](../../crates/ef-tutorial-campaign-coach/src/lib.rs) — Five-lesson interactive onboarding curriculum with unlimited zero-punishment undo checkpoints, four-tier adaptive hint escalation, and mastery tracking.
- [`ef-corpus-ingestor-bridge`](../../crates/ef-corpus-ingestor-bridge/src/lib.rs) — Offline ingestor bridge sealing local MTGJSON, Moxfield, Archidekt, EDHREC, and XMage snapshots into deterministic FIPS 180-4 SHA-256 bundles with incremental diffing and fail-closed monotonic card-count guards.

All three crates enforce `#![forbid(unsafe_code)]`, require zero new external dependencies, stay strictly offline (`wasm32-unknown-unknown` clean), and emit reproducible JSON showcase reports.

Related specifications:

- [ARCHITECTURE.md](ARCHITECTURE.md)
- [ARENA_UX_AND_RULES_PARITY.md](ARENA_UX_AND_RULES_PARITY.md)
- [TUTORIAL_AND_ONBOARDING.md](TUTORIAL_AND_ONBOARDING.md)
- [INTERACTIVE_PLAYABLE_BUILD.md](INTERACTIVE_PLAYABLE_BUILD.md)
- [MTG_IMPORTER_AND_LFS_ASSETS.md](MTG_IMPORTER_AND_LFS_ASSETS.md)
- [RELEASE_PACKAGING_AND_28K_CATALOG.md](RELEASE_PACKAGING_AND_28K_CATALOG.md)
- [TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md](TOURNAMENT_CORPUS_AND_SCENARIO_DSL.md)

---

## 1. End-to-End Architecture

```mermaid
flowchart LR
    subgraph HUD["ef-tabletop-hud-ux (no unsafe, wasm32)"]
        GRP["grouping.rs\n1,000+ Token Stacks\n&amp; Sub-Buckets"]
        TAP["autotapper.rs\nDeterministic Tap Preview\n&amp; Pain/Utility Avoidance"]
        STK["stack_hints.rs\nStack/Priority Visualizer\n&amp; Contextual Hints"]
        HRPT["report.rs\nrun_tabletop_hud_ux_showcase"]
    end

    subgraph COACH["ef-tutorial-campaign-coach (no unsafe, wasm32)"]
        LSN["lessons.rs\n5 Progressive Lessons\n(Turn to HSR Paths)"]
        ENG["coach.rs\nUnlimited Undo &amp; 4-Tier\nAdaptive Hint Ladder"]
        CRPT["report.rs\nrun_tutorial_campaign_coach_showcase"]
    end

    subgraph INGEST["ef-corpus-ingestor-bridge (no unsafe, wasm32)"]
        BND["bundle.rs\nOfflineCorpusBundle\n5-Source SHA-256 Manifest"]
        DIF["diff.rs\nIncremental Diff &amp;\nMonotonic Card Guard"]
        IRPT["report.rs\nrun_corpus_ingestor_bridge_showcase"]
    end

    subgraph BASE["Existing Domain Crates"]
        UXBASE["ef-arena-table-ux /\nef-arena-telemetry-hud"]
        RULES["ef-mtg-rules /\nef-interactive-duel"]
        TUTBASE["ef-mtg-tutorial /\nef-story-campaign-ux /\nef-playable-shell"]
        CORPBASE["ef-mtg-catalog-scale /\nef-mtg-importer /\nef-mtg-bulk /\nef-mtg-corpus"]
    end

    UXBASE --> GRP
    UXBASE --> TAP
    RULES --> TAP
    RULES --> STK
    GRP --> HRPT
    TAP --> HRPT
    STK --> HRPT

    TUTBASE --> LSN
    RULES --> ENG
    LSN --> ENG
    ENG --> CRPT

    CORPBASE --> BND
    CORPBASE --> DIF
    CORPBASE --> IRPT
    BND --> IRPT
    DIF --> IRPT
```

---

## 2. Tabletop Board-Clarity HUD (`ef-tabletop-hud-ux`)

[`ef-tabletop-hud-ux`](../../crates/ef-tabletop-hud-ux/src/lib.rs) bridges [`ef-arena-table-ux`](../../crates/ef-arena-table-ux/src/lib.rs), [`ef-arena-telemetry-hud`](../../crates/ef-arena-telemetry-hud/src/lib.rs), [`ef-mtg-rules`](../../crates/ef-mtg-rules/src/lib.rs), and [`ef-interactive-duel`](../../crates/ef-interactive-duel/src/lib.rs) into a deterministic presentation snapshot that keeps complex Commander boards legible at a glance.

| Module | Primary Exports | Core Guarantee |
| --- | --- | --- |
| [`error.rs`](../../crates/ef-tabletop-hud-ux/src/error.rs) | `TabletopHudError` | Typed failure surface with zero panics on invalid input. |
| [`grouping.rs`](../../crates/ef-tabletop-hud-ux/src/grouping.rs) | `group_board_permanents`, `BoardGroupingResult`, `GroupedPermanentStack`, `BoardSubBucket`, `SubBucketState`, `CounterBucketSummary` | Collapses `1,000+` tokens and identical permanents into readable stacks split by tapped, summoning-sick, and counter sub-buckets while preserving every underlying permanent ID losslessly. |
| [`autotapper.rs`](../../crates/ef-tabletop-hud-ux/src/autotapper.rs) | `AutoTapPlanner`, `AutoTapPreview`, `ManaSourceKind`, `ManaSourceState`, `TapAssignment`, `format_mana_cost` | Deterministic mana tap preview honoring color requirements, dual/pain-land life-cost avoidance, utility-land preservation, and explicit player undo/override. |
| [`stack_hints.rs`](../../crates/ef-tabletop-hud-ux/src/stack_hints.rs) | `StackAndPriorityHud`, `StackVisualizerEntry`, `PriorityMarker`, `PriorityHudRequest`, `ContextualHint`, `HintGuidanceMode`, `build_stack_and_priority_hud`, `build_hud_from_interactive_session` | Ordered LIFO stack/priority entries, active-player and hold-priority markers, and contextual guidance hints tailored for new players. |
| [`report.rs`](../../crates/ef-tabletop-hud-ux/src/report.rs) | `SHOWCASE_TOKEN_COUNT`, `TabletopHudUxReport`, `run_tabletop_hud_ux_showcase`, `run_tabletop_hud_ux_showcase_json` | Reproducible JSON showcase covering dense token stacking, auto-tapper optimality, stack/priority ordering, and hint output. |

### 2.1 Lossless Readability Invariants

- **Zero Lost Permanent IDs**: Every permanent fed into `group_board_permanents` appears in exactly one `GroupedPermanentStack` and `BoardSubBucket`. Collapsing `1,000+` tokens reduces visual clutter without hiding mechanically distinct states (tapped vs. untapped, summoning-sick vs. ready, differing counter totals).
- **Predictable Auto-Tapper**: `AutoTapPlanner` evaluates candidate taps deterministically, preferring zero-life-loss basic/mana sources over pain lands and preserving non-trivial utility lands whenever legal alternatives satisfy the cost.
- **Deterministic Digesting**: Showcase snapshots carry a 64-bit FNV-1a digest computed over ordered string segments so repeated runs and replay diffs match bit-for-bit.

---

## 3. Guided Tutorial Campaign Coach (`ef-tutorial-campaign-coach`)

[`ef-tutorial-campaign-coach`](../../crates/ef-tutorial-campaign-coach/src/lib.rs) bridges [`ef-mtg-tutorial`](../../crates/ef-mtg-tutorial/src/lib.rs), [`ef-story-campaign-ux`](../../crates/ef-story-campaign-ux/src/lib.rs), [`ef-interactive-duel`](../../crates/ef-interactive-duel/src/lib.rs), and [`ef-playable-shell`](../../crates/ef-playable-shell/src/lib.rs) into a structured onboarding coach designed around gentle recovery and gradual mastery.

| Module | Primary Exports | Core Guarantee |
| --- | --- | --- |
| [`error.rs`](../../crates/ef-tutorial-campaign-coach/src/error.rs) | `TutorialCoachError` | Typed diagnostics for invalid lesson keys, out-of-order actions, or empty undo stacks. |
| [`lessons.rs`](../../crates/ef-tutorial-campaign-coach/src/lessons.rs) | `CoachLessonKind`, `CoachLesson`, `CoachStep`, `HintTier`, `AdaptiveHint`, `StepHintLadder`, `canonical_coach_lessons`, `coach_lesson`, `ordered_tutorial_curriculum` | Five progressive interactive lessons spanning Turn Structure, Stack & Priority, Combat & Keywords, Commander Tax & 21 Damage, and HSR Path Mechanics. |
| [`coach.rs`](../../crates/ef-tutorial-campaign-coach/src/coach.rs) | `TutorialCoachSession`, `CoachSessionSnapshot`, `CheckpointSummary`, `UndoOutcome`, `StepEvaluation`, `AutoDemoOutcome`, `LessonMastery`, `MasteryTier`, `CoachMasterySummary` | Deterministic step validation, unlimited zero-punishment undo checkpoints, four-tier adaptive hint escalation, and non-punitive mastery tracking. |
| [`report.rs`](../../crates/ef-tutorial-campaign-coach/src/report.rs) | `LessonShowcaseOutcome`, `TutorialCampaignCoachReport`, `run_tutorial_campaign_coach_showcase`, `run_tutorial_campaign_coach_showcase_json` | End-to-end deterministic report exercising all five lessons, undo restoration parity, and hint escalation. |

### 3.1 Adaptive Hint Escalation & Safe Recovery

Players never lose progress or get penalized for experimenting during onboarding:

1. **Hint Ladder (`HintTier`)**: Escalates smoothly through `Nudge -> Highlight -> Explain -> AutoDemonstrate` as hesitation or missteps occur.
2. **Unlimited Undo Checkpoints**: Every accepted step captures a deterministic snapshot so players can rewind arbitrarily far via `UndoOutcome` and restore exact session parity.
3. **Curriculum Continuity**: All five lessons execute against the same deterministic rules and interactive-duel abstractions used in live play rather than a simplified mock ruleset.

---

## 4. Offline Corpus Ingestor Bridge (`ef-corpus-ingestor-bridge`)

[`ef-corpus-ingestor-bridge`](../../crates/ef-corpus-ingestor-bridge/src/lib.rs) bridges [`ef-mtg-catalog-scale`](../../crates/ef-mtg-catalog-scale/src/lib.rs), [`ef-mtg-importer`](../../crates/ef-mtg-importer/src/lib.rs), [`ef-mtg-bulk`](../../crates/ef-mtg-bulk/src/lib.rs), and [`ef-mtg-corpus`](../../crates/ef-mtg-corpus/src/lib.rs) to seal local multi-source snapshots into reproducible, tamper-evident test bundles.

| Module | Primary Exports | Core Guarantee |
| --- | --- | --- |
| [`error.rs`](../../crates/ef-corpus-ingestor-bridge/src/error.rs) | `IngestorBridgeError` | Typed fail-closed errors for network URIs, duplicate/missing sources, malformed/mismatched SHA-256 digests, byte-length drift, source mismatches, and card-count regressions. |
| [`bundle.rs`](../../crates/ef-corpus-ingestor-bridge/src/bundle.rs) | `BUNDLE_SCHEMA_VERSION`, `SnapshotSource`, `LocalSnapshotInput`, `SnapshotManifestEntry`, `OfflineCorpusBundle`, `build_offline_bundle`, `verify_bundle_integrity`, `verify_complete_five_source_bundle`, `compute_bundle_sha256`, `validate_offline_locator`, `validate_sha256_hex`, `stream_mtgjson_atomic_card_count`, `parse_local_mtgjson_import` | Orders and seals MTGJSON, Moxfield, Archidekt, EDHREC, and XMage snapshots using `ef_mtg_importer::sha256_hex` with zero network calls. |
| [`diff.rs`](../../crates/ef-corpus-ingestor-bridge/src/diff.rs) | `SnapshotRecord`, `SnapshotState`, `ModifiedRecord`, `SnapshotDiffReport`, `BundleDeltaKind`, `SourceBundleDelta`, `diff_snapshots`, `enforce_monotonic_diff`, `diff_snapshots_monotonic`, `diff_bundle_manifests` | Incremental record-level diffing (`added`, `modified`, `removed`, `unchanged`) plus bundle-level source transition classification and fail-closed monotonic card-count enforcement. |
| [`report.rs`](../../crates/ef-corpus-ingestor-bridge/src/report.rs) | `BridgeVerificationGates`, `BridgedCrateMetrics`, `CorpusIngestorBridgeReport`, `run_corpus_ingestor_bridge_showcase`, `run_corpus_ingestor_bridge_showcase_json` | Deterministic end-to-end showcase uniting all four bridged crates with self-verifying tamper, network-URI, and regression rejection probes. |

### 4.1 Supported Offline Snapshot Sources

`SnapshotSource::ALL` defines a fixed canonical ordering so bundle hashes are invariant to input order:

1. `mtgjson` — MTGJSON v5 `AtomicCards.json` or set catalog snapshots streamed through `ef_mtg_catalog_scale::parse_atomic_cards_slice` and normalized via `ef_mtg_importer::parse_auto_detect`.
2. `moxfield` — Local Commander decklist export snapshots.
3. `archidekt` — Local Commander decklist export snapshots.
4. `edhrec` — Local commander synergy and staple aggregation snapshots.
5. `xmage` — Local rules/script/log differential oracle snapshots cross-referenced against `ef_mtg_corpus::all_judge_scenarios`.

### 4.2 Fail-Closed Safety Contracts

- **Offline-Only Locator Gate**: `validate_offline_locator` rejects empty locators and network URI schemes (`http://`, `https://`, `ftp://`, `ftps://`, `ws://`, `wss://`, `git://`, `ssh://`, `s3://`, `gs://`) before hashing or parsing begins.
- **FIPS 180-4 SHA-256 Sealing**: Every snapshot payload is hashed with `ef_mtg_importer::sha256_hex`. Both entry-level digests and the length-prefixed canonical `bundle_sha256` must match during `verify_bundle_integrity`; malformed uppercase or truncated digests fail closed with `DigestFormatInvalid`.
- **Monotonic Card-Count Guard**: `diff_snapshots_monotonic` fails closed with `IngestorBridgeError::MonotonicCardRegression` whenever `next_card_count < previous_card_count`, preventing silent corpus shrinkage during offline snapshot updates.
- **Committed Scale Ratchet Linkage**: The showcase reads the committed workspace target from [`mtg-catalog-ratchet.json`](../../formal/mtg-catalog-ratchet.json) via `ef_mtg_catalog_scale::load_committed_ratchet`, executes a bounded bulk campaign through `ef_mtg_bulk::run_bulk_atomic_campaign`, enforces `ef_mtg_bulk::enforce_ratchet`, and computes the corpus bridge fingerprint with `ef_mtg_corpus::fnv1a_64`.

---

## 5. Offline Verification Commands

All checks run strictly offline (`CARGO_NET_OFFLINE=true`) across both native and `wasm32-unknown-unknown` targets:

```bash
CARGO_NET_OFFLINE=true cargo fmt -p ef-tabletop-hud-ux -p ef-tutorial-campaign-coach -p ef-corpus-ingestor-bridge -- --check
CARGO_NET_OFFLINE=true cargo clippy -p ef-corpus-ingestor-bridge --all-targets --offline -- -D warnings
CARGO_NET_OFFLINE=true cargo clippy -p ef-corpus-ingestor-bridge --target wasm32-unknown-unknown --offline -- -D warnings
CARGO_NET_OFFLINE=true cargo test --offline -p ef-corpus-ingestor-bridge
```

Integration test suite coverage in [`corpus_ingestor_bridge_tests.rs`](../../crates/ef-corpus-ingestor-bridge/tests/corpus_ingestor_bridge_tests.rs) validates:

- Canonical 5-source bundle construction, ordering independence, and full integrity verification.
- Fail-closed rejection of tampered payloads, tampered bundle seals, byte-length drift, missing payloads, malformed hex digests, network URI schemes, empty inputs, and duplicate sources.
- Exact incremental diff tracking for added, modified, removed, and unchanged records alongside equal-count pass and regression fail-closed enforcement.
- Source-mismatch rejection and bundle-manifest transition classification.
- Direct bridging of `ef-mtg-catalog-scale` streaming, `ef-mtg-importer` parsing, `ef-mtg-bulk` campaign execution, and `ef-mtg-corpus` FNV-1a/Judge Scenario hooks.
- Bit-for-bit showcase determinism and `serde_json` round-trip fidelity.
