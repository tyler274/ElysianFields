# Cloud Distribution Manifest Contract

## Overview

Module `crates/ef-release-packager/src/cloud_distribution_manifest.rs` defines
deterministic, `wasm32`-clean cloud distribution manifest contracts across:

- `windows-x86_64`
- `macos-arm64`
- `linux-x86_64`
- `wasm-web`
- `android-apk`

## Reused Helpers

- `crate::sha256::{sha256_bytes, sha256_hex, validate_sha256_hex}`
- `crate::manifest::{Platform, validate_relative_bundle_path, validate_version}`

## Guarantees

1. **Safe Download Base URLs (`validate_download_base_url`)**: Accepts strict
   `https://`, loopback `http://`, or single-slash relative paths; rejects
   `javascript:`, non-loopback `http://`, userinfo, query/fragment secrets,
   backslashes, CR/LF, and `..` traversal.
2. **Bounded Checked Sizes**: Caps artifact count (`<= 32`), single artifact
   size (`<= 4 GiB`), and checked total sum (`<= 16 GiB`).
3. **Deterministic Canonical Output**: Sorts artifacts by `CloudTargetPlatform`
   and seals `manifest_sha256` over canonical serialized JSON.
4. **Kani Proof Harnesses**:
   - `kani_cloud_size_caps_prevent_overflow_and_bound_totals` (zero assumption escapes).
   - `kani_platform_completeness_mask_exact` (zero assumption escapes).
