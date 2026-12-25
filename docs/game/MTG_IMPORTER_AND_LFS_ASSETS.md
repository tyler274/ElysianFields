# Universal MTG/HSR Set Importer, Swarm Rule Synthesis & Git-LFS Asset Packaging

Authoritative engineering specification for Elysian Fields' offline **MTG/HSR Set Importer (`ef-mtg-importer`)**, three-tier automated rule synthesizer, deterministic swarm rule-completion workflow, **Git-LFS** binary card asset packaging and pre-commit audit policy, and the **17-tool `ef-cli` / `ef-engine-mcp`** automation surface.

Companion specifications: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`CARD_ASSET_PRODUCTION.md`](./CARD_ASSET_PRODUCTION.md) · [`ASSET_TOOLING_AND_BEVY_STUDIO.md`](./ASSET_TOOLING_AND_BEVY_STUDIO.md) · [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md) · [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md) · [`HSR_PLANAR_SETS.md`](./HSR_PLANAR_SETS.md) · [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md) · [`STAGE3D_VTUBER_BRIDGE.md`](./STAGE3D_VTUBER_BRIDGE.md).

---

## 0. Architectural Scope & Headless Invariants

`ef-mtg-importer` bridges raw offline card-set exports (official MTG snapshots or custom HSR planar sets) directly into executable Rust rules modules, deterministic swarm worklists, and Git-LFS-verified asset upload manifests:

- **Offline-only clean-room boundary:** Zero network requests, zero live API calls, and zero external URLs at runtime or in generated code. All rules semantics derive exclusively from the local checked-in Comprehensive Rules (`assets/rules/MagicCompRules-20261106.txt`) indexed by `ef-mtg-cr`.
- **Zero-GPU pure-Rust headless crate:** `ef-mtg-importer`, `ef-mtg-cards`, `ef-mtg-oracle`, `ef-mtg-subgames`, `ef-hsr-sets`, `ef-card-assets`, `ef-cli`, and `ef-engine-mcp` compile strictly on CPU-only runners (`edition = "2024"`, `[lints] workspace = true`) with zero GPU, windowing, or audio-device dependencies.
- **Deterministic outputs:** Repeated runs on the same input payload and configuration produce byte-identical `NormalizedSetImport` structures, synthesized Rust modules, FNV-1a `worklist_hash` digests, and SHA-256 Git-LFS v1 pointer manifests.
- **Fail-closed hygiene:** Invalid JSON/schema shapes, path traversal segments (`..`, leading `/`, backslashes), unsupported layouts without explicit diagnostics, and untracked binary blobs exceeding `100 KiB` fail closed with typed errors rather than silently dropping data or bloating Git history.

```mermaid
flowchart TB
    subgraph In["Offline Import Inputs (Zero Network)"]
        MJSET["MTGJSON v5 Set\n(MtgJsonSet)"]
        MJATM["MTGJSON AtomicCards\n(MtgJsonAtomic)"]
        SCRY["Scryfall Card List\n(ScryfallList)"]
        CHSR["Custom HSR Planar Set\n(CustomHsrSet)"]
    end

    subgraph Imp["ef-mtg-importer (Headless Pure Rust)"]
        DETECT["parse_auto_detect\n-> NormalizedSetImport\n(RawImportCard / RawImportFace)"]
        SYNTH["synthesizer\nThree-Tier Rule Classifier\n& CR-Cited Diagnostics"]
        CODEGEN["codegen\nRust Module & Regression\nTest Emitter"]
        SWARM["swarm_assist\nDeterministic Lane Sharder\n(FNV-1a worklist_hash)"]
        LFS["lfs_pack\n.gitattributes Audit, SHA-256\nLFS v1 Pointers & 100 KiB Guard"]
    end

    subgraph Tiers["Three-Tier Rule Synthesis"]
        T1["AutoComplete\nOracleIr -> EffectNode AST\nReady-to-Compile Module"]
        T2["PartialAssist\nAuto Core + // SWARM_TODO\n+ CR-Cited SwarmRuleTask"]
        T3["ManualSwarmRequired\nBespoke Mechanic Packet\n+ Crate Hooks & Test Stub"]
    end

    subgraph Out["Workspace Outputs"]
        RUST["Generated Rust Modules\n& Unit/Regression Tests"]
        WL["SwarmWorklist JSON\n(Disjoint Worker Lanes)"]
        DIST["dist/card_assets/<set>/\n(gitignored build stage)"]
        ASSETS["assets/generated_cards/<set>/\n(Git-LFS tracked binaries\n+ lfs_upload_manifest.json)"]
    end

    MJSET --> DETECT
    MJATM --> DETECT
    SCRY --> DETECT
    CHSR --> DETECT
    DETECT --> SYNTH
    SYNTH --> T1
    SYNTH --> T2
    SYNTH --> T3
    T1 --> CODEGEN
    T2 --> CODEGEN
    T2 --> SWARM
    T3 --> SWARM
    CODEGEN --> RUST
    SWARM --> WL
    DIST --> LFS
    LFS --> ASSETS
```

