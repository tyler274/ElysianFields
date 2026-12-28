#![cfg(not(target_arch = "wasm32"))]
#![forbid(unsafe_code)]
//! Regression tests from the G140 audit of `ef-mobile-desktop`.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use ef_connected_care::{
    ConnectedCareState, ConnectionId, ConnectionStanding, DobVerificationOutcome, InvitationId,
    InviteCredential, InviteShortCode, PairKey, PracticePreview,
};
use ef_core::{PatientId, PracticeId};
use ef_mobile_client::MobileClientState;
use ef_mobile_desktop::{
    ConfigError, DesktopAction, DesktopActionQueue, LaunchMode, MOBILE_WINDOW_TITLE,
    MobileDesktopConfig, MobileDesktopUiState, build_headless_mobile_desktop_app,
    parse_server_addr,
};
use ef_mobile_domain::{
    AccountIncarnation, MobileAccountId, MobileSessionId, VerifiedMobileSession,
};
use ef_ui_catalog::{ComposerAction, ComposerSurface};

#[test]
fn config_validates_email_and_server_addr_and_window_title_is_ascii() {
    assert!(MOBILE_WINDOW_TITLE.is_ascii());

    for bad_email in ["@", "a@b@c", "a b@example.invalid", "a\r\n@example.invalid"] {
        let err_flag = MobileDesktopConfig::parse_args(["--email", bad_email])
            .expect_err("malformed --email must be rejected");
        assert!(matches!(err_flag, ConfigError::InvalidEmail { .. }));

        let err_eq = MobileDesktopConfig::parse_args([format!("--email={bad_email}")])
            .expect_err("malformed --email= must be rejected");
        assert!(matches!(err_eq, ConfigError::InvalidEmail { .. }));
    }

    let ok_cfg = MobileDesktopConfig::parse_args(["--email", "  patient@example.invalid  "])
        .expect("valid email accepted");
    assert_eq!(ok_cfg.email, "patient@example.invalid");

    // Server URL query/fragment delimiters are stripped cleanly.
    let addr = parse_server_addr("http://127.0.0.1:8089?x=1#frag").expect("valid socket addr");
    assert_eq!(addr.to_string(), "127.0.0.1:8089");

    for bad_url in [
        "http://127.0.0.1:8089\r\nX-Test: 1",
        "http://127.0.0.1:8089 injected",
        "   ",
    ] {
        let err = parse_server_addr(bad_url).expect_err("control/whitespace URL must fail");
        assert!(matches!(err, ConfigError::InvalidServerAddress { .. }));
    }
}

#[test]
fn review_and_send_when_signed_out_in_live_mode_preserves_composer_draft() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind dummy listener");
    let addr = listener.local_addr().expect("local addr");
    let cfg = MobileDesktopConfig {
        mode: LaunchMode::LiveServer {
            addr,
            raw_url: format!("http://{addr}"),
        },
        ..MobileDesktopConfig::default()
    };
    let mut app = build_headless_mobile_desktop_app(&cfg);
    app.update();

    // Simulate an active Connected Care standing while signed out to prove the
    // live-mode session check runs before ComposerAction::EnterSubmit clears the draft.
    let pair = PairKey::new(
        PracticeId::new("practice-audit").expect("practice"),
        PatientId::new("patient-audit").expect("patient"),
    );
    app.world_mut()
        .resource_mut::<MobileClientState>()
        .last_connection_standing = Some(ConnectionStanding {
        pair,
        state: ConnectedCareState::Connected,
        active_invitation_id: None,
        active_connection_id: Some(ConnectionId::new("conn-audit").expect("conn")),
        connected_account: None,
    });

    let draft = "Unsent curated draft that must remain intact";
    let _ = app
        .world_mut()
        .resource_mut::<ComposerSurface>()
        .apply(ComposerAction::InsertText(draft.to_owned()));

    app.world_mut()
        .resource_mut::<DesktopActionQueue>()
        .push(DesktopAction::ReviewAndSendDoctorNote);
    app.update();

    assert_eq!(
        app.world().resource::<ComposerSurface>().text(),
        draft,
        "signed-out live-mode send attempt must not clear composer draft"
    );
}

