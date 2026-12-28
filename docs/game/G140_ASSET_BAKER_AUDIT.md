# G140.360 Audit and Hardening: `ef-asset-baker`

Pure-ASCII audit and hardening of `crates/ef-asset-baker/src/` covering crate-wide `#![forbid(unsafe_code)]`, bounded key-art/audio/VRM dimensions, non-finite scale/pixel guards, GLB header `u32` overflow checks, path traversal safety, and manifest bounds.

## Findings & Fixes

1. **Pure-ASCII & panic hygiene (PASS)**: All 7 `src/*.rs` files are 100% pure ASCII with zero `.unwrap()`/`.expect()`/`panic!`, and `sanitize_card_id` prevents path traversal across emitted filenames.
2. **Crate-wide `#![forbid(unsafe_code)]` (`src/lib.rs`, FIXED)**:
   - Previously `#![forbid(unsafe_code)]` was declared only inside `asset_hash_and_lod_manifest_bounds.rs`; moved to `src/lib.rs` to enforce safety across the entire crate.
3. **Unbounded key-art PNG allocation & `NaN` pixel guard (`src/key_art.rs`, `src/pipeline.rs`, FIXED)**:
   - Added `MAX_KEY_ART_DIM = 4_096` and enforced `1..=MAX_KEY_ART_DIM` in both `bake_layered_key_art` and `AssetBakeConfig::validate`.
   - Guarded `clamp_u8` to return `0` on non-finite floats.
4. **Unbounded Voicebox PCM sample rate (`src/voicebox_baker.rs`, `src/pipeline.rs`, FIXED)**:
   - Added `MAX_VOICE_SAMPLE_RATE_HZ = 192_000` and enforced `1..=MAX_VOICE_SAMPLE_RATE_HZ` in both `bake_voicebox_pack` and `AssetBakeConfig::validate`.
5. **VRM scale upper bound, finite vertex bounds, and GLB `u32` checks (`src/vrm_rig_baker.rs`, `src/pipeline.rs`, FIXED)**:
   - Added `MAX_VRM_SCALE = 100.0` and enforced finite `(0.0, MAX_VRM_SCALE]` in `bake_19bone_vrm_summon_glb` and `AssetBakeConfig::validate`.
   - Verified `pos_min`/`pos_max` finiteness before JSON serialization.
   - Replaced unchecked GLB length additions and `as u32` casts in `pack_glb` with `checked_add` and `u32::try_from`.
6. **Manifest & Kani bounds verified (PASS)**:
   - `asset_hash_and_lod_manifest_bounds.rs` enforces lowercase 64-hex SHA-256 format, monotonic LOD triangle chains, and overflow-safe byte accumulation with zero-escape Kani proofs intact.

## Files Changed

- `crates/ef-asset-baker/src/lib.rs`: crate-root `#![forbid(unsafe_code)]`.
- `crates/ef-asset-baker/src/key_art.rs`: `MAX_KEY_ART_DIM` cap + `NaN`-safe `clamp_u8`.
- `crates/ef-asset-baker/src/voicebox_baker.rs`: `MAX_VOICE_SAMPLE_RATE_HZ` cap.
- `crates/ef-asset-baker/src/vrm_rig_baker.rs`: `MAX_VRM_SCALE` cap, finite `vec3_bounds` check, checked GLB chunk/total `u32` sizes.
- `crates/ef-asset-baker/src/pipeline.rs`: mirrored caps in `AssetBakeConfig::validate`.
- `crates/ef-asset-baker/tests/g140_asset_baker_audit_tests.rs`: 2 regression tests covering all bounds and manifest checks.
- `docs/game/G140_ASSET_BAKER_AUDIT.md`: this report.

## Gate Results (Offline, Locked, `CARGO_BUILD_JOBS=2`)

- `cargo fmt -p ef-asset-baker -- --check`: PASS
- `cargo clippy -j 2 -p ef-asset-baker --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 0.44s)
- `cargo test -j 2 -p ef-asset-baker --lib --test g140_asset_baker_audit_tests --test g140_asset_baker_qa_tests --test asset_hash_and_lod_manifest_bounds_tests --offline --locked`: PASS (7/7: lib 0/0, `asset_hash_and_lod_manifest_bounds_tests` 2/2 [0.00s], `g140_asset_baker_audit_tests` 2/2 [0.00s], `g140_asset_baker_qa_tests` 3/3 [0.07s]; build 8.52s)
- `python3 scripts/check_wall.py`: PASS (`3303 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`, `fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`)
- Clean-room diff scan: PASS (`CLEAN_ROOM_DIFF_OK added_lines=162`)
