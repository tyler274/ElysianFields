# G140 Ray-Traced Audio and Acoustic Thunder Delay QA

Integration QA suite added at
`crates/ef-spatial-audio-director/tests/g140_raytraced_audio_thunder_qa_tests.rs`
exercising `ef-spatial-audio-director` public APIs.

## Verified Invariants

1. **Exact Integer Thunder Crack Delay**:
   - Checks `distance_m * 1_000 / 343` ms (`SPEED_OF_SOUND_INT_MPS = 343`)
     across 11 near/mid/far strikes from `0 m` to `50_000 m`.
   - Verifies canonical checkpoints (`85m -> 247ms`, `343m -> 1_000ms`,
     `686m -> 2_000ms`, `1_029m -> 3_000ms`, `34_300m -> 100_000ms`), strict
     monotonic delay ordering, fail-closed rejection at `50_001 m`, and
     overflow-safe `u64::MAX` clamping to `MAX_THUNDER_DELAY_MS`.
2. **Active Emitter Pool Saturation Safety**:
   - Fills a pool to `MAX_ACTIVE_EMITTERS` (`256`), verifies overflow rejection
     with `SpatialAudioBoundsError::EmitterCapExceeded`, drains back to `0`, and
     verifies underflow rejection with `NoActiveEmitterToRelease`.
3. **Attenuation Gain Clamping & 3D Spatial Pan Consistency**:
   - Validates `0..=10_000` bps clamping, fail-closed rejection above `10_000`,
     monotonically non-increasing multi-hop integer scaling, and finite
     monotonic distance attenuation / air absorption across `5 m`, `20 m`, and
     `80 m` in `compute_spatial_pan` and `compute_air_absorption_gain`.
