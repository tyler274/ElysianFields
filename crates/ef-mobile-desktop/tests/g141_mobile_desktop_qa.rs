//! QA tests covering `ef-mobile-desktop` CLI config validation, form and
//! clipboard parsing, owed recovery banner and `SignInHoldsNothing` health
//! view gating, and deterministic headless smoke reports.

#![cfg(not(target_arch = "wasm32"))]
#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::path::PathBuf;

use ef_connected_care::InviteCredential;
use ef_mobile_client::MobileClientState;
use ef_mobile_desktop::forms::{paste_clipboard_into_surface, replace_surface_text};
use ef_mobile_desktop::{
    ClipboardBuffer, ConfigError, FormParseError, MobileDesktopConfig, MobileInputFocus,
    OwedRecoveryBannerState, PendingWorkerState, PersonalHealthPanelView, PreferenceMode,
    RunTarget, WorkerOperation, parse_dob_iso, parse_email, parse_invite_credential,
    run_headless_smoke,
};
use ef_mobile_domain::ConnectivityState;
use ef_ui_catalog::{
    ComposerSurface, DesktopPreferences, DesktopZoom, Locale, TextDirection, ThemeMode,
};

#[test]
fn config_conflicts_missing_values_prefs_gating_and_cli_overrides() {
    assert_eq!(
        MobileDesktopConfig::parse_args(["--demo", "--server", "127.0.0.1:8089"]),
        Err(ConfigError::ConflictingLaunchModes)
    );
    assert_eq!(
        MobileDesktopConfig::parse_args(["--owed-demo", "--signed-in-demo"]),
        Err(ConfigError::ConflictingDemoPreviews)
    );
    for flag in [
        "--server",
        "--email",
        "--locale",
        "--theme",
        "--focus",
        "--screenshot",
    ] {
        assert_eq!(
            MobileDesktopConfig::parse_args([flag]),
            Err(ConfigError::MissingValue {
                flag: flag.to_owned(),
            })
        );
    }
    assert_eq!(
        MobileDesktopConfig::parse_args(["--not-a-flag"]),
        Err(ConfigError::UnknownArgument {
            arg: "--not-a-flag".to_owned(),
        })
    );

    // --help, --screenshot, and --no-prefs disable saved OS preferences.
    let help = MobileDesktopConfig::parse_args(["--help"]).expect("help");
    assert_eq!(help.target, RunTarget::Help);
    assert!(!help.should_use_prefs());

    let shot = MobileDesktopConfig::parse_args(["--screenshot", "out.png"]).expect("shot");
    assert_eq!(
        shot.target,
        RunTarget::Windowed {
            screenshot_path: Some(PathBuf::from("out.png"))
        }
    );
    assert!(!shot.should_use_prefs());

    let no_prefs = MobileDesktopConfig::parse_args(["--no-prefs"]).expect("no prefs");
    assert_eq!(no_prefs.prefs_mode, PreferenceMode::Disabled);
    assert!(!no_prefs.should_use_prefs());

    // CLI override wins over saved preferences; unset fields adopt saved prefs.
    let mut cfg = MobileDesktopConfig::parse_args(["--theme", "light"]).expect("theme override");
    cfg.apply_saved_preferences(DesktopPreferences {
        theme: ThemeMode::Dark,
        locale: Locale::He,
        zoom: DesktopZoom::Pct100,
    });
    assert_eq!(cfg.theme, ThemeMode::Light);
    assert_eq!(cfg.locale, Locale::He);
}

