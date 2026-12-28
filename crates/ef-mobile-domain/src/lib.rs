//! Headless Curie Mobile patient-owned domain crate (M3 Increment 2).
//!
//! Strictly product-isolated: ZERO dependencies on `bevy` and ZERO imports of `ef-clinic-*`.

#![forbid(unsafe_code)]

pub mod account;
pub mod for_my_doctor;
pub mod health;
pub mod privacy;
pub mod records;
pub mod touch_viewport_and_battery_tier_bounds;

pub use account::{
    AccountIncarnation, AccountScopedDraft, ConnectivityState, MobileAccountId,
    MobileAccountRecord, MobileAuthAuthority, MobileAuthError, MobileClientScreen,
    MobileDeviceAuthState, MobileEmail, MobileSessionId, MobileSessionRecord, OwedSignOut,
    SignInInvariantViolation, VerifiedMobileSession,
};
pub use for_my_doctor::{
    DoctorNote, DoctorSendRecord, ForMyDoctorError, ForMyDoctorWorkspace, FrozenSendSnapshot,
    FrozenSharedRecord, NoteSaveState, Part2ConsentConfirmation, PracticeLinkStatus,
    PracticeSendReceiver, SEND_IRREVERSIBLE_DISCLOSURE, SendDeliveryStatus, SendTransportOutcome,
    SharedInvariantViolation,
};
pub use health::{
    AccountFencedHealthBatch, DevicePushRegistration, HealthAdapterPlatform, HealthMetricKind,
    HealthSampleEntry, HealthSyncError, HealthTransactionalOutbox, HealthUploadReceipt,
    MobileHealthIngestStore, PushPlatform, PushTokenRegistry,
};
#[cfg(not(target_arch = "wasm32"))]
pub use privacy::FileReceiptJournal;
pub use privacy::{
    InMemoryReceiptJournal, JournalError, MobilePrivacyTarget, PortablePatientExport,
    PrivacyReceipt, PrivacyReceiptJournal, PutReceiptOutcome, RestrictionJobError,
    RestrictionJobReport, RestrictionOperation, apply_privacy_receipt, run_restore_replay_gate,
};
pub use records::{
    ClinicalRecordBucket, ConfidentialityTag, FailedImportItem, ImportSourceKind,
    IncomingBatchItem, MAX_SHL_URI_BYTES, PART2_REDISCLOSURE_NOTICE, PatientRecord,
    PatientRecordStore, PkceS256Challenge, PortalConnection, PortalLinkState, PortalVendor,
    RecordImportError, SavepointBatchReport, SmartHealthLinkPayload, decode_base64url,
    encode_base64url,
};
pub use touch_viewport_and_battery_tier_bounds::{
    BALANCED_FPS_CAP, CRITICAL_FPS_CAP, FULL_BATTERY_FPS_CAP, InnerViewportPx, MAX_BATTERY_PCT,
    MAX_THUMB_TARGET_PX, MIN_THUMB_TARGET_PX, MOBILE_BOUNDS_KANI_HARNESS_COUNT, MobileBoundsError,
    MobileThermalTier, SAVER_FPS_CAP, SafeAreaInsetsPx, battery_fps_cap_pure,
    clamp_battery_pct_pure, clamp_thumb_target_px_pure, compute_inner_viewport_checked,
    compute_inner_viewport_pure, effective_mobile_fps_cap_pure, thermal_fps_cap_pure,
    validate_battery_pct, validate_thumb_target_px,
};
