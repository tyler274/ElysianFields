# `ef-bevy-web-app` Viewport and Storage-Quota Bounds

Pure-integer, crate-root `#![forbid(unsafe_code)]`, `wasm32`-clean bounds module at
`crates/ef-bevy-web-app/src/web_viewport_and_storage_bounds.rs`.

## Reused Crate Definitions

- `crate::config::MIN_CANVAS_WIDTH` (`320`) as `MIN_WEB_VIEWPORT_DIM`

## Guarantees

1. **Web Viewport Dimension Clamping**: `clamp_web_viewport_dim` clamps width and
   height into `[320, 7_680]`. `WebViewportDims::validate` fails closed outside bounds
   and computes exact `u64` pixel counts.
2. **Local-Storage Quota Ceiling**: `clamp_storage_quota_bytes` clamps quotas into
   `[0, 52_428_800]` bytes (default `5_242_880`, 5 MiB).
3. **Exact Used/Free Conservation**: `WebStorageQuotaLedger` and
   `validate_storage_ledger` enforce `used_bytes + free_bytes == quota_bytes` across
   writes and releases with zero overflow or underflow.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`BEVY_WEB_APP_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_web_viewport_dim_clamping_and_pixel_bounds`
- `kani_storage_quota_clamping_and_used_free_conservation`
