# `ef-extension` Manifest Permission and Quota Bounds

Pure-integer, `#![forbid(unsafe_code)]`, `wasm32`-clean bounds module added at
`crates/ef-extension/src/extension_manifest_and_quota_bounds.rs`.

## Reused Crate Definitions

- `crate::manifest::MV3_POPUP_MAX_BYTES` (Decision D2 popup bundle ceiling, 1 MiB)
- `crate::manifest::MV3_POPUP_STRICT_UNCOMPRESSED_BYTES` (strict popup ceiling, 20 KiB)
- `crate::manifest::POPUP_REQUIRED_LOCALES` (12 required locales)
- `crate::manifest::POPUP_RTL_LOCALES` (2 required RTL locales)
- `crate::session::ChromeStorageArea` (memory-only `SessionMemoryOnly` check)

## Guarantees

1. **Fail-Closed Permission Bitmask**: `validate_permission_mask` rejects any bit
   outside `KNOWN_EXTENSION_PERMISSIONS_MASK` (`0x0000_00FF`). `validate_security_permissions`
   additionally requires `PERM_SESSION_STORAGE | PERM_BILLING_REDACTION`.
2. **Storage Area Policy**: `validate_storage_area` accepts only
   `ChromeStorageArea::SessionMemoryOnly` and rejects `LocalDisk` and `SyncCloud`.
3. **Deterministic Quota Clamping**: `clamp_extension_quotas` clamps memory bytes to
   `[65_536, 67_108_864]`, execution fuel to `[1_000, 10_000_000]`, and popup budget to
   `[0, limit]` (idempotent). `validate_extension_manifest_bounds` rejects oversized
   popup bundles fail-closed with `ExtensionQuotaError::PopupBudgetExceeded`.
4. **Monotonic API Version Compatibility**: `check_api_version_compatibility` requires
   matching major version and `host >= extension_min`. `check_api_version_monotonic`
   rejects any `(major, minor, patch)` regression.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses (`EXTENSION_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_permission_bitmask_and_quota_clamping`
- `kani_api_version_compatibility_monotonic`
