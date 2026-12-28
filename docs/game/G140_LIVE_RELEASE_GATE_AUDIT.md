# G140 Deep Audit: `ef-live-release-gate`

Scope: all 8 source files under `crates/ef-live-release-gate/src/` (`lib.rs`, `error.rs`, `digest.rs`, `thresholds.rs`, `voice_gate.rs`, `packaging_gate.rs`, `gate.rs`, `release_gate_quorum_and_verdict_bounds.rs`). Zero edits to `Cargo.toml`, `Cargo.lock`, or existing `#[cfg(kani)]` harnesses.

## Findings & Fixes Applied

1. **Duplicate / Unprompted Narrator Lock Bypass & Pure ASCII (`src/voice_gate.rs`)**:
   - `evaluate_voice_licensing_gate` previously inspected only the first `"narrator"` entry (`.find(...)`), allowing a shadow duplicate `"narrator"` record with bad UUID or `non_commercial_only: true` to pass. Updated to reject duplicate `"narrator"` entries fail-closed (`VoiceFindingKind::NarratorLockBroken`) and require a non-empty `omnivoice_design_prompt` on the canonical narrator.
   - Escaped the locked middle dot in `CANONICAL_NARRATOR_NAME` as `\u{00B7}` (preserving the exact runtime value and canonical narrator UUID `00613a3b-6460-4b4c-81df-13b06418310e`) and replaced comment `U+00B7` literals so all 8 `src/*.rs` files are 100% pure ASCII.

2. **Manifest Version & Multi-SBOM Bypass (`src/packaging_gate.rs`)**:
   - `evaluate_packaging_gate` did not verify `manifest.version == input.release_version`; added an explicit version-match check emitting `PackagingFindingKind::ManifestInvalid`.
   - Replaced `.find(|e| e.kind == ArtifactKind::Sbom)` with a loop validating **all** `ArtifactKind::Sbom` entries inside every bundle so a tampered second SBOM cannot hide behind a valid first entry.

3. **Out-of-Range Corpus Ratio Bypass (`src/gate.rs`)**:
   - `check_corpus` rejected `> 10_000` bps for Commander coverage and permutation metrics, but not for `catalog_clean_parse_bps` or `catalog_synthesized_bps`. Added explicit `> BPS_SCALE` rejection under `ReleaseBlockerKind::CorpusRatchetViolation`.

4. **Unchanged Verified Modules**:
   - `#![forbid(unsafe_code)]` enforced at crate root.
   - Both zero-escape `#[cfg(kani)]` harnesses in `src/release_gate_quorum_and_verdict_bounds.rs` remain intact and untouched.
   - Zero AI attribution, zero absolute paths, and zero gated spoiler tokens.

## Regression Tests Added

`crates/ef-live-release-gate/tests/g140_live_release_gate_audit_tests.rs` (3 tests):
- `duplicate_narrator_or_missing_narrator_prompt_blocks_release`
- `manifest_version_mismatch_and_second_tampered_sbom_block_release`
- `corpus_bps_above_10000_fails_closed`