#[test]
fn form_parsers_focus_ring_and_clipboard_single_line_behavior() {
    // 4-field focus ring wraps cleanly forward and backward with unique AccessKit keys.
    let mut keys = BTreeSet::new();
    for field in MobileInputFocus::ALL {
        assert_eq!(field.next().prev(), field);
        assert_eq!(field.prev().next(), field);
        assert!(keys.insert(format!("{:?}", field.a11y_key())));
        assert_eq!(field.is_multiline(), field == MobileInputFocus::CuratedNote);
    }
    assert_eq!(
        MobileInputFocus::parse_cli("  EMAIL "),
        Some(MobileInputFocus::Email)
    );
    assert_eq!(
        MobileInputFocus::parse_cli("invite"),
        Some(MobileInputFocus::InviteCode)
    );
    assert_eq!(
        MobileInputFocus::parse_cli("dob"),
        Some(MobileInputFocus::DateOfBirth)
    );
    assert_eq!(
        MobileInputFocus::parse_cli("note"),
        Some(MobileInputFocus::CuratedNote)
    );
    assert_eq!(MobileInputFocus::parse_cli("unknown"), None);

    // Email parser rejects empty, missing '@', double '@', whitespace, and control chars.
    assert_eq!(parse_email("   "), Err(FormParseError::EmptyEmail));
    for bad in ["missing-at", "@domain", "user@", "a@b@c", "a b@c", "a\n@c"] {
        assert_eq!(parse_email(bad), Err(FormParseError::InvalidEmail));
    }
    assert_eq!(
        parse_email("  user@example.invalid "),
        Ok("user@example.invalid".to_owned())
    );

    // Invite parser handles query token links, tok-/invtok-, short codes, and empty/placeholder.
    assert_eq!(
        parse_invite_credential("---", None),
        Err(FormParseError::EmptyInviteCode)
    );
    assert!(matches!(
        parse_invite_credential("https://example.invalid/invite?foo=1&token=tok-abc123#top", None),
        Ok(InviteCredential::LinkToken(t)) if t.as_str() == "tok-abc123"
    ));
    assert!(matches!(
        parse_invite_credential("invtok-xyz789", None),
        Ok(InviteCredential::LinkToken(t)) if t.as_str() == "invtok-xyz789"
    ));
    assert!(matches!(
        parse_invite_credential("ABCD-1234", None),
        Ok(InviteCredential::ShortCode(_))
    ));

    // DOB ISO parser rejects malformed formats, non-numeric text, and invalid calendar dates.
    assert!(matches!(
        parse_dob_iso("1985/04/12"),
        Err(FormParseError::InvalidDobFormat)
    ));
    assert!(matches!(
        parse_dob_iso("1985-aa-12"),
        Err(FormParseError::InvalidDobNumber(_))
    ));
    assert!(matches!(
        parse_dob_iso("2025-02-30"),
        Err(FormParseError::InvalidCalendarDate(_))
    ));
    assert!(parse_dob_iso("1985-04-12").is_ok());

    // Single-line paste strips \r and \n; multiline paste preserves them.
    let mut clip = ClipboardBuffer::new();
    clip.copy("line1\r\nline2");
    let mut single = ComposerSurface::new(TextDirection::Ltr);
    let _ = paste_clipboard_into_surface(&mut single, &clip, true);
    assert_eq!(single.text(), "line1line2");

    let mut multi = ComposerSurface::new(TextDirection::Ltr);
    replace_surface_text(&mut multi, "");
    let _ = paste_clipboard_into_surface(&mut multi, &clip, false);
    assert_eq!(multi.text(), "line1\r\nline2");
}

#[test]
fn owed_recovery_banner_and_health_panel_enforce_sign_in_holds_nothing() {
    let synced = OwedRecoveryBannerState::from_runtime(
        ConnectivityState::Online,
        0,
        PendingWorkerState::Idle,
    );
    assert!(!synced.flush_action_prominent());
    assert!(synced.format_banner(Locale::En).contains("0"));

    let offline = OwedRecoveryBannerState::from_runtime(
        ConnectivityState::Offline,
        2,
        PendingWorkerState::Idle,
    );
    assert!(!offline.flush_action_prominent());
    assert!(offline.format_banner(Locale::En).contains("2"));

    let flush_pending = OwedRecoveryBannerState::from_runtime(
        ConnectivityState::Online,
        1,
        PendingWorkerState::InFlight {
            pending_count: 1,
            operation: WorkerOperation::FlushOwedSignOuts,
        },
    );
    assert!(flush_pending.flush_action_prominent());
    assert!(flush_pending.format_banner(Locale::En).contains("1"));

    // Signed-out client state produces strictly empty records_body().
    let signed_out = MobileClientState::default();
    let view = PersonalHealthPanelView::from_client_state(&signed_out);
    assert_eq!(view, PersonalHealthPanelView::SignedOut);
    assert!(view.records_body().is_empty());
    assert!(!view.trends_body(Locale::En).is_empty());
}

#[test]
fn headless_smoke_is_deterministic_ascii_and_covers_preview_flags() {
    let cfg = MobileDesktopConfig::default();
    let r1 = run_headless_smoke(&cfg).expect("smoke 1");
    let r2 = run_headless_smoke(&cfg).expect("smoke 2");
    assert_eq!(r1, r2);
    assert_eq!(r1.locales_verified.len(), Locale::ALL.len());
    assert_eq!(r1.rtl_mirrored_locales.len(), 2);
    assert_eq!(r1.themes_verified.len(), 2);
    assert_eq!(r1.crisis_banner_count, 1);
    assert_eq!(r1.offline_owed_sign_outs_observed, 1);
    assert_eq!(r1.owed_sign_outs_after_flush, 0);
    assert_eq!(r1.a11y_duplicate_nodes, 0);
    assert!(r1.a11y_projected_nodes > 0);

    let json = serde_json::to_string(&r1).expect("serialize smoke report");
    assert!(json.is_ascii());

    let owed_cfg =
        MobileDesktopConfig::parse_args(["--owed-demo", "--no-prefs"]).expect("owed cfg");
    let owed_report = run_headless_smoke(&owed_cfg).expect("owed smoke");
    assert_eq!(owed_report.owed_sign_outs_after_flush, 0);

    let signed_in_cfg =
        MobileDesktopConfig::parse_args(["--signed-in-demo", "--no-prefs"]).expect("signed in cfg");
    let signed_in_report = run_headless_smoke(&signed_in_cfg).expect("signed in smoke");
    assert_eq!(signed_in_report.a11y_duplicate_nodes, 0);
}
