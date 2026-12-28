# Unified Asset Swap Pipeline (`ef-asset-swap-orchestrator`)

Pure-Rust manifest linker (`DAB-1870`) unifying three offline-first crates into a single character swap manifest with a `Dev`-allow / `Commercial`-fail-closed distribution gate:

- **`ef-hoyo-model-catalog`** - Offline read-only Phoshco PMX model mirror index (`hsr`, `gi`, `zzz`, `hna`, `wuwa`).
- **`ef-wiki-voice-catalog`** - Multi-wiki cloned voice profiles, SHA-256 deduplication, and dual-profile (`NonCommercial` vs `Commercial`) licensing audit.
- **`ef-asset-prompt-forge`** - Clean-room replacement prompt briefs, trademark/spoiler linter, and `TemporaryMirror -> GeneratedCandidate -> CleanRoomFinal` lifecycle tracking.

## Non-Negotiable Invariants

1. **Offline-by-default**: Zero network access and zero binary assets (`.pmx`, `.png`, `.ogg`, `.wav`) copied into git.
2. **Locked commercial narrator fallback UUID**: Every character voice profile must carry `00613a3b-6460-4b4c-81df-13b06418310e` (`Aha - Calibre narrator`) and a non-empty OmniVoice `design_prompt`.
3. **Cross-domain fail-closed `Commercial` gate**:
   - `Dev` mode allows temporary mirrored PMX rigs, `NonCommercial` cloned wiki voices, and unfinalized art/music slots with structured advisory counts.
   - `Commercial` mode fails closed if **any** character's model, art, music, or voice slot is not `CleanRoomFinal` (with valid lowercase 64-char SHA-256 hex digest and `temporary_source_ref: None`), retains a `WikiCloned` or `non_commercial_only` voice, omits or mismatches the locked narrator fallback UUID, omits `design_prompt`, or fails clean-room text linting.
4. **Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean `--lib`, pure-ASCII CLI/docs**.
5. **Strict Spoiler Firewall**: Zero future-volume spoiler identifiers anywhere in source code, manifests, tests, or documentation.

## Starter Seed Mapping

`starter_unified_registry()` deterministically links all 16 clean-room starter briefs from `ef-asset-prompt-forge` into 12 archetype records ready for read-only offline mirror linking against `/home/luluco/code/hoyoverse-model-mirror/`.

## CLI Usage (`ef-asset-swap`)

```bash
# Audit starter registry in Dev mode (permits mirrors and cloned voices with advisories)
ef-asset-swap audit --mode dev --format text

# Audit starter registry in Commercial mode (fails closed, exits non-zero)
ef-asset-swap audit --mode commercial --format json

# Link starter archetypes strictly read-only against the local offline PMX mirror
ef-asset-swap link-mirror --mirror-root /home/luluco/code/hoyoverse-model-mirror --format text

# Include SHA-256 digests of resolved offline .pmx files
ef-asset-swap link-mirror --mirror-root /home/luluco/code/hoyoverse-model-mirror --hash --format json
```

## Verification

Run via the workspace Nix dev shell with `CARGO_BUILD_JOBS=2` and `-j 2`:

```bash
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c cargo fmt -p ef-asset-swap-orchestrator -- --check
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c cargo clippy --offline -j 2 -p ef-asset-swap-orchestrator --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c cargo check --offline -j 2 --target wasm32-unknown-unknown --lib -p ef-asset-swap-orchestrator
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c cargo test --offline -j 2 -p ef-asset-swap-orchestrator
```
