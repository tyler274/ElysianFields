#![forbid(unsafe_code)]

//! Deep audit regression tests verifying deep-link URI length/control/traversal
//! hardening, saved-state frame size ceilings, bounded diagnostic log retention,
//! and secret-overwrite safety.

use bevy::app::App;
use m1_mobile_lifecycle::{
    AppLifecycleEvent, DeepLinkError, DeepLinkRoute, HealthPlatform, InMemoryStateStore,
    MAX_DEEP_LINK_URI_LEN, MAX_DIAGNOSTIC_LOG_ENTRIES, MAX_SAVED_STATE_BYTES,
    MobileAppShellResource, MobileCommand, MobileCommandQueue, MobileLifecyclePrototypePlugin,
    MobileLifecycleResource, MockHealthAdapter, OsStateBundleHandle, PersistentMockKeychain,
    PersistentVaultHandle, PlatformAdaptersResource, SavedScreenState, ScreenRoute, SecretValue,
    SecureBackend, SecureKey, SecureStorageAdapter, StateCodecError,
};

#[test]
fn deep_link_rejects_oversized_control_and_encoded_traversal_uris() {
    let oversize = format!(
        "https://dabney.moe/elysianfields/sign-in?token={}",
        "a".repeat(MAX_DEEP_LINK_URI_LEN)
    );
    assert_eq!(
        DeepLinkRoute::parse(&oversize),
        Err(DeepLinkError::UriTooLong {
            len: oversize.len(),
            max: MAX_DEEP_LINK_URI_LEN,
        })
    );

    assert_eq!(
        DeepLinkRoute::parse("curie://vitals\r\n"),
        Err(DeepLinkError::InvalidControlCharacter)
    );
    assert_eq!(
        DeepLinkRoute::parse("curie://vitals\0"),
        Err(DeepLinkError::InvalidControlCharacter)
    );
    assert_eq!(
        DeepLinkRoute::parse("https://dabney.moe/elysianfields/vitals/%2e%2e/admin"),
        Err(DeepLinkError::PathTraversalNotAllowed)
    );
    assert_eq!(
        DeepLinkRoute::parse("https://dabney.moe/elysianfields/vitals%2E%2Eadmin"),
        Err(DeepLinkError::PathTraversalNotAllowed)
    );
    assert_eq!(
        DeepLinkRoute::parse("https://dabney.moe/elysianfields/vitals\\admin"),
        Err(DeepLinkError::PathTraversalNotAllowed)
    );
}

#[test]
fn saved_screen_state_enforces_max_frame_and_draft_size() {
    let oversized_state = SavedScreenState {
        route: ScreenRoute::Home,
        draft_text: "x".repeat(MAX_SAVED_STATE_BYTES + 1),
        scroll_offset_px: 0,
        active_record_id: None,
    };
    assert_eq!(
        oversized_state.encode(),
        Err(StateCodecError::FieldTooLarge {
            field: "draft_text",
            len: MAX_SAVED_STATE_BYTES + 1,
        })
    );

    let oversized_frame = vec![0_u8; MAX_SAVED_STATE_BYTES + 1];
    assert_eq!(
        SavedScreenState::decode(&oversized_frame),
        Err(StateCodecError::FieldTooLarge {
            field: "frame",
            len: MAX_SAVED_STATE_BYTES + 1,
        })
    );
}

#[test]
fn diagnostic_and_error_logs_remain_bounded() {
    let mut app = App::new();
    app.add_plugins(MobileLifecyclePrototypePlugin);
    app.insert_resource(MobileLifecycleResource::new_foreground());
    app.insert_resource(PlatformAdaptersResource::new(
        Box::new(InMemoryStateStore::attach(OsStateBundleHandle::new())),
        Box::new(MockHealthAdapter::new(HealthPlatform::AndroidHealthConnect)),
        Box::new(PersistentMockKeychain::attach(
            SecureBackend::AndroidKeystore,
            PersistentVaultHandle::new(),
        )),
    ));

    {
        let mut queue = app.world_mut().resource_mut::<MobileCommandQueue>();
        for _ in 0..(MAX_DIAGNOSTIC_LOG_ENTRIES + 50) {
            queue.push(MobileCommand::Lifecycle(AppLifecycleEvent::ColdLaunch));
        }
    }
    app.update();

    let shell = app.world().resource::<MobileAppShellResource>();
    assert_eq!(shell.errors.len(), MAX_DIAGNOSTIC_LOG_ENTRIES);
}

#[test]
fn secure_storage_overwrite_replaces_secret_and_redacts_debug() {
    let mut keychain =
        PersistentMockKeychain::attach(SecureBackend::IosKeychain, PersistentVaultHandle::new());
    let first = SecretValue::from_utf8("initial-secret-value-1234").expect("first secret");
    let second = SecretValue::from_utf8("rotated-secret-value-5678").expect("second secret");
    keychain
        .store(SecureKey::SessionRefreshToken, &first)
        .expect("store first");
    keychain
        .store(SecureKey::SessionRefreshToken, &second)
        .expect("overwrite second");
    let loaded = keychain
        .load(SecureKey::SessionRefreshToken)
        .expect("load secret")
        .expect("present");
    assert_eq!(loaded.as_utf8().expect("utf8"), "rotated-secret-value-5678");
    assert_eq!(format!("{loaded:?}"), "SecretValue([REDACTED])");
}
