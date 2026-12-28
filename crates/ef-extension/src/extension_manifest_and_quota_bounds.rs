#![forbid(unsafe_code)]
//! Pure-integer manifest permission bitmask validation, memory/fuel quota clamping,
//! and monotonic API version compatibility bounds for `ef-extension`.
//!
//! Zero floats, zero unordered maps, zero clocks, zero randomness, zero local hash
//! helpers, and `wasm32`-clean. Reuses existing bundle-size, locale-count, and
//! storage-area definitions from `crate::manifest` and `crate::session`.

use core::fmt;

use thiserror::Error;

use crate::manifest::{
    MV3_POPUP_MAX_BYTES, MV3_POPUP_STRICT_UNCOMPRESSED_BYTES, POPUP_REQUIRED_LOCALES,
    POPUP_RTL_LOCALES,
};
use crate::session::ChromeStorageArea;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const EXTENSION_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Required Chrome extension manifest version.
pub const MV3_MANIFEST_VERSION: u32 = 3;

/// Permission bit: volatile in-memory session storage (`chrome.storage.session`).
pub const PERM_SESSION_STORAGE: u32 = 1 << 0;
/// Permission bit: least-privilege `optional_host_permissions` grant.
pub const PERM_OPTIONAL_HOST_ACCESS: u32 = 1 << 1;
/// Permission bit: active tab scoping on explicit user gesture.
pub const PERM_ACTIVE_TAB: u32 = 1 << 2;
/// Permission bit: service-worker alarm wakeup for session expiry sweep.
pub const PERM_ALARMS: u32 = 1 << 3;
/// Permission bit: declared named read-only connector job dispatch.
pub const PERM_DECLARED_READ_JOBS: u32 = 1 << 4;
/// Permission bit: local-hash quick-capture triage with zero raw PHI persistence.
pub const PERM_LOCAL_HASH_TRIAGE: u32 = 1 << 5;
/// Permission bit: mandatory billing and payment field redaction pipeline.
pub const PERM_BILLING_REDACTION: u32 = 1 << 6;
/// Permission bit: offline WebAssembly execution under `'wasm-unsafe-eval'`.
pub const PERM_OFFLINE_WASM: u32 = 1 << 7;

/// Closed allowlist mask of all recognized extension permission bits.
pub const KNOWN_EXTENSION_PERMISSIONS_MASK: u32 = PERM_SESSION_STORAGE
    | PERM_OPTIONAL_HOST_ACCESS
    | PERM_ACTIVE_TAB
    | PERM_ALARMS
    | PERM_DECLARED_READ_JOBS
    | PERM_LOCAL_HASH_TRIAGE
    | PERM_BILLING_REDACTION
    | PERM_OFFLINE_WASM;

/// Baseline security permission bits required for a compliant extension manifest.
pub const REQUIRED_SECURITY_PERMISSIONS_MASK: u32 = PERM_SESSION_STORAGE | PERM_BILLING_REDACTION;

/// Minimum allowed runtime memory quota in bytes (64 KiB).
pub const MIN_MEMORY_QUOTA_BYTES: u64 = 65_536;
/// Default runtime memory quota in bytes (4 MiB).
pub const DEFAULT_MEMORY_QUOTA_BYTES: u64 = 4_194_304;
/// Hard upper bound on runtime memory quota in bytes (64 MiB).
pub const MAX_MEMORY_QUOTA_BYTES: u64 = 67_108_864;

/// Minimum allowed execution fuel quota in discrete instructions.
pub const MIN_FUEL_QUOTA: u64 = 1_000;
/// Default execution fuel quota in discrete instructions.
pub const DEFAULT_FUEL_QUOTA: u64 = 500_000;
/// Hard upper bound on execution fuel quota in discrete instructions.
pub const MAX_FUEL_QUOTA: u64 = 10_000_000;

/// Decision D2 popup bundle ceiling reused from `crate::manifest` (1.0 MiB).
pub const MAX_POPUP_BUNDLE_BYTES: u64 = MV3_POPUP_MAX_BYTES as u64;
/// Strict uncompressed popup bundle ceiling reused from `crate::manifest` (20 KiB).
pub const STRICT_POPUP_BUNDLE_BYTES: u64 = MV3_POPUP_STRICT_UNCOMPRESSED_BYTES as u64;

