//! Headless Curie Mobile HTTP/1.1 + WAL service (M3 Increment 2).
//!
//! Strictly product-isolated: ZERO `bevy` dependencies and ZERO `ef-clinic-*` imports.

#![forbid(unsafe_code)]

pub mod http;
pub mod mobile_privacy_and_replay;
pub mod persistence;
#[cfg(not(target_arch = "wasm32"))]
pub mod server;
pub mod service;

pub use http::{
    MOBILE_MAX_BODY_BYTES, MOBILE_STRICT_CSP, MobileHttpMethod, MobileHttpRequest,
    MobileHttpResponse,
};
pub use mobile_privacy_and_replay::{
    MOBILE_REPLAY_WINDOW_SIZE, MOBILE_SECURITY_KANI_HARNESS_COUNT, MobileReplayDecision,
    MobileReplayWindow, MobileSecurityError, MobileSessionSnapshot, MobileSessionVisibility,
    MobileViewerRole, RedactedMobileSnapshot, can_view_commanders, can_view_decklist,
    can_view_private_hand, ct_eq_bytes, evaluate_mobile_replay_pure, project_mobile_snapshot,
    verify_mobile_session_token,
};
#[cfg(not(target_arch = "wasm32"))]
pub use persistence::{DurableMobileStore, PgMobileStore};
pub use persistence::{
    InMemoryMobileWal, MOBILE_WAL_FILE_NAME, MobileWalEntry, MobileWalError, MobileWalSink,
};
#[cfg(not(target_arch = "wasm32"))]
pub use server::TcpMobileServer;
pub use service::{
    EXPECTED_MIGRATION_VERSION, MOBILE_API_PREFIX, MobileService, MobileServiceError,
};
