#![forbid(unsafe_code)]

use ef_mobile_domain::{
    AccountIncarnation, MobileAccountId, MobileEmail, MobileSessionId, PortablePatientExport,
    PrivacyReceipt, RecordImportError, RestrictionOperation, SmartHealthLinkPayload,
    encode_base64url,
};

#[test]
fn mobile_domain_blocks_invisible_bidi_and_percent_encoded_inputs() {
    for bad in [
        "acct\u{202e}1",
        "acct\u{200b}1",
        "acct\u{00ad}1",
        "acct\u{feff}1",
        "acct\x071",
    ] {
        assert!(MobileAccountId::new(bad).is_err());
        assert!(MobileSessionId::new(bad).is_err());
        assert!(MobileEmail::parse(&format!("{bad}@example.org")).is_err());
    }

    let ok_acct = MobileAccountId::new("acct-safe-1").expect("valid account");
    let bad_receipt = PrivacyReceipt {
        schema_version: 1,
        event_id: "evt-1".to_owned(),
        account_id: ok_acct,
        account_incarnation: AccountIncarnation::first(),
        operation: RestrictionOperation::SessionsRevoke,
        scope_id: "scope\u{202e}1".to_owned(),
        scope_version: 1,
        occurred_at: "2026-12-27T00:00:00Z".to_owned(),
    };
    assert!(bad_receipt.validate().is_err());

    let tampered_acct: MobileAccountId =
        serde_json::from_str("\"acct\u{202e}\u{200b}-1\"").expect("deserialize");
    let export = PortablePatientExport {
        account_id: tampered_acct,
        exported_at: "2026-12-27T00:00:00Z".to_owned(),
        records: Vec::new(),
        health_samples: Vec::new(),
        confirmed_sends: Vec::new(),
    };
    let pdf = String::from_utf8(export.render_doctor_visit_pdf()).expect("utf8 pdf");
    assert!(!pdf.contains('\u{202e}'));
    assert!(!pdf.contains('\u{200b}'));

    let key = encode_base64url(&[0x33_u8; 32]);
    for bad_url in [
        "https://records.example.org/%2e%2e/secret",
        "https://records.example.org/%252f/x",
        "https://records.example.org/a%3ab",
        "https://records.example.org/path\u{202e}x",
        "https://records.example.org/path\u{200b}x",
    ] {
        let uri = SmartHealthLinkPayload {
            url: bad_url.to_owned(),
            key: key.clone(),
            flag: None,
            exp: None,
            label: None,
        }
        .to_shl_uri();
        assert_eq!(
            SmartHealthLinkPayload::parse_uri(&uri, 100),
            Err(RecordImportError::InsecureShlDestination)
        );
    }
}