/// Required popup locale count reused from `crate::manifest`.
pub const EXPECTED_POPUP_LOCALE_COUNT: u32 = POPUP_REQUIRED_LOCALES.len() as u32;
/// Required RTL popup locale count reused from `crate::manifest`.
pub const EXPECTED_POPUP_RTL_LOCALE_COUNT: u32 = POPUP_RTL_LOCALES.len() as u32;

/// Current host extension protocol API version components.
pub const CURRENT_API_MAJOR: u32 = 1;
pub const CURRENT_API_MINOR: u32 = 3;
pub const CURRENT_API_PATCH: u32 = 0;

/// Semantic API version triple ordered lexicographically `(major, minor, patch)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ExtensionApiVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl ExtensionApiVersion {
    /// Constructs a new API version triple.
    #[must_use]
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// Returns the current host API version.
    #[must_use]
    pub const fn current() -> Self {
        Self {
            major: CURRENT_API_MAJOR,
            minor: CURRENT_API_MINOR,
            patch: CURRENT_API_PATCH,
        }
    }

    /// Returns `true` when `self >= other` in lexicographic `(major, minor, patch)` order.
    #[must_use]
    pub const fn is_at_least(self, other: Self) -> bool {
        if self.major != other.major {
            return self.major > other.major;
        }
        if self.minor != other.minor {
            return self.minor > other.minor;
        }
        self.patch >= other.patch
    }

    /// Returns `true` when `self` does not regress below `previous`.
    #[must_use]
    pub const fn is_monotonic_upgrade_from(self, previous: Self) -> bool {
        self.is_at_least(previous)
    }
}

impl fmt::Display for ExtensionApiVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Clamped integer quota bounds enforced on an extension execution context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtensionQuotaBounds {
    pub memory_bytes: u64,
    pub fuel_units: u64,
    pub popup_budget_bytes: u64,
}

/// Fail-closed validation errors for extension manifest permissions, storage, budgets, and API version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ExtensionQuotaError {
    #[error("manifest_version must be 3, got {version}")]
    InvalidManifestVersion { version: u32 },
    #[error("unknown extension permission bits rejected: 0x{unknown_bits:08x}")]
    UnknownPermissionBits { unknown_bits: u32 },
    #[error("missing required security permission bits: 0x{missing_bits:08x}")]
    MissingRequiredSecurityPermission { missing_bits: u32 },
    #[error("non-session storage area is forbidden for extension credentials")]
    NonSessionStorageAreaForbidden,
    #[error("popup bundle size {actual_bytes} B exceeds limit {limit_bytes} B")]
    PopupBudgetExceeded { actual_bytes: u64, limit_bytes: u64 },
    #[error("API major version mismatch: host={host_major}, extension={extension_major}")]
    ApiMajorMismatch {
        host_major: u32,
        extension_major: u32,
    },
    #[error("host API version {host} is older than required minimum {required_min}")]
    ApiVersionTooOld {
        host: ExtensionApiVersion,
        required_min: ExtensionApiVersion,
    },
    #[error("API version regression rejected: previous={previous}, next={next}")]
    ApiVersionRegression {
        previous: ExtensionApiVersion,
        next: ExtensionApiVersion,
    },
}

/// Validated pure-integer manifest summary and enforced quota envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidatedExtensionManifest {
    pub manifest_version: u32,
    pub permissions_mask: u32,
    pub api_version: ExtensionApiVersion,
    pub quotas: ExtensionQuotaBounds,
    pub storage_area: ChromeStorageArea,
    pub locale_count: u32,
    pub rtl_locale_count: u32,
}

/// Pure `const fn` integer clamp without depending on unstable `const Ord::clamp`.
#[must_use]
pub const fn clamp_u64(value: u64, lo: u64, hi: u64) -> u64 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Validates a permission bitmask fail-closed against `KNOWN_EXTENSION_PERMISSIONS_MASK`.
pub const fn validate_permission_mask(raw_mask: u32) -> Result<u32, ExtensionQuotaError> {
    let unknown_bits = raw_mask & !KNOWN_EXTENSION_PERMISSIONS_MASK;
    if unknown_bits != 0 {
        return Err(ExtensionQuotaError::UnknownPermissionBits { unknown_bits });
    }
    Ok(raw_mask)
}

