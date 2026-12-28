//! Headless protocol, security verifier, memory-only session store, declared named read
//! validator, and billing redactor for the Elysian Fields Chrome MV3 extension (`EF-EXT-0001`).

#![forbid(unsafe_code)]

pub mod extension_manifest_and_quota_bounds;
pub mod jobs;
pub mod manifest;
pub mod redaction;
pub mod session;
pub mod sha256;

pub use extension_manifest_and_quota_bounds::{
    CURRENT_API_MAJOR, CURRENT_API_MINOR, CURRENT_API_PATCH, DEFAULT_FUEL_QUOTA,
    DEFAULT_MEMORY_QUOTA_BYTES, EXPECTED_POPUP_LOCALE_COUNT, EXPECTED_POPUP_RTL_LOCALE_COUNT,
    EXTENSION_BOUNDS_KANI_HARNESS_COUNT, ExtensionApiVersion, ExtensionQuotaBounds,
    ExtensionQuotaError, KNOWN_EXTENSION_PERMISSIONS_MASK, MAX_FUEL_QUOTA, MAX_MEMORY_QUOTA_BYTES,
    MAX_POPUP_BUNDLE_BYTES, MIN_FUEL_QUOTA, MIN_MEMORY_QUOTA_BYTES, MV3_MANIFEST_VERSION,
    PERM_ACTIVE_TAB, PERM_ALARMS, PERM_BILLING_REDACTION, PERM_DECLARED_READ_JOBS,
    PERM_LOCAL_HASH_TRIAGE, PERM_OFFLINE_WASM, PERM_OPTIONAL_HOST_ACCESS, PERM_SESSION_STORAGE,
    REQUIRED_SECURITY_PERMISSIONS_MASK, STRICT_POPUP_BUNDLE_BYTES, ValidatedExtensionManifest,
    check_api_version_compatibility, check_api_version_monotonic, clamp_extension_quotas,
    clamp_fuel_quota, clamp_memory_quota_bytes, clamp_popup_budget_bytes, clamp_u64,
    popup_bundle_limit_bytes, validate_extension_manifest_bounds, validate_permission_mask,
    validate_security_permissions, validate_storage_area,
};
pub use jobs::{DeclaredReadOperation, JobValidationError, LeasedReadJob};
pub use manifest::{
    ExtensionAuditReport, ExtensionAuditViolation, MV3_POPUP_MAX_BYTES,
    MV3_POPUP_STRICT_UNCOMPRESSED_BYTES, POPUP_REQUIRED_LOCALES, POPUP_RTL_LOCALES,
    PopupParityReport, audit_extension_package, audit_popup_parity,
};
pub use redaction::{
    ExtensionOutbox, OutboxEntry, OutboxError, OutboxStatus, RedactedPayload, RedactionReport,
    redact_and_receipt, verify_payload_receipt,
};
pub use session::{
    ChromeStorageArea, MemoryOnlySessionStore, PairingState, SessionCredentials, SessionError,
};
pub use sha256::{sha256_bytes, sha256_hex};