---

## 1. Four Offline Import Formats (`ef-mtg-importer::formats`)

All upstream card-set sources are read strictly from local files or in-memory JSON payloads passed over CLI/MCP. `parse_auto_detect(raw_json: &str)` inspects structural discriminant fields deterministically (zero fuzzy heuristics or silent coercion) and normalizes every source into a single canonical intermediate model: `NormalizedSetImport`, `RawImportCard`, and `RawImportFace`.

### 1.1 Supported `ImportFormat` Matrix

| Format Variant | Discriminant Signals | Primary Use Case | Multi-Face / Layout Mapping |
| --- | --- | --- | --- |
| **`MtgJsonSet`** | Top-level `data.cards` array with set metadata (`data.code`, `data.name`, optional `data.releaseDate`) | Complete official MTG expansion snapshots (including collector numbers, rarities, printings, and tokens) | Groups multi-face entries sharing a card identity or `side` (`"a"` / `"b"`) into ordered `RawImportFace` lists paired to one `CardLayout` |
| **`MtgJsonAtomic`** | Top-level `data` map keyed by card name, each value an array of atomic print objects | Rules-only oracle ingestion without print/flavor duplication (pairs with `ef-mtg-oracle` coverage ratchet in [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md) §1.4) | Merges front/back atomic entries sharing `layout` (`transform`, `modal_dfc`, `split`, `adventure`, `meld`, etc.) into canonical `RawImportCard` faces |
| **`ScryfallList`** | Top-level JSON array of card objects, or list envelope `{ "object": "list", "data": [...] }` with `oracle_text` / `type_line` fields | Local offline dumps of curated cubes, custom lists, or Commander precons exported in Scryfall-compatible schema | Reads embedded `card_faces[]` directly into `RawImportFace` entries; preserves `mana_cost`, `power`, `toughness`, `loyalty`, `defense`, and `color_identity` per face |
| **`CustomHsrSet`** | Explicit `format: "custom_hsr_set"` or `set_code` + `cards[]` carrying HSR metadata (`path_identity`, `toughness_bar`, `ultimate`, `weakness_elements`, `hosiery_preset_key`) | Native fan-made HSR planar sets (`PEN`, `PEN2`, `HSS`, `JRL`, `XLU`, `AMP`, `PLN`) and custom Commander Draft expansions | Maps front/back faces and HSR asset descriptors cleanly while staying compatible with `ef-hsr-sets` and [`CARD_ASSET_PRODUCTION.md`](./CARD_ASSET_PRODUCTION.md) |

### 1.2 Auto-Detection Order (`parse_auto_detect`)

1. Parse input as strict `serde_json::Value` (reject trailing garbage or malformed UTF-8).
2. Inspect top-level discriminant keys in deterministic priority order:
   - `CustomHsrSet`: explicit `format == "custom_hsr_set"` or object with `set_code` + HSR-typed card descriptors.
   - `MtgJsonSet`: object containing `data` as an object with a `cards` array.
   - `MtgJsonAtomic`: object containing `data` as an object whose values are card-entry arrays (excluding the `cards` set wrapper).
   - `ScryfallList`: JSON array, or object with `object == "list"` and `data` array.
