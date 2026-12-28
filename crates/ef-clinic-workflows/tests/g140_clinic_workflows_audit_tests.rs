#![forbid(unsafe_code)]

//! Deep audit regression tests verifying shlink SSRF hardening, same-origin
//! pagination authority guards, multibyte HL7 MSH bounds safety, RFC 7636 PKCE
//! verifier validation, and atomic reply review error handling.

use ef_clinic_workflows::ehr_channels::{
    IngestionError, SmartFhirVendor, SmartScopeVersion, build_smart_authorize_request,
    ingest_hl7_v2_message, is_same_origin_bundle_next, validate_shlink_payload,
};
use ef_clinic_workflows::replies::{MessageReplyEngine, ReplyError, ReviewCompletion};
use ef_core::WorkspaceId;

#[test]
fn shlink_rejects_userinfo_private_ranges_and_ipv6_mapped_loopback() {
    let key = [7_u8; 32];
    for bad_url in [
        "https://public.example.com@127.0.0.1/link",
        "https://169.254.169.254/latest/meta-data",
        "https://172.16.0.1/fhir",
        "https://172.31.255.255/fhir",
        "https://100.64.0.1/fhir",
        "https://0.0.0.0/fhir",
        "https://localhost./fhir",
        "https://sub.localhost/fhir",
        "https://[::ffff:127.0.0.1]/fhir",
        "https://[fc00::1]/fhir",
        "https://[fe80::1]/fhir",
        "https://example.com\\@127.0.0.1/fhir",
        "https://example.com/ok\r\n",
    ] {
        assert!(
            matches!(
                validate_shlink_payload("shlink:/ok", bad_url, &key, "L", None, 100),
                Err(IngestionError::InvalidShlink { .. })
            ),
            "expected rejection for {bad_url}"
        );
    }

    assert!(
        validate_shlink_payload(
            "shlink:/ok",
            "https://clinic.example.org/shl/manifest",
            &key,
            "L",
            Some(200),
            100,
        )
        .is_ok()
    );
}

#[test]
fn same_origin_bundle_next_blocks_userinfo_backslash_and_query_smuggling() {
    let base = "https://fhir.example.org/r4";
    assert!(is_same_origin_bundle_next(
        base,
        "https://fhir.example.org/r4/Observation?page=2"
    ));
    assert!(!is_same_origin_bundle_next(
        base,
        "https://fhir.example.org@evil.example/r4"
    ));
    assert!(!is_same_origin_bundle_next(
        base,
        "https://fhir.example.org\\evil.example/r4"
    ));
    assert!(!is_same_origin_bundle_next(
        base,
        "https://fhir.example.org\r\n/r4"
    ));
}

#[test]
fn ingest_hl7_rejects_short_multibyte_msh_without_panicking() {
    let payload = "MSH\u{00e9}\u{00e9}\u{00e9}".as_bytes();
    assert!(matches!(
        ingest_hl7_v2_message("p1", payload, "2026-01-01"),
        Err(IngestionError::MalformedPayload { .. })
    ));
}

#[test]
fn smart_authorize_enforces_rfc7636_pkce_verifier_bounds_and_charset() {
    let too_long = "a".repeat(129);
    assert!(matches!(
        build_smart_authorize_request(
            SmartFhirVendor::CustomFhirR4,
            "https://fhir.example.org/r4",
            Some((
                "https://fhir.example.org/auth",
                "https://fhir.example.org/tok"
            )),
            None,
            SmartScopeVersion::V2Cruds,
            &too_long,
        ),
        Err(IngestionError::InvalidSmartConfig { .. })
    ));

    let bad_chars = format!("{} space!", "a".repeat(40));
    assert!(matches!(
        build_smart_authorize_request(
            SmartFhirVendor::CustomFhirR4,
            "https://fhir.example.org/r4",
            Some((
                "https://fhir.example.org/auth",
                "https://fhir.example.org/tok"
            )),
            None,
            SmartScopeVersion::V2Cruds,
            &bad_chars,
        ),
        Err(IngestionError::InvalidSmartConfig { .. })
    ));
}

#[test]
fn complete_review_rejects_internal_markup_atomically_without_setting_concern() {
    let patient = WorkspaceId::new("ws-patient-atomic").expect("workspace id");
    let mut engine = MessageReplyEngine::new();
    engine.register_conversation("conv-1", patient.clone(), true);
    let (review_id, for_patient) = engine.start_review("conv-1").expect("start review");

    let err = engine.complete_review(
        "conv-1",
        ReviewCompletion {
            review_id,
            for_patient,
            proposed_reply_text: Some("See note [1] for details.".to_owned()),
            basis_citations: Vec::new(),
            flagged_concern: Some("Should not commit on error".to_owned()),
            answered_by_human_reply: false,
        },
    );
    assert_eq!(err, Err(ReplyError::InternalMarkupForbidden));
    assert_eq!(engine.flagged_concern("conv-1"), None);
}