#[test]
fn stale_verify_dob_response_after_sign_out_does_not_repopulate_visible_state() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind gated mock server");
    let addr = listener.local_addr().expect("mock addr");
    let (accepted_tx, accepted_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();

    let server_thread = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept verify_dob request");
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("read timeout");
        let mut buf = [0u8; 4096];
        let _ = stream.read(&mut buf);
        let _ = accepted_tx.send(());
        let _ = release_rx.recv_timeout(Duration::from_secs(5));

        let body = serde_json::to_string(&DobVerificationOutcome::Verified {
            preview: PracticePreview {
                invitation_id: InvitationId::new("inv-audit").expect("inv"),
                practice_id: PracticeId::new("prac-audit").expect("prac"),
                practice_name: "Stale Clinic".to_owned(),
                physician_name: "Dr. Late Response".to_owned(),
                sharing_disclosure: "Test disclosure".to_owned(),
            },
        })
        .expect("serialize verified outcome");
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(resp.as_bytes());
        let _ = stream.flush();
    });

    let cfg = MobileDesktopConfig {
        mode: LaunchMode::LiveServer {
            addr,
            raw_url: format!("http://{addr}"),
        },
        ..MobileDesktopConfig::default()
    };
    let mut app = build_headless_mobile_desktop_app(&cfg);
    app.update();

    // Put client into a SignedIn state with an invite credential.
    let session = VerifiedMobileSession {
        session_id: MobileSessionId::new("sess-audit-stale").expect("session id"),
        account_id: MobileAccountId::new("acct-audit-stale").expect("account id"),
        incarnation: AccountIncarnation::new(1).expect("incarnation"),
    };
    app.world_mut()
        .resource_mut::<MobileClientState>()
        .auth_device
        .complete_sign_in(session);
    {
        let mut desktop = app.world_mut().resource_mut::<MobileDesktopUiState>();
        desktop.invite_credential = Some(InviteCredential::ShortCode(
            InviteShortCode::new("ABCD-1234").expect("short code"),
        ));
        desktop.set_invite_code_text("ABCD-1234");
        desktop.set_dob_text("1985-04-12");
        desktop.practice_preview_name = "Initial Preview".to_owned();
    }

    // Dispatch VerifyDob and wait until the request reaches the mock server.
    app.world_mut()
        .resource_mut::<DesktopActionQueue>()
        .push(DesktopAction::VerifyDob);
    app.update();
    accepted_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("mock server accepted VerifyDob request");

    // Sign out locally before the HTTP response arrives.
    app.world_mut()
        .resource_mut::<DesktopActionQueue>()
        .push(DesktopAction::OfflineSignOut);
    app.update();

    // Release the delayed VerifyDob response and let the worker poll drain it.
    release_tx.send(()).expect("release response");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        app.update();
        let worker_idle = app
            .world()
            .get_resource::<ef_mobile_desktop::LiveServerWorker>()
            .is_none_or(ef_mobile_desktop::LiveServerWorker::is_idle);
        if worker_idle {
            break;
        }
        assert!(Instant::now() < deadline, "worker did not finish in time");
        thread::sleep(Duration::from_millis(5));
    }
    server_thread.join().expect("join mock server");

    let mobile = app.world().resource::<MobileClientState>();
    assert!(
        mobile.last_dob_outcome.is_none(),
        "stale VerifyDob response must not repopulate last_dob_outcome after sign-out"
    );
    let desktop = app.world().resource::<MobileDesktopUiState>();
    assert_eq!(
        desktop.practice_preview_name, "Initial Preview",
        "stale VerifyDob response must not leak clinic/physician preview after sign-out"
    );
}

#[test]
fn extreme_health_sync_seq_does_not_overflow_demo_snapshot() {
    let cfg = MobileDesktopConfig::default();
    let mut app = build_headless_mobile_desktop_app(&cfg);
    app.update();

    app.world_mut()
        .resource_mut::<DesktopActionQueue>()
        .push(DesktopAction::SignIn);
    app.update();
    app.update();

    app.world_mut()
        .resource_mut::<MobileDesktopUiState>()
        .next_health_sync_seq = u64::MAX;
    app.world_mut()
        .resource_mut::<DesktopActionQueue>()
        .push(DesktopAction::SyncDemoHealthSnapshot);
    app.update();
    app.update();

    let mobile = app.world().resource::<MobileClientState>();
    assert_eq!(mobile.visible_health_trends.len(), 4);
}