3. Dispatch to the matching strict parser (`parse_mtgjson_set`, `parse_mtgjson_atomic`, `parse_scryfall_list`, `parse_custom_hsr_set`).
4. Canonicalize output inside `NormalizedSetImport`:
   - Deduplicate or disambiguate colliding card identifiers deterministically.
   - Sort faces in canonical order (`front`, `back` / `left`, `right`).
   - Normalize self-references, strip empty whitespace runs, preserve raw `oracle_text` verbatim for diagnostics, and attach exact `source_format: ImportFormat`.

### 1.3 Canonical Normalization Schema

| Struct | Core Fields | Invariants |
| --- | --- | --- |
| **`NormalizedSetImport`** | `source_format`, `set_code`, `set_name`, `cards: Vec<RawImportCard>`, `warnings: Vec<String>` | Non-empty normalized `set_code`; deterministic card ordering by collector number then canonical name; zero silent drops |
| **`RawImportCard`** | `id`, `name`, `collector_number`, `layout: CardLayout`, `rarity`, `color_identity`, `keywords`, `faces: Vec<RawImportFace>`, `hsr_meta: Option<...>` | Exhaustive `CardLayout` classification aligned with `ef-mtg-oracle` (23 official layouts); `faces.len() >= 1`; zero wildcard fallbacks |
| **`RawImportFace`** | `name`, `mana_cost`, `type_line`, `oracle_text`, `power`, `toughness`, `loyalty`, `defense`, `colors`, `subtypes`, `flavor_text` | Raw `oracle_text` preserved unmodified for CR citation lookup and `SWARM_TODO` scaffolding |

---

## 2. Three-Tier Automated Rule Synthesis (`ef-mtg-importer::synthesizer`)

After normalization, each `RawImportCard` passes through `ef-mtg-oracle`'s `OracleIr` compiler and the `ef-mtg-importer::synthesizer` classifier. Rather than attempting brittle heuristic guesses on complex rules text, every card is deterministically sorted into **one of three explicit synthesis tiers**:

```mermaid
flowchart LR
    CARD["RawImportCard\n(NormalizedSetImport)"] --> IR["ef-mtg-oracle\nOracleIr Compiler\n+ ef-mtg-cr Lookup"]
    IR --> CHECK{"All clauses lowered\nwith 0 diagnostics?"}
    CHECK -- "Yes" --> AUTO["Tier 1: AutoComplete\nTyped EffectNode AST\n+ Compilable Rust Module"]
    CHECK -- "Partial core OK" --> PART["Tier 2: PartialAssist\nSynthesized Core +\n// SWARM_TODO + SwarmRuleTask"]
    CHECK -- "No / Bespoke mechanic" --> MAN["Tier 3: ManualSwarmRequired\nMechanic Packet + CR Excerpts\n+ Crate Hooks + Test Stub"]
```

### 2.1 Synthesis Tiers Matrix

| Tier (`SynthesisTier`) | Entry Criterion | Synthesized Output | Action Required Before Merge |
| --- | --- | --- | --- |
| **`AutoComplete`** | Structural parse passes (`Tier A`), all keywords resolve (`Tier B`), and **every** rules clause lowers cleanly into `OracleIr` and typed `ef_mtg_cards::EffectNode` variants with `0` unresolved diagnostics | Complete, compilable Rust card-definition function, typed `CardBlueprint` / `EffectNode` AST, and passing deterministic unit test | Automated `cargo clippy` / `cargo test` gate + spot-check |
| **`PartialAssist`** | Card structure, keywords, and at least one core trigger/effect/activated clause synthesize cleanly into `EffectNode` nodes, while one or more trailing clauses emit `ImportDiagnostic` entries (e.g., modal sub-clauses, duration edge cases, conditional riders) | Auto-synthesized core Rust skeleton with inline `// SWARM_TODO(...)` markers anchoring each unresolved clause, paired with a CR-cited `SwarmRuleTask` | Swarm worker fills marked `SWARM_TODO` clause(s) + un-ignores/expands unit test; `@verifier` audits |
| **`ManualSwarmRequired`** | Zero executable clauses synthesized cleanly, or card requires bespoke engine machinery (e.g., custom replacement DAGs, Layer 1 copy mutations, recursive subgames, *Mutate* merge overlays, novel HSR Ultimate/Weakness state machines) | Structured mechanic packet containing verbatim `oracle_text`, matched `ef-mtg-cr` rule excerpts, recommended workspace crate hooks, and a ready-to-fill regression test template | Dedicated swarm lane implements mechanic hook in the target crate + regression test; `@verifier` runs full CR/layer gate |

