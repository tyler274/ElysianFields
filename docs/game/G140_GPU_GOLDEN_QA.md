# G140 GPU Golden QA Report

## Scope

- Crate: `ef-gpu-golden`
- Owned test file: `crates/ef-gpu-golden/tests/g140_gpu_golden_qa_tests.rs`
- Owned doc file: `docs/game/G140_GPU_GOLDEN_QA.md`
- Source edits: none

## Verified Invariants

1. **Perceptual/PSNR Thresholds and Pixel Rectangle Bounds**
   - Verified `clamp_u32` across below-min, min, interior, max, and above-max inputs.
   - Verified `check_psnr_meets_threshold` and `ratchet_psnr_floor_cdb` clamp values above `MAX_PSNR_THRESHOLD_CDB` (10,000 cDB) and reject regressions below the floor.
   - Verified `GoldenImageDimensions::new` and `validate_golden_image_dims` accept exact `1x1` and `1024x1024` bounds and reject zero height and height above `MAX_GOLDEN_IMAGE_DIM`.
   - Verified `validate_rect_in_image` accepts full-image rects and rejects zero height, `y + height` overflow, bottom out-of-bounds, and invalid image dimensions.
2. **Golden Manifest Parsing and Mismatch Rejections**
   - Verified `capture_golden_baseline` rejects resolutions above `MAX_GOLDEN_IMAGE_DIM`.
   - Verified `verify_against_goldens` rejects negative, `NaN`, `+Inf`, and `-Inf` perturbations (`InvalidParameter`), `ResolutionMismatch`, `UnsupportedSchemaVersion`, tampered `ManifestHashMismatch`, and malformed JSON (`GpuGoldenError::Json`).
3. **Backend Deduplication and Deterministic Report Hashing**
   - Verified duplicate backend targets passed to `capture_golden_baseline` deduplicate cleanly to `CanonicalDiffScene::ALL.len()` entries.
   - Verified repeated clean `verify_against_goldens` calls yield identical `report_hash`, while regressed verification changes `report_hash`.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-gpu-golden -- --check`
- `cargo clippy -j 2 -p ef-gpu-golden --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-gpu-golden --offline --locked`
- `cargo test -j 2 -p ef-gpu-golden --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
