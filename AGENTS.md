# Elysian Realm engineering contract

Elysian Realm is the clean-room Rust workspace for Elysian Fields. This repository owns implementation, verification, build tooling, and durable engineering specifications for the clean-room product suite.

## Clean-room wall

This repository sits strictly behind the clean-room wall:

- Work only from gatekeeper-approved specification packages committed to this repository, explicitly allowed assets, public third-party documentation, and source code written inside this repository.
- Never read, quote, copy, or mirror external reference source code, internal module layouts, crate graphs, DOM selectors, CSS classes, wire internals, or external build caches.
- Never place external repository paths, reference source symbols, production credentials, protected health data, sealed evaluation fixtures, or issue-tracker IDs in repository source, tests, or documentation.
- If a specification package is ambiguous or incomplete, stop and raise a question for the gatekeeper rather than guessing or inspecting anything across the wall.

## Writing code

- **Model the domain in the type system.** Start from meaningful domain distinctions, valid states, and allowed operations. Encode compiler-checkable invariants in types, ownership, and interfaces so components cannot be misused. Prefer static guarantees over caller conventions, and choose the simplest representation that prevents real mistakes. Avoid boolean flags or paired `Option`s that together encode one state (use an enum holding each variant's data), raw strings for codes, IDs, or states (parse once at the boundary into enums or newtypes), string-dispatched entry points (use typed functions), unreachable error variants, and wildcard arms or `#[serde(other)]` that discard exhaustiveness.
- **Use the typed owner, not raw text.** Structured meaning and embedded languages do not travel as spliced strings inside Rust. Persistence queries go through typed APIs, platform or browser bridge behavior lives in dedicated modules accepting structured arguments, and errors are typed values. When an owner genuinely cannot express an operation, document why at the call site and pass values as parameters rather than splicing text.
- **Define each rule once.** Every invariant the system depends on—such as scope membership, subpath normalization, or session validity—lives in one function at its owning module, and every caller delegates to it. Recovery, retry, and resume paths call the same owner as the live path so they cannot drift apart.
- **Preserve error causes.** An error reports both what failed and why. Keep the underlying error as its source instead of flattening it into a plain string, extend the error type that already owns the path rather than introducing a looser one, and choose user-facing wording at the presentation boundary.
- **Make failure look like failure.** Discard a `Result` only when failure genuinely matters to no one. A failed action never reports completion, and a failed read never reports empty data.
- **Keep control flow readable.** Keep related work together with explicit prerequisites, side effects, and exit conditions. Handle terminating cases early so the mainline reads sequentially. Perform an action first and branch on its result rather than folding effects into conditions. Separate unrelated responsibilities when changing one behavior requires reasoning about another.

New state, fields, and variants follow these standards from the start. Workspace-wide Clippy lints in [`Cargo.toml`](Cargo.toml) (`[workspace.lints]`) enforce the mechanical rules on both native host and `wasm32-unknown-unknown` builds with `-D warnings`; independent review covers the rest. Every workspace crate opts in with `[lints] workspace = true`.

## Architecture boundaries

- Keep typed domain state independent of rendering entities and view lifetimes; clients hold no second authoritative store.
- Keep server backends headless; client rendering engines are never dependencies of server-side crates.
- Keep product boundaries enforced: separate products keep separate accounts, domain types, and persistence, sharing code only through explicitly shared crates.
- Mount browser client bundles and APIs under the `/elysianfields` subpath rather than assuming a domain root.
- Provider and tool secrets never ship in any client bundle.

## Local verification and fast CI

Use the single local check entry point that matches CI before pushing:

```sh
scripts/dev-check.sh --tier touched      # changed crates + scripts (default)
scripts/dev-check.sh --tier pre-commit   # staged formatting, Clippy, and script checks
scripts/dev-check.sh --tier full         # full workspace fmt, host + wasm32 Clippy, tests, and script checks
```

Inside Nix, `nix develop` (or `nix develop .#agent --command <cmd>` for unattended runs) provides the pinned Rust toolchain (`rust-toolchain.toml`), `wasm32-unknown-unknown` target, `python3`, `cargo-deny`, `wasm-bindgen-cli`, `wasm-opt`, `mdbook`, and `lychee`.

CI and deploy time budgets are defined in [`docs/ci/budgets.md`](docs/ci/budgets.md) and enforced automatically from [`docs/ci/budgets.json`](docs/ci/budgets.json). Exceeding a time budget fails the CI gate just like a failing test.

## Documentation

Repository documentation states current truth and direction so a cold reader understands what holds today. Write descriptions rather than histories: omit dated changelogs, audit trails, issue-tracker IDs, and wording like "previously" or "we changed X to Y." Update text in place when truth changes; Git history keeps how it got there.

## Skill routing table

The 12 workspace skills under `.agents/skills/` are synced from `agent-skills@7aec641` (`gamedev-full` profile: 5 Layer-1 general skills and 7 Layer-3 `ef-*` game skills). Activate the matching skill before starting work in that domain:

| Layer | Skill | When to activate |
| --- | --- | --- |
| Layer 1 | [`elysian-swarm-driver`](.agents/skills/elysian-swarm-driver/SKILL.md) | Multi-agent swarm waves, Turn-0 discovery, RAM/Nix build guards, CI fast-lane batching, `Cargo.lock` union merges, author-vs-auditor separation, DCO/SSH signing, and closing gates. |
| Layer 1 | [`elysian-cli-mcp-architecture`](.agents/skills/elysian-cli-mcp-architecture/SKILL.md) | Pure-Rust library cores (`#![forbid(unsafe_code)]`), `clap` 4.6 derive CLIs, and stdio JSON-RPC 2.0 MCP servers sharing serde DTOs and offline-by-default errors. |
| Layer 1 | [`linear-delivery`](.agents/skills/linear-delivery/SKILL.md) | Tracking work from a Linear issue through branch, commits, review, and merge. |
| Layer 1 | [`linear-pr-traceability`](.agents/skills/linear-pr-traceability/SKILL.md) | End-to-end Linear ticket/subticket traceability, unified 6-section PR format, verifier audits, and status transitions. |
| Layer 1 | [`pr-with-evidence`](.agents/skills/pr-with-evidence/SKILL.md) | Preparing focused pull requests with Linear traceability and commit-specific verification evidence. |
| Layer 3 | [`ef-asset-pipeline-cleanroom`](.agents/skills/ef-asset-pipeline-cleanroom/SKILL.md) | External offline mirrors, zero committed binaries, Dev vs fail-closed Commercial gating, PMX/PromptForge/AnyHair/GemCAD+Intaglio/WikiVoice contracts, and the MIT/Apache-2.0 zero-IP crate wall. |
| Layer 3 | [`ef-bevy-ux-and-visual-qa`](.agents/skills/ef-bevy-ux-and-visual-qa/SKILL.md) | Bevy `0.20.1` client integration, Desktop-to-WASM-to-Mobile target priority, `naga 30.0.2` WESL validation, Arena UX parity, kinetic menus, and 3-tier visual QA (Vulkan, Chrome WASM, RTX 4090 PSNR). |
| Layer 3 | [`ef-formal-verification`](.agents/skills/ef-formal-verification/SKILL.md) | Mandatory 4-tool formal verification matrix (Loom, Verus, Kani, Lean 4) plus Miri for headless rules, concurrency queues, physics solvers, rendering arenas, and hosiery shading math. |
| Layer 3 | [`ef-hair-cloth-hosiery`](.agents/skills/ef-hair-cloth-hosiery/SKILL.md) | 120 Hz XPBD Cosserat hair strands, panel garment cloth with IPC barrier contacts, and physically accurate stockings, tights, and fishnets (Beer-Lambert transmittance, microcylinder sheen, SDF fishnets, tears, Denier presets). |
| Layer 3 | [`ef-mtg-rules-and-purple-team`](.agents/skills/ef-mtg-rules-and-purple-team/SKILL.md) | Authoritative rules engine, `bevy_replicon` wire redaction, fail-closed `DecklistVisibility`, Lapidary Extraction, opt-in unanimous Ante escrow, SoulboundStarter floor, tournament-vs-forged split, and CR/subgame differential testing. |
| Layer 3 | [`ef-pathtrace-neural-rendering`](.agents/skills/ef-pathtrace-neural-rendering/SKILL.md) | Cross-platform hardware path tracing on `bevy_solari 0.20.1` (ReSTIR DI/GI/PT), pluggable `UpscalerBackend` (DLSS/FSR/XeSS/SVGF/NRD), Online NRC, Neural Texture Compression, and hair/hosiery demodulation. |
| Layer 3 | [`ef-perf-memory-profiling`](.agents/skills/ef-perf-memory-profiling/SKILL.md) | Tiered performance verification, GPU timestamp profiling, p50/p95/p99 frame budgets, zero-allocation hot loops, explicit VRAM/RAM arena budgets, hardware labeling, and JSON regression ratchets. |