/// Validates that `raw_mask` contains only known bits and includes all required security bits.
pub const fn validate_security_permissions(raw_mask: u32) -> Result<u32, ExtensionQuotaError> {
    let valid_mask = match validate_permission_mask(raw_mask) {
        Ok(mask) => mask,
        Err(err) => return Err(err),
    };
    let missing_bits = REQUIRED_SECURITY_PERMISSIONS_MASK & !valid_mask;
    if missing_bits != 0 {
        return Err(ExtensionQuotaError::MissingRequiredSecurityPermission { missing_bits });
    }
    Ok(valid_mask)
}

/// Accepts only volatile `ChromeStorageArea::SessionMemoryOnly`, rejecting disk/cloud areas fail-closed.
pub const fn validate_storage_area(
    area: ChromeStorageArea,
) -> Result<ChromeStorageArea, ExtensionQuotaError> {
    match area {
        ChromeStorageArea::SessionMemoryOnly => Ok(ChromeStorageArea::SessionMemoryOnly),
        ChromeStorageArea::LocalDisk | ChromeStorageArea::SyncCloud => {
            Err(ExtensionQuotaError::NonSessionStorageAreaForbidden)
        }
    }
}

/// Clamps a requested memory quota into `[MIN_MEMORY_QUOTA_BYTES, MAX_MEMORY_QUOTA_BYTES]`.
#[must_use]
pub const fn clamp_memory_quota_bytes(requested_bytes: u64) -> u64 {
    clamp_u64(
        requested_bytes,
        MIN_MEMORY_QUOTA_BYTES,
        MAX_MEMORY_QUOTA_BYTES,
    )
}

/// Clamps a requested execution fuel quota into `[MIN_FUEL_QUOTA, MAX_FUEL_QUOTA]`.
#[must_use]
pub const fn clamp_fuel_quota(requested_fuel: u64) -> u64 {
    clamp_u64(requested_fuel, MIN_FUEL_QUOTA, MAX_FUEL_QUOTA)
}

/// Returns the active popup bundle byte limit (`STRICT_POPUP_BUNDLE_BYTES` when `strict` is true).
#[must_use]
pub const fn popup_bundle_limit_bytes(strict: bool) -> u64 {
    if strict {
        STRICT_POPUP_BUNDLE_BYTES
    } else {
        MAX_POPUP_BUNDLE_BYTES
    }
}

/// Clamps a requested popup bundle budget into `[0, popup_bundle_limit_bytes(strict)]`.
#[must_use]
pub const fn clamp_popup_budget_bytes(requested_bytes: u64, strict: bool) -> u64 {
    clamp_u64(requested_bytes, 0, popup_bundle_limit_bytes(strict))
}

/// Clamps all memory, fuel, and popup quotas deterministically.
#[must_use]
pub const fn clamp_extension_quotas(
    requested_memory_bytes: u64,
    requested_fuel_units: u64,
    requested_popup_bytes: u64,
    strict_popup: bool,
) -> ExtensionQuotaBounds {
    ExtensionQuotaBounds {
        memory_bytes: clamp_memory_quota_bytes(requested_memory_bytes),
        fuel_units: clamp_fuel_quota(requested_fuel_units),
        popup_budget_bytes: clamp_popup_budget_bytes(requested_popup_bytes, strict_popup),
    }
}

/// Checks same-major compatibility requiring `host >= extension_min`.
pub const fn check_api_version_compatibility(
    host: ExtensionApiVersion,
    extension_min: ExtensionApiVersion,
) -> Result<ExtensionApiVersion, ExtensionQuotaError> {
    if host.major != extension_min.major {
        return Err(ExtensionQuotaError::ApiMajorMismatch {
            host_major: host.major,
            extension_major: extension_min.major,
        });
    }
    if !host.is_at_least(extension_min) {
        return Err(ExtensionQuotaError::ApiVersionTooOld {
            host,
            required_min: extension_min,
        });
    }
    Ok(host)
}

/// Enforces monotonic non-decreasing API version progression (`next >= previous`).
pub const fn check_api_version_monotonic(
    previous: ExtensionApiVersion,
    next: ExtensionApiVersion,
) -> Result<ExtensionApiVersion, ExtensionQuotaError> {
    if !next.is_monotonic_upgrade_from(previous) {
        return Err(ExtensionQuotaError::ApiVersionRegression { previous, next });
    }
    Ok(next)
}

