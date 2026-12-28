#![forbid(unsafe_code)]
//! M1 Bevy 0.20.1 mobile lifecycle prototype and platform adapter contracts
//! for Android and iOS.
//!
//! Domain state machines and platform adapter traits remain strictly independent
//! of rendering entities and view lifetimes; [`plugin::MobileLifecyclePrototypePlugin`]
//! binds them into a headless Bevy 0.20.1 application for deterministic verification.

pub mod deep_link;
pub mod health;
pub mod lifecycle;
pub mod lifecycle_and_memory_bounds;
pub mod notifications;
pub mod plugin;
pub mod secure_storage;
pub mod state_restore;
pub mod viewport;

pub use deep_link::{
    DeepLinkError, DeepLinkIntent, DeepLinkResolution, DeepLinkRoute, MAX_DEEP_LINK_URI_LEN,
    SignInToken, TokenValidationError,
};
pub use health::{
    DeniedRecoveryAction, HealthAccessAdapter, HealthCoordinator, HealthError, HealthMetricKind,
    HealthPermissionState, HealthPlatform, HealthSample, HealthSampleValue, HealthUiOutcome,
    MockHealthAdapter, MockPromptDecision, SampleProvenance,
};
pub use lifecycle::{
    AppLifecycleEvent, AppLifecycleState, LifecycleController, LifecycleTransitionError,
    RenderTickOutcome,
};
pub use lifecycle_and_memory_bounds::{
    CACHE_RETENTION_BPS_BASE, DEFAULT_RESUME_TIMEOUT_MS, LifecycleBoundsError,
    MAX_CACHE_BUDGET_BYTES, MAX_RESUME_TIMEOUT_MS, MIN_RESUME_TIMEOUT_MS,
    MOBILE_LIFECYCLE_BOUNDS_KANI_HARNESS_COUNT, MemoryPressureTier, allows_render_in_state_pure,
    clamp_cache_budget_bytes_pure, clamp_resume_timeout_ms_pure,
    scale_cache_budget_for_pressure_pure, validate_cache_budget_bytes_pure,
    validate_lifecycle_transition_pure, validate_resume_timeout_ms_pure,
};
pub use notifications::{
    NotificationDestination, NotificationError, NotificationId, NotificationIdError,
    NotificationKind, NotificationPayload, NotificationRouteResult, NotificationRouter,
};
pub use plugin::{
    AuthSessionSlot, MAX_DIAGNOSTIC_LOG_ENTRIES, MobileAppShellResource, MobileCommand,
    MobileCommandQueue, MobileLifecyclePrototypePlugin, MobileLifecycleResource,
    MobileRuntimeError, PlatformAdaptersResource,
};
pub use secure_storage::{
    PersistentMockKeychain, PersistentVaultHandle, SecretValue, SecureBackend, SecureKey,
    SecureStorageAdapter, SecureStorageError, VaultLockState,
};
pub use state_restore::{
    InMemoryStateStore, LaunchMode, MAX_SAVED_STATE_BYTES, OsStateBundleHandle, RecordId,
    RecordIdError, SavedScreenState, ScreenRoute, SignInOrigin, StateCodecError,
    StatePersistenceAdapter, StatePersistenceError,
};
pub use viewport::{
    DisplayCutout, LayoutAxis, LayoutColumns, LayoutRect, Orientation, SafeAreaInsets,
    ViewportInsets, ViewportLayoutError, ViewportSpec, WindowPresentation,
};
