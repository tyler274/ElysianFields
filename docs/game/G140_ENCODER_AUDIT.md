# G140 ef-encoder Deep Audit

## Scope

Deep code, logic, security, and clean-room audit of `crates/ef-encoder/src/`:
- `src/lib.rs` (362 lines)
- `src/frame_encode_and_payload_bounds.rs` (214 lines)

Baseline checks:
- `#![forbid(unsafe_code)]` already present at crate root.
- Pure ASCII across both source files.
- Reuses `ef_core::digest::fnv1a_64` and `ef_core::digest::fnv1a_64_update` with zero duplicate hash/PRNG helpers.
- Two unconditional zero-escape `#[cfg(kani)]` harnesses in `src/frame_encode_and_payload_bounds.rs` left untouched.

## Findings and Fixes

1. **`EmbeddingVector::from_raw_normalized` non-finite and subnormal/extreme overflow (`src/lib.rs`)**:
   - Previously multiplied by `(1.0 / norm_sq.sqrt()) as f32`. Valid subnormal inputs (e.g., `1e-40_f32`) overflowed `1.0 / norm` to `Inf` and produced `NaN` on zero components; non-finite entries propagated unchecked; large `f32::MAX` arrays could underflow `inv_norm` to `0.0`.
   - Fix: sanitize non-finite values to `0.0`, accumulate `norm_sq` in `f64`, divide in `f64` before narrowing to `f32`, and zero-fill if `norm_sq` is non-finite or non-positive.

2. **`EmbeddingVector::l2_norm` and `cosine_similarity` deserialization/precision guards (`src/lib.rs`)**:
   - `cosine_similarity` only compared `self.dim != other.dim` without checking `dim == values.len()`, allowing deserialized vectors with mismatched metadata to silently zip partial slices. It also truncated norms via `l2_norm() -> f32` and could return `NaN` on non-finite values.
   - Fix: validate `self.dim == self.values.len()` and `other.dim == other.values.len()`, compute `dot`, `norm_a_sq`, and `norm_b_sq` in `f64`, and fail closed to `0.0` on non-finite or non-positive terms. Guard `l2_norm` against non-finite sums/results.

3. **Unbounded embedding dimension allocation (`src/lib.rs`)**:
   - `OfflineSemanticEncoder::new` and `SemanticChartIndex::new` enforced only `dim >= 16` with no upper bound, allowing huge dimensions (e.g., `usize::MAX`) to trigger OOM inside `encode`.
   - Fix: introduce `MIN_EMBEDDING_DIM = 16` and `MAX_EMBEDDING_DIM = 16_384` and enforce `(MIN_EMBEDDING_DIM..=MAX_EMBEDDING_DIM).contains(&dim)` in both constructors.

4. **Cross-scope isolation on tampered deserialized `SemanticChartIndex` (`src/lib.rs`)**:
   - `SemanticChartIndex::search` emitted `doc.scope_id` verbatim without confirming it matched the enclosing `scopes` map key.
   - Fix: skip entries where `doc.scope_id != scope_id`. Also changed `insert_batch` counter increment to `saturating_add(1)`.

5. **Ignored reserved header flags in `decode_and_verify_bounded_frame` (`src/frame_encode_and_payload_bounds.rs`)**:
   - Bytes `[6..8]` (`flags LE`) are written as `0` by `encode_bounded_frame` but were never checked on decode (and are outside the payload-only checksum), allowing arbitrary mutation of header flag bytes.
   - Fix: add `FrameEncodeBoundsError::UnsupportedFlags { flags: u16 }` and reject non-zero `flags` on decode.

## Tests Added

- `crates/ef-encoder/tests/g140_encoder_audit_tests.rs` (5 tests covering non-finite/subnormal/extreme normalization, deserialized dimension mismatch, oversized dimension rejection, tampered cross-scope skipping, and non-zero reserved header flags).