/// Validates manifest version, permission bitmask, storage area, API version compatibility,
/// and popup budget fail-closed while clamping memory and fuel quotas into safe bounds.
#[allow(clippy::too_many_arguments)]
pub const fn validate_extension_manifest_bounds(
    manifest_version: u32,
    raw_permissions_mask: u32,
    storage_area: ChromeStorageArea,
    host_api: ExtensionApiVersion,
    extension_min_api: ExtensionApiVersion,
    requested_memory_bytes: u64,
    requested_fuel_units: u64,
    actual_popup_bytes: u64,
    strict_popup: bool,
) -> Result<ValidatedExtensionManifest, ExtensionQuotaError> {
    if manifest_version != MV3_MANIFEST_VERSION {
        return Err(ExtensionQuotaError::InvalidManifestVersion {
            version: manifest_version,
        });
    }
    let permissions_mask = match validate_security_permissions(raw_permissions_mask) {
        Ok(mask) => mask,
        Err(err) => return Err(err),
    };
    let validated_storage = match validate_storage_area(storage_area) {
        Ok(area) => area,
        Err(err) => return Err(err),
    };
    let api_version = match check_api_version_compatibility(host_api, extension_min_api) {
        Ok(ver) => ver,
        Err(err) => return Err(err),
    };
    let popup_limit = popup_bundle_limit_bytes(strict_popup);
    if actual_popup_bytes > popup_limit {
        return Err(ExtensionQuotaError::PopupBudgetExceeded {
            actual_bytes: actual_popup_bytes,
            limit_bytes: popup_limit,
        });
    }
    let quotas = clamp_extension_quotas(
        requested_memory_bytes,
        requested_fuel_units,
        actual_popup_bytes,
        strict_popup,
    );
    Ok(ValidatedExtensionManifest {
        manifest_version,
        permissions_mask,
        api_version,
        quotas,
        storage_area: validated_storage,
        locale_count: EXPECTED_POPUP_LOCALE_COUNT,
        rtl_locale_count: EXPECTED_POPUP_RTL_LOCALE_COUNT,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_permission_bitmask_and_quota_clamping() {
        let raw_mask: u32 = kani::any();
        match validate_permission_mask(raw_mask) {
            Ok(mask) => {
                assert!(mask == raw_mask);
                assert!((mask & !KNOWN_EXTENSION_PERMISSIONS_MASK) == 0);
            }
            Err(ExtensionQuotaError::UnknownPermissionBits { unknown_bits }) => {
                assert!(unknown_bits != 0);
                assert!((unknown_bits & KNOWN_EXTENSION_PERMISSIONS_MASK) == 0);
                assert!((raw_mask & unknown_bits) == unknown_bits);
            }
            Err(_) => assert!(false),
        }

        let requested_memory: u64 = kani::any();
        let requested_fuel: u64 = kani::any();
        let requested_popup: u64 = kani::any();
        let strict_popup: bool = kani::any();
        let limit = popup_bundle_limit_bytes(strict_popup);

        let clamped = clamp_extension_quotas(
            requested_memory,
            requested_fuel,
            requested_popup,
            strict_popup,
        );
        assert!(clamped.memory_bytes >= MIN_MEMORY_QUOTA_BYTES);
        assert!(clamped.memory_bytes <= MAX_MEMORY_QUOTA_BYTES);
        assert!(clamped.fuel_units >= MIN_FUEL_QUOTA);
        assert!(clamped.fuel_units <= MAX_FUEL_QUOTA);
        assert!(clamped.popup_budget_bytes <= limit);

        let reclamped = clamp_extension_quotas(
            clamped.memory_bytes,
            clamped.fuel_units,
            clamped.popup_budget_bytes,
            strict_popup,
        );
        assert!(reclamped == clamped);
    }

    #[kani::proof]
    fn kani_api_version_compatibility_monotonic() {
        let host = ExtensionApiVersion::new(kani::any(), kani::any(), kani::any());
        let ext_min = ExtensionApiVersion::new(kani::any(), kani::any(), kani::any());
        let next = ExtensionApiVersion::new(kani::any(), kani::any(), kani::any());

        let compat = check_api_version_compatibility(host, ext_min);
        assert!(compat.is_ok() == (host.major == ext_min.major && host.is_at_least(ext_min)));

        let mono = check_api_version_monotonic(host, next);
        assert!(mono.is_ok() == next.is_monotonic_upgrade_from(host));

        if compat.is_ok() && mono.is_ok() && next.major == host.major {
            assert!(check_api_version_compatibility(next, ext_min).is_ok());
        }
    }
}