### 2.2 Lowering `OracleIr` to `ef_mtg_cards::EffectNode`

For `AutoComplete` and the solved portion of `PartialAssist`, the synthesizer maps recognized `OracleIr` actions strictly onto exhaustive `ef_mtg_cards::EffectNode` variants (zero string eval):

- **Combat & damage:** `DealDamage { amount }`, `ModifyPtUntilEot { power_delta, toughness_delta }`.
- **Card advantage & life:** `DrawCards { count }`, `GainLife { amount }`, `LoseLife { amount }`.
- **Permanents & tokens:** `CreateToken { name, power, toughness, colors }`, `AddCounters { kind, count }`, `RampBasicLand { tapped }`.
- **Mana generation:** `AddMana { colors }`, `AddColorlessMana { amount }`.
- **Interaction & stack:** `DestroyTarget { filter }`, `DestroyAll { filter }`, `ExileTarget { filter }`, `CounterSpell`.
- **Modal branching:** `ModalChoice { choose_count, options }` (unresolved modal riders escalate cleanly to `PartialAssist`).

Every unresolved clause carries its exact verbatim source text plus the nearest `MagicCompRules-20261106.txt` section reference queried offline from `ef-mtg-cr`.

### 2.3 Recommended Crate Hooks for `ManualSwarmRequired` Packets

To keep fixes in the right architectural layer instead of polluting card definitions with ad-hoc hacks, each `ManualSwarmRequired` packet explicitly names its target crate hook(s):

