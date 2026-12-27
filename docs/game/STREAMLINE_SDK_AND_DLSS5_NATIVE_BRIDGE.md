# Streamline SDK ABI & DLSS 5 Native Bridge

Clean-room Rust contract in
`crates/ef-upscaler-framegen-bridge/src/streamline_dlss5.rs` mapping published
MIT Streamline `2.14.16` numeric feature/buffer identifiers (`sl_core_types.h`)
without copying any vendor source code or requiring proprietary runtime blobs.

## Public Header Status

- Inspected MIT headers (`NVIDIA-RTX/Streamline` commit `625db07d4bca5abc67d781c42af7e7fb0761f1b6`, SDK `2.14.16`):
  `sl.h`, `sl_consts.h`, `sl_core_types.h`, `sl_dlss.h`, `sl_dlss_d.h`,
  `sl_dlss_g.h`, `sl_reflex.h`, `sl_pcl.h`, `sl_result.h`, `sl_version.h`.
- `kFeatureDLSS_NR = 1004` and uplift buffer tags (`70..=72`) are present in
  `sl_core_types.h`.
- `sl_dlss_nr.h` is **not** yet published in that public MIT repository commit;
  therefore `Dlss5NeuralGuideConfig` and extension buffer tags
  (`>= 0x8000_0000`) are explicitly marked forward-compatible clean-room
  contracts.

## Key Types

- `StreamlineFeatureId`: `DlssSr (0)`, `Nis (2)`, `Reflex (3)`, `Pcl (4)`,
  `DlssFg (1000)`, `DlssRr (1001)`, `DirectSr (1003)`,
  `Dlss5NeuralRender (1004)`.
- `StreamlineBufferType` & `StreamlineResourceTag`: published depth, motion,
  albedo, normal/roughness, hit-distance, reactive/transparency, SSS/refraction,
  and uplift tags, plus clean-room extensions `SemanticMaterialGuide`
  (`0x8000_0001`) and `NeuralRadianceHistory` (`0x8000_0002`).
- `StreamlineCommonConstants`: row-major camera/reprojection matrices, jitter,
  viewport, planes, FOV, aspect ratio, reversed-Z, reset, and frame index with
  finite validation.
- `Dlss5NeuralGuideConfig`: 7-class semantic material table (`Skin`, `Hosiery`,
  `Velvet`, `Satin`, `ClearVinyl`, `Gemstone`, `Foil`), artist style-lock and
  multi-bounce weights in `0..=10_000` BPS, temporal reset flags, and explicit
  rejection of `allow_spatial_radius_halving = true`.
- `StreamlineRuntimeMode`: defaults to `NativeBevySolariNeuralPath` (zero
  proprietary binaries); `DynamicStreamlineSdk` probes `SL_SDK_DIR` / `DLSS_SDK`
  and fails closed when absent (and on `wasm32-unknown-unknown`).

## Kani Proof Harnesses

- `kani_dlss5_style_lock_and_spatial_halving_guard` (zero assumption escapes).
- `kani_streamline_feature_ids_and_extension_tags_disjoint` (zero assumption escapes).
