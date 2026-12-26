# Formal Proof Ratchet VI, Differential Triad Harness & Live Release Gate

Authoritative engineering specification for Milestone **G50** (`DAB-1553` / `DAB-1554` / `DAB-1555`), uniting **Formal Proof Ratchet VI (`FV6`)** across Kani, Verus, Lean 4, and Loom 0.7, the unified 3-domain differential regression runner ([`ef-diff-triad-harness`](../../crates/ef-diff-triad-harness/src/lib.rs)), and the end-to-end fail-closed release readiness orchestrator ([`ef-live-release-gate`](../../crates/ef-live-release-gate/src/lib.rs)).

Related specifications: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`ORACLE_COMPILER_CHAOS_SIM_AND_FV5.md`](./ORACLE_COMPILER_CHAOS_SIM_AND_FV5.md) · [`DIFFERENTIAL_TESTING_FRAMEWORK.md`](./DIFFERENTIAL_TESTING_FRAMEWORK.md) · [`RELEASE_PACKAGING_AND_28K_CATALOG.md`](./RELEASE_PACKAGING_AND_28K_CATALOG.md) · [`FULL_CARD_COMMANDER_CORPUS_AND_LOG_ORACLES.md`](./FULL_CARD_COMMANDER_CORPUS_AND_LOG_ORACLES.md) · [`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md)

---

## 1. Architecture Overview

All G50 runtime crates enforce `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown` cleanliness, zero new external crates, and deterministic integer/basis-point digests with zero wall-clock drift.

```mermaid
flowchart LR
    subgraph FV6["G50.1 · Formal Proof Ratchet VI (FV6)"]
        KANI["Kani\nsubgame_betrayal_proofs.rs\n(34 -> 38 harnesses)"]
        VERUS["Verus\nsubgame_betrayal_and_holo_invariants.rs\n(66 -> 76 proof fns)"]
        LEAN["Lean 4\nSubgameBetrayalAndHoloBounds.lean\n(105 -> 123 theorems)"]
        LOOM["Loom 0.7\nbetrayal_and_subgame.rs\n(12 -> 15 models)"]
    end

    subgraph TRIAD["G50.2 · ef-diff-triad-harness"]
        REN["Render Domain\nPSNR / SSIM / OKLab+Sobel\nVRAM leak = 0 bytes"]
        GP["Gameplay Domain\nXMage / Forge / MTGO parity\nRFC 6901 + CR 104.4b"]
        GUI["GUI / A11y Domain\nAccessKit + WCAG AA\n0 ms instant skip"]
        TREP["Triad JSON Diff Report\nFNV-1a digest\nall_domains_passed"]
    end

    subgraph GATE["G50.3 · ef-live-release-gate"]
        CNT["Monotonic Surface Floors\n>=39 pillars · >=158 tools · >=137 gates"]
        PRF["Formal Ratchet VI Floors\nkani>=38 · verus>=76 · lean>=123 · loom>=15\nescapes == 0"]
        CORP["28k Corpus &amp; Pairwise t=2\n10,000 bps · 0 outliers\n23 layouts · 12 families"]
        PKG["4-Platform Packaging &amp; SBOM\nLinux / macOS / Windows / Wasm\nFIPS 180-4 SHA-256 · CycloneDX 1.5"]
        VOX["Commercial Voice Gate\n0 cloned .ogg shipped\nNarrator UUID lock"]
        DEC["ReleaseDecision\nApproved | Blocked\nSigned sha256+fnv1a64 Scorecard"]
    end

    KANI --> PRF
    VERUS --> PRF
    LEAN --> PRF
    LOOM --> PRF

    REN --> TREP
    GP --> TREP
    GUI --> TREP

    CNT --> DEC
    PRF --> DEC
    CORP --> DEC
    PKG --> DEC
    VOX --> DEC
```

---

## 2. Formal Proof Ratchet VI (`FV6`, `G50.1` / `DAB-1553`)

`FV6` advances the workspace's zero-escape formal verification ratchet monotonically across all four provers while keeping zero `unsafe` blocks and zero `sorry` / `admit` / `assume` / `external_body` / `axiom` escapes:

| Prover | Previous Floor (`FV5`) | `FV6` Floor | Delta | New G50 Module |
| --- | ---: | ---: | ---: | --- |
| **Kani** | `34` | **`38`** | `+4` | [`crates/ef-formal-proofs/src/subgame_betrayal_proofs.rs`](../../crates/ef-formal-proofs/src/subgame_betrayal_proofs.rs) |
| **Verus** | `66` | **`76`** | `+10` | [`formal/verus/subgame_betrayal_and_holo_invariants.rs`](../../formal/verus/subgame_betrayal_and_holo_invariants.rs) |
| **Lean 4** | `105` | **`123`** | `+18` | [`formal/lean/SubgameBetrayalAndHoloBounds.lean`](../../formal/lean/SubgameBetrayalAndHoloBounds.lean) |
| **Loom 0.7** | `12` (`7` async) | **`15`** (`10` async) | `+3` | [`crates/ef-loom-concurrency/src/betrayal_and_subgame.rs`](../../crates/ef-loom-concurrency/src/betrayal_and_subgame.rs) |
| **Proof Escapes** | `0` | **`0`** | `0` | Enforced fail-closed by [`scripts/check_proof_ratchet.py`](../../scripts/check_proof_ratchet.py) |

### Key Verified Properties

- **CR 727 Subgame Stack & Life-Halving**: Bounded recursion depth (`depth <= 4`), LIFO suspend/unwind generation barrier, and rounded-up life-halving arithmetic.
- **Currency Wars Integer Conservation**: Exact integer ledger conservation across buy/sell/interest/star-merge/4-player escrow auction with double-spend prevention under Loom interleavings.
- **Trashy Raccoon 1v3 Betrayal Director**: Loot conservation and per-seat fog-of-war redaction non-interference preventing torn or leaked traitor flags during Heel-Turn transitions.
- **CR 613.8 Layers & Holo-Summon Budgets**: Deterministic timestamp tiebreak order, Equation threshold monotonicity, hitbox floor, and `<= 600 ms` combo-storm compression bounds.

---

## 3. Unified 3-Domain Differential Triad Harness (`G50.2` / `DAB-1554`)

[`ef-diff-triad-harness`](../../crates/ef-diff-triad-harness/src/lib.rs) composes the three existing differential verification domains (`ef-diff-render`, `ef-diff-gameplay`, `ef-diff-gui`) into a single fail-closed regression runner without introducing any external dependencies:

| Domain | Core Checks | Fail-Closed Rejections |
| --- | --- | --- |
| **Render** | PSNR, SSIM, OKLab + Sobel perceptual budgets, golden diff heatmaps, zero NaN/Inf, VRAM arena leak check (`0` bytes) | PSNR budget drop, NaN/Inf pixel, non-zero arena leak |
| **Gameplay** | XMage / Forge / MTGO oracle parity, RFC 6901 JSON diff pointers, SplitMix64 fuzz replay determinism, CR 104.4b loop guard | Oracle divergence, digest drift, unbounded loop |
| **GUI / A11y** | Headless AccessKit node & action parity, WCAG AA contrast across 5 color-vision profiles, 1,024-token clarity collapse, `0 ms` instant skip | Missing focus/action node, contrast drop, non-zero skip latency |

The harness emits a deterministic **Triad JSON diff report** containing per-domain status, regression delta counts, an FNV-1a digest, and fail-closed `all_domains_passed`.

---

## 4. End-to-End Live Release Gate (`G50.3` / `DAB-1555`)

[`ef-live-release-gate`](../../crates/ef-live-release-gate/src/lib.rs) is a pure-Rust (`#![forbid(unsafe_code)]`, `wasm32`-clean) orchestrator that compiles independently of `ef-diff-triad-harness` and reuses:

- [`ef-release-packager`](../../crates/ef-release-packager/src/lib.rs) — 4-platform bundle manifests (`Linux`, `macOS`, `Windows`, `Wasm /elysianfields`), FIPS 180-4 SHA-256 verification and NIST test vectors, and strict SPDX-allowlisted CycloneDX 1.5 SBOM auditing.
- [`ef-mtg-catalog-scale`](../../crates/ef-mtg-catalog-scale/src/lib.rs) — Committed `28,000`-card catalog ratchet ([`formal/mtg-catalog-ratchet.json`](../../formal/mtg-catalog-ratchet.json)).
- [`ef-commander-full-corpus`](../../crates/ef-commander-full-corpus/src/lib.rs) — Committed Commander set-cover and `364`-pair `t=2` ratchet ([`formal/commander-corpus-ratchet.json`](../../formal/commander-corpus-ratchet.json)).

### 4.1 Crate Modules

| Module | Primary Symbols | Responsibility |
| --- | --- | --- |
| [`src/digest.rs`](../../crates/ef-live-release-gate/src/digest.rs) | `fnv1a_64`, `fnv1a_64_hex`, `ScorecardSignature`, `compute_scorecard_signature` | Deterministic dual-hash (`sha256+fnv1a64`) payload signing and replay verification with zero floats and zero wall-clock state. |
| [`src/error.rs`](../../crates/ef-live-release-gate/src/error.rs) | `ReleaseGateError` | Typed error enum for invalid versions, invalid ratchets, JSON errors, and fail-closed `Blocked` results. |
| [`src/thresholds.rs`](../../crates/ef-live-release-gate/src/thresholds.rs) | `ReleaseGateThresholds`, `MonotonicCountsSnapshot`, `FormalProofRatchetSnapshot`, `CorpusGateSnapshot` | Configurable monotonic floors defaulting to G50 baselines (`39` pillars, `158` tools, `137` gates, `FV6` proof counts, `28,000`-card corpus, `10,000` bps). |
| [`src/packaging_gate.rs`](../../crates/ef-live-release-gate/src/packaging_gate.rs) | `PackagingGateInput`, `PackagingGateReport`, `PlatformGateStatus`, `evaluate_packaging_gate`, `canonical_packaging_input` | Verifies all 4 platform manifests, `/elysianfields` Wasm mount path, NIST SHA-256 vectors, `SHA256SUMS` presence, and CycloneDX 1.5 SPDX SBOM completeness and digest match. |
| [`src/voice_gate.rs`](../../crates/ef-live-release-gate/src/voice_gate.rs) | `VoiceDistributionMode`, `VoiceAssetRecord`, `VoiceLicensingGateReport`, `evaluate_voice_licensing_gate`, `canonical_voice_cast_baseline` | Fail-closed voice licensing gate enforcing `0` cloned `.ogg` voices shipped in `Commercial` bundles, non-empty OmniVoice `design_prompt`, and canonical narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e`. |
| [`src/gate.rs`](../../crates/ef-live-release-gate/src/gate.rs) | `ReleaseBlockerKind`, `ReleaseBlocker`, `ReleaseDecision`, `ReleaseScorecard`, `evaluate_release_gate`, `run_live_release_gate_showcase`, `run_live_release_gate_showcase_json` | Non-short-circuiting gate evaluator returning `ReleaseDecision::{Approved, Blocked { blockers }}` and deterministic signed JSON scorecards. |

### 4.2 Default Monotonic Thresholds

| Domain | Metric | Default Floor / Cap | Blocker Kind on Failure |
| --- | --- | ---: | --- |
| Surface Counts | `pillars` / `mcp_tools` / `ci_gates` | `>= 39` / `>= 158` / `>= 137` | `PillarCountRegression` / `McpToolCountRegression` / `CiGateCountRegression` |
| Formal Proofs (`FV6`) | `kani` / `verus` / `lean` / `loom` | `>= 38` / `>= 76` / `>= 123` / `>= 15` | `FormalProofFloorRegression` |
| Formal Proofs (`FV6`) | `escapes` | `== 0` | `FormalProofEscape` |
| 28k Corpus | `total_catalog_cards_audited` / `total_unique_cards_covered` | `>= 28,000` / `>= 28,000` | `CorpusCoverageGap` |
| 28k Corpus | `unique_coverage_bps` / `pairwise_coverage_bps` / `permutation_pass_bps` | `10,000` / `10,000` / `10,000` | `CorpusCoverageGap` / `CorpusPairwiseGap` |
| 28k Corpus | `layouts_covered` / `families_covered` | `23` / `12` | `CorpusRatchetViolation` |
| 28k Corpus | `uncovered_outliers` / legality violations | `0` / `0` | `CorpusOutlierDetected` / `CorpusLegalityViolation` |
| Packaging | Platforms present | `4` (`Linux`, `macOS`, `Windows`, `Wasm`) | `PackagingPlatformMissing` |
| Packaging | Wasm static mount path | `/elysianfields` | `PackagingWasmMountInvalid` |
| Packaging | FIPS 180-4 SHA-256 NIST vectors & manifest digests | Verified | `PackagingSha256Invalid` / `PackagingManifestInvalid` |
| Packaging | Required bundle artifacts | SBOM + `SHA256SUMS` | `PackagingArtifactMissing` |
| SBOM | Format, SPDX allowlist, digest match, components | CycloneDX `1.5`, `>= 10` pinned | `SbomAuditFailed` / `SbomDigestMismatch` / `SbomIncomplete` |
| Voice Licensing | Cloned `.ogg` voices shipped (`Commercial`) | `0` | `CommercialVoiceLeak` |
| Voice Licensing | OmniVoice `design_prompt` & narrator UUID lock | Required (`00613a3b-6460-4b4c-81df-13b06418310e`) | `VoiceFallbackInvalid` / `NarratorLockBroken` |

### 4.3 Showcase & Verification API

For downstream `[G50.4]` MCP/CLI wiring, `ef-live-release-gate` exports:

- `run_live_release_gate_showcase() -> ReleaseScorecard`
- `run_live_release_gate_showcase_json() -> String`
- `evaluate_release_gate(input: &ReleaseGateInput) -> ReleaseScorecard`
- `ReleaseScorecard::verify_digest(&self) -> bool`

### 4.4 Offline Verification Commands

```bash
cargo fmt -p ef-live-release-gate -- --check
cargo clippy --offline -p ef-live-release-gate --all-targets -- -D warnings
cargo clippy --offline -p ef-live-release-gate --target wasm32-unknown-unknown -- -D warnings
cargo test --offline -p ef-live-release-gate
```