| Mechanic Category | Recommended Crate Hook | CR Authority / Pattern |
| --- | --- | --- |
| New evergreen effect AST node, trigger condition, or target filter | **`ef-mtg-cards`** | Extend `EffectNode`, `TriggerCondition`, or `TargetFilter` exhaustively (zero wildcard fallbacks) |
| Intra-layer dependencies, copy chains, replacement DAGs, casting tax floors, rollback, or subgames | **`ef-mtg-subgames`** | `CR 613.8`, `CR 614`/`616`/`614.5`, `CR 601.2f`, `CR 605`, `CR 730`, `CR 734.1` |
| New card layout subtype, face-down proxy rule, phasing edge case, *Mutate*, or *Daybound*/*Nightbound* | **`ef-mtg-oracle`** | `CR 707`, `CR 708`, `CR 702.26`, `CR 731`, `CR 732` |
| HSR Path mechanics, Toughness/Weakness Break bars, Ultimate energy arcs, DFC commanders, or draft pod rules | **`ef-hsr-sets`** | Keep card data aligned with [`CARD_ASSET_PRODUCTION.md`](./CARD_ASSET_PRODUCTION.md) §1 and Spoiler Firewall rules |

---

## 3. Swarm Rule-Completion Workflow (`ef-mtg-importer::swarm_assist` + `codegen`)

When importing a full 200–300 card expansion, `PartialAssist` and `ManualSwarmRequired` cards cannot safely be edited concurrently in one file. `swarm_assist` and `codegen` turn the synthesis report into a **deterministic, zero-conflict, multi-lane worklist** designed for parallel worker swarms.

### 3.1 Deterministic Lane Sharding & FNV-1a `worklist_hash`

`build_swarm_worklist(report, lane_count)` constructs a `SwarmWorklist` with strict determinism guarantees:

1. **Canonical task ordering:** Collect every `PartialAssist` and `ManualSwarmRequired` card into `SwarmRuleTask` items sorted deterministically by `(tier_priority, recommended_crate, card_id)` — grouping related mechanic edits together without nondeterministic map iteration.
2. **Disjoint sharding across `lane_count`:** Assign tasks across `0..lane_count` worker lanes using deterministic balanced assignment so **no card ID or target module file appears in more than one lane**. Every lane declares an explicit `owned_files` list to eliminate merge conflicts.
3. **64-bit FNV-1a `worklist_hash`:** Compute a repeatable FNV-1a digest (matching `ef-qa-soak` and `ef-mtg-corpus`: offset basis `0xcbf2_9ce4_8422_2325`, prime `0x0000_0100_0000_01b3`) over `(lane_count, sorted task IDs, tier tags, CR citations, recommended crates, shard indices)`. Re-running the planner on the same import snapshot yields the exact same 16-hex-digit `worklist_hash`.

### 3.2 Self-Contained Worker Brief Format

Each lane emits a self-contained brief containing everything a fresh worker needs without scanning unrelated files:

- **Lane ID & strict file ownership:** Exact generated module and test file paths this lane owns (and explicit non-ownership of shared root manifests such as `Cargo.toml` unless scheduled separately).
- **Ordered `SwarmRuleTask` entries:** Each task carries `card_id`, `card_name`, `tier`, verbatim `oracle_text`, resolved partial AST (if `PartialAssist`), CR rule excerpts from `ef-mtg-cr`, `recommended_crate`, and `test_name`.
- **Verification checklist:** Exact offline commands (`cargo fmt --check`, `cargo clippy --all-targets --offline -- -D warnings`, `cargo test --offline`) expected before handing off to `@verifier`.

### 3.3 Rust Module & Test Code Generation (`codegen`)

`codegen` emits clean, formatted, `edition = "2024"` Rust source matching workspace lint rules (`missing_docs`, `fn_params_excessive_bools`, `struct_excessive_bools`, `map_err_ignore`, `unused_result_ok`):

- **Generated card module (`<set_slug>_cards.rs`):** One typed constructor per `AutoComplete` card and structured `// SWARM_TODO(<card_id>, <cr_ref>): <raw clause>` stubs for `PartialAssist` entries.
- **Generated regression test suite (`<set_slug>_rules_tests.rs`):** Deterministic assertions for every `AutoComplete` card plus `#[ignore = "SWARM_TODO: complete rule synthesis"]` test templates for `PartialAssist` and `ManualSwarmRequired` items so the generated crate compiles immediately before swarm completion.
- **Zero external URLs / zero absolute paths:** Generated comments cite offline CR numbers only (e.g., `CR 613.8b`), never remote web links or local filesystem prefixes.

### 3.4 `@verifier` Promotion Gate

A completed set import graduates from scaffold to checked-in canonical set only after `@verifier` confirms:

1. **Zero remaining `// SWARM_TODO` markers** and zero ignored rule tests in the promoted set module.
2. **All target crates pass offline:** `cargo fmt --check`, `cargo clippy --all-targets --offline -- -D warnings`, and `cargo test --offline`.
3. **Full rules & corpus stability:** `ef-cli ci verify --json` exits `0` with all checks green, preserving `corpus_hash` and `judge_scenarios` invariants unless intentionally re-baselined.
4. **Spoiler Firewall compliance:** Early-volume HSR sets contain zero forbidden late-arc reveal names in card titles, rules text, comments, or filenames.

---

## 4. Git-LFS Card Asset Packaging & Pre-Commit Audit (`ef-mtg-importer::lfs_pack`)

Elysian Fields separates **fast local build outputs** from **version-controlled binary artifacts** so repository clones remain lightweight and every binary asset stays deterministically verifiable offline.

### 4.1 `.gitattributes` Policy Summary

The root `.gitattributes` enforces a strict split between Git-LFS binaries and line-diffable structured text:

| Path Scope / Pattern | Tracked Extensions | Git Attribute Policy | Rationale |
| --- | --- | --- | --- |
| **`assets/generated_cards/**`** | `.png`, `.ktx2`, `.dds`, `.webp`, `.glb`, `.gltf`, `.vrm`, `.wav`, `.ogg`, `.flac`, `.bin` | `filter=lfs diff=lfs merge=lfs -text` | Generated textures, atlases, 3D slabs/rigs, audio stems, and opaque blobs promoted from `dist/card_assets/<set>/` |
| **`assets/cards/**`** | `.png`, `.jpg`, `.jpeg`, `.webp`, `.ktx2`, `.dds`, `.glb`, `.gltf`, `.vrm`, `.wav`, `.ogg`, `.flac`, `.mp3`, `.bin` | `filter=lfs diff=lfs merge=lfs -text` | Curated/source art plates, portraits, audio references, and 3D source assets |
| **Workspace-wide text** | `.json`, `.yaml`, `.toml`, `.svg`, `.md`, `.wgsl`, `.rs`, `.txt` | `-filter -diff -merge text` | Manifests, vector cards, shaders, specs, and Rust code remain line-diffable and auditable offline without LFS hydration |

### 4.2 Staging Flow: `dist/` → `assets/generated_cards/` → Git-LFS

```mermaid
flowchart LR
    GEN["ef-cli cards generate\n--out dist/card_assets/<set>\n(gitignored local stage)"]
    AUDIT["ef-cli assets audit-lfs\n(checks .gitattributes, 100 KiB\nguard & SHA-256 pointers)"]
    STAGE["assets/generated_cards/<set>/\n(LFS-tracked binaries +\nlfs_upload_manifest.json)"]
    PUSH["git add + git commit\n+ git lfs push <remote>\n(via git-lfs CLI)"]

    GEN -- "review & promote\napproved outputs" --> STAGE
    STAGE --> AUDIT
    AUDIT -- "0 violations" --> PUSH
```

1. **Generate locally (gitignored):** Run `ef-cli cards generate --set <set> --scope full --out dist/card_assets/<set> --json`. Nothing under `dist/` is tracked by Git.
2. **Promote curated set bundle:** Copy approved binary outputs (`.png`, `.ktx2`, `.glb`, `.wav`, etc.) and companion metadata (`.svg`, `set_asset_manifest.json`, sidecars) into `assets/generated_cards/<set>/`.
3. **Run offline LFS audit & emit pointer manifest:** Run `ef-cli assets audit-lfs --dir assets/generated_cards/<set> --manifest assets/generated_cards/<set>/lfs_upload_manifest.json --json` to compute exact SHA-256 digests, generate Git-LFS v1 pointer entries, and verify `.gitattributes` coverage.
4. **Commit & push via `git-lfs` CLI:** Ensure the `git-lfs` client hook is installed (`git lfs install`), stage promoted files (`git add .gitattributes assets/generated_cards/<set>/`), confirm tracked binaries appear as compact LFS pointers (`git lfs ls-files`), commit with a Conventional Commit message, and upload objects using `git lfs push origin <branch>`. *(No raw external HTTP URLs or credentials are stored in manifests or code; remote transport is delegated entirely to the local `git-lfs` CLI.)*

### 4.3 SHA-256 Git-LFS v1 Pointer Manifest (`lfs_upload_manifest.json`)

`ef-mtg-importer::lfs_pack` computes standard **SHA-256 OIDs** and byte lengths for every binary file under the audited root without invoking any network call or spawning external shells:

- **Git-LFS v1 pointer fields:** Each entry records the exact pointer schema fields required by the Git-LFS v1 specification:
  - `version` (standard Git-LFS v1 spec identifier string)
  - `oid sha256:<64-hex-lowercase-digest>`
  - `size <exact-byte-length>`
- **`lfs_upload_manifest.json` structure:**
  - `schema_version`: `"1.0"`
  - `root_dir`: normalized repo-relative POSIX path (rejects `..`, leading `/`, backslashes)
  - `max_non_lfs_bytes`: `102400` (`100 KiB` fail-closed ceiling)
  - `total_lfs_files`, `total_lfs_bytes`, `total_text_files`
  - `entries[]`: sorted deterministically by `path` ascending — `{ path, size_bytes, sha256_oid, tracked_by_lfs, content_class, pointer_text }`
  - `violations[]`: any uncovered binary, oversized non-LFS file, or invalid path entry

### 4.4 `100 KiB` Fail-Closed Non-LFS Binary Guard

To prevent accidental commits of large uncompressed assets bypassing `.gitattributes`:

- **Threshold:** `MAX_NON_LFS_BINARY_BYTES = 102_400` (`100 KiB`).
- **Rule:** Any file whose extension or content sniff identifies it as binary (e.g., PNG, JPEG, WebP, KTX2, DDS, GLB, VRM, WAV, OGG, FLAC, MP3, `.bin`, or raw NUL-containing payload) **and** is not matched by a `filter=lfs` rule in `.gitattributes` triggers a hard violation if its size exceeds `100 KiB` (and emits a coverage violation whenever a binary path under `assets/generated_cards/` or `assets/cards/` lacks an LFS rule, regardless of size).
- **CI enforcement:** Both `ef-cli assets audit-lfs` and the 8th `ci verify` gate (`importer_and_lfs_gate`) fail closed with a non-zero exit code on any guard violation.

---

## 5. CLI & MCP Automation Contract (`ef-cli` + `ef-engine-mcp` 17 Tools)

Building directly on the existing **14 typed tools** documented in [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md) (`#1`–`#8`), [`ASSET_TOOLING_AND_BEVY_STUDIO.md`](./ASSET_TOOLING_AND_BEVY_STUDIO.md) (`#9`–`#12`), and [`CARD_ASSET_PRODUCTION.md`](./CARD_ASSET_PRODUCTION.md) (`#13` `inspect_hsr_set`, `#14` `generate_card_assets`), Wave `G15` adds **3 offline importer & Git-LFS tools**, bringing **`ef-engine-mcp` to 17 typed tools total** over identical stdio NDJSON JSON-RPC 2.0 framing (diagnostics exclusively on `stderr`, zero `stdout` pollution).

### 5.1 New Tools (#15–#17) Summary

| # | Tool Name | `ef-cli` Subcommand | Purpose | Primary Crate |
| --- | --- | --- | --- | --- |
| **15** | `import_mtg_set` | `ef-cli import set --input <file> [--format auto\|mtgjson-set\|mtgjson-atomic\|scryfall-list\|custom-hsr] [--emit-dir <dir>] [--json]` | Parses and normalizes an offline set snapshot via `parse_auto_detect`, runs three-tier synthesis (`AutoComplete` / `PartialAssist` / `ManualSwarmRequired`), optionally writes generated Rust modules/tests, and returns structured coverage diagnostics | `ef-mtg-importer` |
| **16** | `plan_swarm_rule_worklist` | `ef-cli import worklist --input <file> --lanes <n> [--out <worklist.json>] [--json]` | Builds a deterministically sharded `SwarmWorklist` across `n` disjoint worker lanes for all `PartialAssist` and `ManualSwarmRequired` cards, emitting FNV-1a `worklist_hash`, lane file ownership, and self-contained CR-cited worker briefs | `ef-mtg-importer` |
| **17** | `audit_lfs_assets` | `ef-cli assets audit-lfs --dir <path> [--gitattributes .gitattributes] [--max-non-lfs-bytes 102400] [--manifest <out.json>] [--json]` | Audits a directory against root `.gitattributes` LFS rules and the `100 KiB` fail-closed non-LFS binary guard, computes SHA-256 Git-LFS v1 pointer OIDs, and optionally writes `lfs_upload_manifest.json` | `ef-mtg-importer` |

### 5.2 JSON-RPC 2.0 Tool Input & Output Schemas

```json
// 15. import_mtg_set
// input:
{
  "input_path": "fixtures/sample_set.json",
  "format": "auto",
  "emit_dir": "dist/importer/sample_set"
}
// output:
{
  "passed": true,
  "source_format": "mtgjson_set",
  "set_code": "SMP",
  "total_cards": 12,
  "total_faces": 13,
  "tier_counts": {
    "auto_complete": 7,
    "partial_assist": 3,
    "manual_swarm_required": 2
  },
  "emitted_files": [
    "dist/importer/sample_set/smp_cards.rs",
    "dist/importer/sample_set/smp_rules_tests.rs"
  ],
  "warnings": [],
  "errors": []
}

// 16. plan_swarm_rule_worklist
// input:
{
  "input_path": "fixtures/sample_set.json",
  "format": "auto",
  "lane_count": 3,
  "out_path": "dist/importer/sample_set/swarm_worklist.json"
}
// output:
{
  "set_code": "SMP",
  "lane_count": 3,
  "total_tasks": 5,
  "worklist_hash": "9a8b7c6d5e4f3210",
  "lanes": [
    {
      "lane_index": 0,
      "owned_files": ["crates/ef-mtg-cards/src/generated/smp_lane_0.rs"],
      "task_ids": ["smp-004", "smp-009"]
    },
    {
      "lane_index": 1,
      "owned_files": ["crates/ef-mtg-cards/src/generated/smp_lane_1.rs"],
      "task_ids": ["smp-007", "smp-011"]
    },
    {
      "lane_index": 2,
      "owned_files": ["crates/ef-mtg-cards/src/generated/smp_lane_2.rs"],
      "task_ids": ["smp-012"]
    }
  ]
}

// 17. audit_lfs_assets
// input:
{
  "target_dir": "assets/generated_cards/penacony",
  "gitattributes_path": ".gitattributes",
  "max_non_lfs_bytes": 102400,
  "manifest_out_path": "assets/generated_cards/penacony/lfs_upload_manifest.json"
}
// output:
{
  "passed": true,
  "lfs_file_count": 1491,
  "total_lfs_bytes": 20956672,
  "text_file_count": 493,
  "max_non_lfs_bytes": 102400,
  "manifest_path": "assets/generated_cards/penacony/lfs_upload_manifest.json",
  "violations": []
}
```

### 5.3 Path Safety & Error Semantics

- **Path traversal rejection:** All CLI/MCP path parameters (`input_path`, `emit_dir`, `out_path`, `target_dir`, `manifest_out_path`) reject empty strings, `..` traversal components, null bytes, and unapproved absolute escapes.
- **Structured domain errors:** Unrecognized import schemas, malformed JSON, zero `lane_count`, missing `.gitattributes`, or non-LFS binary violations return structured tool payloads with explicit `violations` / `errors` arrays (and non-zero CLI exit code) rather than panicking or corrupting the JSON-RPC transport. Standard JSON-RPC error codes (`-32700`..`-32603`) stay reserved for malformed framing or unknown methods.

### 5.4 `ef-cli ci verify` — 8th Gate: `importer_and_lfs_gate`

`verify_ci_gate` (`ef-cli ci verify --json`) expands from `7` checks to **`8` checks** by appending **`importer_and_lfs_gate`**:

| # | Check Name | What It Verifies |
| --- | --- | --- |
| 1 | `cr_mirror_integrity` | Checked-in `MagicCompRules-20261106.txt` SHA-256 and key rule lookups (`613.8b`, `727.4`) |
| 2 | `oracle_showcase_coverage` | All 26 wild showcase cards compile deterministically in `ef-mtg-oracle` |
| 3 | `judge_scenarios` | All 20 Judge Scenarios (`JS-01`..`JS-20`) pass with pinned hash |
| 4 | `deterministic_corpus` | 120-game multiplayer corpus passes with `0` violations and pinned `corpus_hash` |
| 5 | `asset_pipeline_manifest` | Sample `ef-asset-pipeline` manifest validation (`0` issues) |
| 6 | `scene_studio_validation` | Sample `EfSceneDoc` and `SceneScriptGraph` validation (`0` issues, pinned digest) |
| 7 | `penacony_set_and_assets` | Full `PEN` 246-card / 247-face catalog, 4p draft pod legality, and 16-card Mythic asset smoke |
| **8** | **`importer_and_lfs_gate`** | Runs offline `parse_auto_detect` across all 4 format fixtures, confirms three-tier synthesis classification (`AutoComplete` / `PartialAssist` / `ManualSwarmRequired`), verifies deterministic FNV-1a `worklist_hash` stability across repeated sharding runs, verifies root `.gitattributes` covers all required binary extensions, and confirms `lfs_pack` catches an injected `> 100 KiB` non-LFS binary fixture (fail-closed) while passing clean staged samples |

```sh
# Offline verification workflow for importer, swarm planning, and LFS guard
cargo fmt -p ef-mtg-importer -p ef-engine-mcp -- --check
cargo clippy -p ef-mtg-importer -p ef-engine-mcp --all-targets --offline -- -D warnings
cargo test -p ef-mtg-importer -p ef-engine-mcp --offline
cargo run --offline -p ef-engine-mcp --bin ef-cli -- ci verify --json
```
