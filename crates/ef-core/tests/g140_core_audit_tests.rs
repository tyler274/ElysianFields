#![forbid(unsafe_code)]

use ef_core::{
    Locale, LoopbackApiOverride, SPOILER_BOOK_5A_INDEX, SPOILER_SCRUB_MARKER, Subpath,
    SubpathError, TelemetryPhiViolation, assert_zero_phi, contains_gated_spoiler,
    scrub_gated_spoiler,
};

#[test]
fn spoiler_norm_blocks_rle_bidi_reversed_token_before_book_5a() {
    let tok = concat!("ni", "hilux");
    let reversed: String = tok.chars().rev().collect();
    let rle_wrapped = format!("\u{202B}{reversed}\u{202C}");
    let rli_wrapped = format!("\u{2067}{reversed}\u{2069}");

    for payload in [rle_wrapped, rli_wrapped] {
        assert!(contains_gated_spoiler(&payload, SPOILER_BOOK_5A_INDEX - 1));
        let (scrubbed, changed) = scrub_gated_spoiler(&payload, 0);
        assert!(changed);
        assert_eq!(scrubbed, SPOILER_SCRUB_MARKER);
        assert!(!contains_gated_spoiler(&payload, SPOILER_BOOK_5A_INDEX));
    }
}

#[test]
fn telemetry_zero_phi_rejects_nested_arrays_and_json_escaped_delimiters() {
    assert_eq!(
        assert_zero_phi(r#"{"events":[{"password":"secret"}]}"#),
        Err(TelemetryPhiViolation::ForbiddenField {
            field: "password".to_owned()
        })
    );
    assert_eq!(
        assert_zero_phi(r#"{"nested":[{"patient_name":"Jane"}]}"#),
        Err(TelemetryPhiViolation::ForbiddenField {
            field: "patient_name".to_owned()
        })
    );
    assert_eq!(
        assert_zero_phi(r#"{"route_template":"/search\u003fq=1"}"#),
        Err(TelemetryPhiViolation::QueryStringPresent)
    );
    assert_eq!(
        assert_zero_phi(r#"{"note_safe":"alice\u0040example.com"}"#),
        Err(TelemetryPhiViolation::EmailMarkerPresent)
    );
    assert_eq!(
        assert_zero_phi(r#"{"events":[{"status":200,"method":"GET"}]}"#),
        Ok(())
    );
}

#[test]
fn subpath_and_loopback_reject_encoded_traversal_schemes_and_bad_ports() {
    for traversal in ["%2e./etc", ".%2e/etc", "foo%5cbar", "a\\b"] {
        assert_eq!(
            Subpath::resolve_asset(traversal),
            Err(SubpathError::PathTraversal),
            "expected traversal rejection for {traversal}"
        );
    }
    for external in [
        "data:text/html,<script>",
        "vbscript:msgbox(1)",
        "file:///etc/passwd",
    ] {
        assert_eq!(
            Subpath::resolve_api(external),
            Err(SubpathError::ExternalUrlNotAllowed),
            "expected scheme rejection for {external}"
        );
    }

    for bad_loopback in [
        "http://127.0.0.1:0",
        "http://127.0.0.1:65536",
        "http://localhost:99999",
        "http://[::1]:0",
        "http://[::1]:70000",
    ] {
        assert_eq!(
            LoopbackApiOverride::parse(bad_loopback),
            Err(SubpathError::NonLoopbackOverrideRejected),
            "expected invalid port rejection for {bad_loopback}"
        );
    }
    assert!(LoopbackApiOverride::parse("http://127.0.0.1:1").is_ok());
    assert!(LoopbackApiOverride::parse("http://[::1]:65535").is_ok());
}

#[test]
fn locale_autonyms_and_badges_preserve_utf8_values() {
    assert_eq!(Locale::Es.autonym(), "Espa\u{00F1}ol");
    assert_eq!(Locale::Fr.autonym(), "Fran\u{00E7}ais");
    assert_eq!(Locale::Pt.autonym(), "Portugu\u{00EA}s");
    assert_eq!(Locale::ZhHans.autonym(), "\u{7B80}\u{4F53}\u{4E2D}\u{6587}");
    assert_eq!(Locale::ZhHans.short_badge(), "\u{4E2D}\u{6587}");
    for locale in Locale::ALL {
        assert!(!locale.autonym().is_empty());
        assert!(!locale.short_badge().is_empty());
    }
}
