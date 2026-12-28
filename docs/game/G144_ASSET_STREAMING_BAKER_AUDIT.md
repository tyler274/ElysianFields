# G144 Asset Baker, Pipeline, Streaming, and Swap Orchestrator Audit

## Scope

Audited four asset build, validation, streaming, and hot-swap crates for path
traversal rejection, streaming LOD/VRAM bounds, non-finite mesh/swap metrics,
and deterministic manifest output:

1. `crates/ef-asset-baker`
2. `crates/ef-asset-pipeline`
3. `crates/ef-asset-streaming`
4. `crates/ef-asset-swap-orchestrator`

## Findings and Fixes

### Fixed Defects

1. **`crates/ef-asset-pipeline/src/storytold_bridge.rs` (`validate_logical_asset_key`)**
   - Previously rejected ASCII/Unicode controls, leading slashes, Windows drive
     prefixes, shell metacharacters, and raw `.`/`..` segments, but allowed
     alternate Unicode slash/backslash separators (`U+2044`, `U+2215`, `U+2216`,
     `U+29F5`, `U+FE68`, `U+FF0F`, `U+FF3C`), URI schemes (`://`, `data:`,
     `file:`), and single/double percent-encoded traversal or NUL sequences.
   - Fixed by rejecting all three categories fail-closed inside
     `validate_logical_asset_key`.

2. **`crates/ef-asset-swap-orchestrator/src/lib.rs` (`UnifiedAssetSwapRegistry::register`)**
   - Previously rejected `..`, `/`, `\`, and `\0` in `character_id`, but did
     not block Unicode control chars (`char::is_control()`), alternate Unicode
     slash/backslash separators, or percent-encoded `%2e`/`%2f`/`%5c`/`%00`.
   - Fixed by rejecting those sequences with
     `OrchestratorError::CleanRoomViolation`.

### Verified Invariants (No Blocking Defects Found)

- **`ef-asset-baker`**: `validate_sha256_lower_hex`, `validate_lod_tris_chain`,
  and `checked_accumulate_bytes_pure` enforce strict lowercase hex, monotonic
  LOD chains (`<= 5` levels, `<= 250_000` tris), and overflow-safe byte totals;
  `vrm_rig_baker` verifies `scale.is_finite()` and bounding-box finiteness.
- **`ef-asset-streaming`**: `StreamingResidencyBudgetGuard` enforces
  `1 MiB..=8 GiB` residency budgets, monotonic mip clamping below
  `MAX_TRACKED_MIPS`, `1..=256` async I/O queue caps, and deterministic FNV-1a
  state digests.

## New QA Suites

- `crates/ef-asset-baker/tests/g144_asset_baker_audit_qa.rs`
- `crates/ef-asset-pipeline/tests/g144_asset_pipeline_audit_qa.rs`
- `crates/ef-asset-streaming/tests/g144_asset_streaming_audit_qa.rs`
- `crates/ef-asset-swap-orchestrator/tests/g144_asset_swap_audit_qa.rs`
