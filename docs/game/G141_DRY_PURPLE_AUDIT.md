# G141.15 Purple-Team & Invariant Audit: `ef-core` DRY Consolidations

Ticket: `DAB-2913` (`[G141.15]`)
Branch: `feat/g141-dry-purple-audit` (off `21ca3a9f`)
Crate: `crates/ef-core` (test + doc only; zero edits to `Cargo.toml`, `Cargo.lock`, or `src/pcm.rs`)

## Scope

Independent purple-team regression audit of the Wave G141 `ef-core` SSOT primitives:

- `ef_core::digest::{Sha256, sha256, sha256_hex}`
- `ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64, fnv1a_64_str, fnv1a_64_update}`
- `ef_core::prng::SplitMix64`
- `ef_core::pcm::{WAV_HEADER_BYTES, encode_wav_pcm_s16le, parse_wav_header}`

## Test Suite Added

`crates/ef-core/tests/g141_dry_purple_audit.rs` (`#![forbid(unsafe_code)]`, 4 tests):

1. `sha256_fips_vectors_chunk_splits_and_clone_finalize_isolation`:
   - Verified official NIST/FIPS 180-4 vectors for `""`, `"abc"`, `"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"`, and 1,000,000 `'a'` bytes streamed in 1,000-byte chunks (`cdc76e5c...`).
   - Verified streaming vs one-shot equivalence across lengths `[0, 1, 55, 56, 63, 64, 65, 119, 120, 127, 128, 129, 257]` and chunk sizes `[1, 2, 7, 55, 56, 63, 64, 65]` interleaved with empty `0`-byte updates.
   - Verified `Clone` + `finalize()` idempotency and isolation from continued `update()` calls on the original hasher.
2. `fnv1a_64_vectors_and_multi_chunk_associativity`:
   - Verified standard FNV-1a 64-bit vectors (`""`, `"a"`, `"foobar"`) and `fnv1a_64_str`.
   - Verified multi-chunk associativity over a 4,099-byte payload across chunk sizes `[1, 3, 7, 17, 64, 513, 4099]` interleaved with empty updates.
3. `splitmix64_determinism_divergence_and_unit_f64_bounds`:
   - Verified identical 256-sample sequences and final internal states for equal seeds and divergence for adjacent seeds.
   - Verified 10,000 consecutive `next_f64_unit()` samples are finite, non-trivial, and strictly within `[0.0, 1.0)`.
4. `encode_wav_pcm_s16le_clamping_empty_and_header_invariants`:
   - Verified empty input produces an exact 44-byte canonical RIFF/WAVE header passing `parse_wav_header` with `data_bytes == 0`.
   - Verified `NaN` -> `0`, `+Inf` -> `+32767`, `-Inf` -> `-32767`, `+1000.0` -> `+32767`, `-1000.0` -> `-32767`, and `+/-0.0` -> `0`, with valid header metadata (`sample_rate_hz`, `channels`, `block_align`, `byte_rate`, `data_bytes`).

## Security-Invariant Preservation Findings

- **Pass**: `Sha256::finalize(self)` consumes ownership by value, making post-finalize mutation impossible at compile time while `Clone` produces isolated snapshots.
- **Pass**: `SplitMix64::next_f64_unit()` shifts down to 53 mantissa bits before scaling by `2^-53`, guaranteeing exact IEEE-754 representation strictly inside `[0.0, 1.0)`.
- **Pass**: `encode_wav_pcm_s16le` clamps symmetrically to `[-32767, +32767]` and maps `NaN` to `0`, preventing wraparound to `i16::MIN` or non-finite propagation.
- **Non-blocking observations**:
  - `Sha256` stores `total_bytes: u64` and uses `wrapping_mul(8)` for the FIPS 180-4 64-bit length field (`mod 2^64`). It does not clear internal state on `Drop` (appropriate for public non-secret digests; authentication secrets are cleared by callers such as `ef-pgwire`).
  - `encode_wav_pcm_s16le` relies on `parse_wav_header` to reject `channels == 0` or `sample_rate_hz == 0` on decode; callers supplying metadata should validate non-zero values before encoding.

## Verification

Gates run with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-core -- --check`: PASS
- `cargo clippy -j 2 -p ef-core --all-targets --offline --locked -- -D warnings`: PASS (0 warnings, 1.54s)
- `cargo test -j 2 -p ef-core --lib --tests --offline --locked`: PASS (`36/36`: lib 18, `core_invariants` 5, `g140_core_audit_tests` 4, `g141_dry_purple_audit` 4, `spoiler_norm_purple_audit` 3, `spoiler_norm_tests` 2)
- `python3 scripts/check_wall.py`: PASS (`3512 file(s) scanned, 0 violations`)
