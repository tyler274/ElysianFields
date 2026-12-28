#![forbid(unsafe_code)]

use ef_mobile_domain::{
    AccountIncarnation, MAX_SHL_URI_BYTES, MobileAccountId, MobileEmail, PortablePatientExport,
    PrivacyReceipt, RecordImportError, RestrictionOperation, SmartHealthLinkPayload,
    encode_base64url,
};

#[test]
fn shl_validator_blocks_ssrf_private_loopback_userinfo_and_oversized_uris() {
    let key = encode_base64url(&[0x42_u8; 32]);
    let blocked_urls = [
        "http://example.org/manifest.json",
        "https://127.0.0.2/manifest.json",
        "https://169.254.169.254/latest/meta-data",
        "https://172.16.0.10/manifest.json",
        "https://10.0.0.1/manifest.json",
        "https://192.168.1.1/manifest.json",
        "https://100.64.0.1/manifest.json",
        "https://0.0.0.0/manifest.json",
        "https://[::1]:443/manifest.json",
        "https://[::ffff:127.0.0.1]/manifest.json",
        "https://[fd00::1]/manifest.json",
        "https://[fe80::1]/manifest.json",
        "https://api.localhost/manifest.json",
        "https://safe.example.org@127.0.0.1/manifest.json",
        "https://example.org/bad\npath",
    ];
    for url in blocked_urls {
        let uri = SmartHealthLinkPayload {
            url: url.to_owned(),
            key: key.clone(),
            flag: None,
            exp: None,
            label: None,
        }
        .to_shl_uri();
        assert_eq!(
            SmartHealthLinkPayload::parse_uri(&uri, 100),
            Err(RecordImportError::InsecureShlDestination),
            "expected SSRF rejection for {url}"
        );
    }

    let ok_uri = SmartHealthLinkPayload {
        url: "https://records.example.org/shl/manifest.json".to_owned(),
        key,
        flag: None,
        exp: Some(500),
        label: None,
    }
    .to_shl_uri();
    assert!(SmartHealthLinkPayload::parse_uri(&ok_uri, 100).is_ok());

    let huge_uri = format!("shlink:/{}", "A".repeat(MAX_SHL_URI_BYTES + 1));
    assert_eq!(
        SmartHealthLinkPayload::parse_uri(&huge_uri, 100),
        Err(RecordImportError::MalformedShlPayload)
    );
}

#[test]
fn email_parser_rejects_empty_parts_and_multiple_at_signs() {
    assert!(MobileEmail::parse("@example.org").is_err());
    assert!(MobileEmail::parse("user@").is_err());
    assert!(MobileEmail::parse("a@b@c.org").is_err());
    assert!(MobileEmail::parse("user@example.org").is_ok());
}

#[test]
fn privacy_receipt_and_pdf_export_block_control_char_injection() {
    let tampered_account: MobileAccountId =
        serde_json::from_str("\"acct-1\\n/JS (evil)\"").expect("deserialize tampered account");
    let receipt = PrivacyReceipt {
        schema_version: 1,
        event_id: "evt-1".to_owned(),
        account_id: tampered_account.clone(),
        account_incarnation: AccountIncarnation::first(),
        operation: RestrictionOperation::SessionsRevoke,
        scope_id: "scope-1".to_owned(),
        scope_version: 1,
        occurred_at: "2026-12-27T00:00:00Z".to_owned(),
    };
    assert!(receipt.validate().is_err());

    let export = PortablePatientExport {
        account_id: tampered_account,
        exported_at: "2026-12-27T00:00:00Z".to_owned(),
        records: Vec::new(),
        health_samples: Vec::new(),
        confirmed_sends: Vec::new(),
    };
    let pdf = String::from_utf8(export.render_doctor_visit_pdf()).expect("utf8 pdf");
    let summary_line = pdf.lines().nth(2).expect("pdf comment line present");
    assert!(summary_line.starts_with("% Curie Mobile Doctor Visit Summary"));
    assert!(!summary_line.contains('\r'));
    assert_eq!(pdf.lines().count(), 4);
}
