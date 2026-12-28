#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;

use ef_mobile_domain::{
    AccountIncarnation, ClinicalRecordBucket, ConfidentialityTag, ImportSourceKind,
    IncomingBatchItem, PatientRecord, PortalVendor,
};
use ef_mobile_server::{
    MOBILE_API_PREFIX, MOBILE_MAX_BODY_BYTES, MobileHttpMethod, MobileHttpRequest,
    MobileHttpResponse, MobileService, TcpMobileServer,
};

fn sign_in(svc: &mut MobileService, email: &str) -> (String, String) {
    let link_resp = svc.handle_request(&MobileHttpRequest {
        method: MobileHttpMethod::Post,
        target: format!("{MOBILE_API_PREFIX}auth/request-link"),
        headers: BTreeMap::new(),
        body: serde_json::to_vec(&serde_json::json!({ "email": email })).expect("json"),
    });
    assert_eq!(link_resp.status, 200);
    let link_json: serde_json::Value = serde_json::from_slice(&link_resp.body).expect("json");
    let token = link_json["token"].as_str().expect("token").to_owned();

    let verify_resp = svc.handle_request(&MobileHttpRequest {
        method: MobileHttpMethod::Post,
        target: format!("{MOBILE_API_PREFIX}auth/verify"),
        headers: BTreeMap::new(),
        body: serde_json::to_vec(&serde_json::json!({ "email": email, "token": token }))
            .expect("json"),
    });
    assert_eq!(verify_resp.status, 200);
    let v_json: serde_json::Value = serde_json::from_slice(&verify_resp.body).expect("json");
    (
        v_json["session_id"].as_str().expect("session").to_owned(),
        v_json["account_id"].as_str().expect("account").to_owned(),
    )
}

#[test]
fn ingest_records_rejects_cross_account_record_injection() {
    let mut svc = MobileService::new_in_memory(1_760_000_000);
    let (sess_a, _acct_a) = sign_in(&mut svc, "alice@example.org");
    let (sess_b, acct_b) = sign_in(&mut svc, "bob@example.org");

    let forged = IncomingBatchItem::Valid(PatientRecord {
        record_id: "rec-forged".to_owned(),
        version: 1,
        account_id: serde_json::from_str(&format!("\"{acct_b}\"")).expect("acct_b"),
        incarnation: AccountIncarnation::first(),
        source_kind: ImportSourceKind::SmartFhirR4 {
            vendor: PortalVendor::EpicMyChart,
        },
        portal_id: None,
        bucket: ClinicalRecordBucket::Notes,
        confidentiality: ConfidentialityTag::Standard,
        part2_notice: None,
        original_date: "2026-12-27".to_owned(),
        title: "Forged Note".to_owned(),
        summary: "injected".to_owned(),
        native_bytes: b"{}".to_vec(),
        removed_upstream: false,
    });

    let mut headers = BTreeMap::new();
    headers.insert("authorization".to_owned(), format!("Bearer {sess_a}"));
    let resp = svc.handle_request(&MobileHttpRequest {
        method: MobileHttpMethod::Post,
        target: format!("{MOBILE_API_PREFIX}records/ingest"),
        headers,
        body: serde_json::to_vec(&serde_json::json!({ "items": [forged] })).expect("json"),
    });
    assert_eq!(resp.status, 403);

    // Bob's record store must remain untouched.
    let mut b_headers = BTreeMap::new();
    b_headers.insert("authorization".to_owned(), format!("Bearer {sess_b}"));
    let list_b = svc.handle_request(&MobileHttpRequest {
        method: MobileHttpMethod::Get,
        target: format!("{MOBILE_API_PREFIX}records"),
        headers: b_headers,
        body: Vec::new(),
    });
    assert_eq!(list_b.status, 200);
    let body_b: serde_json::Value = serde_json::from_slice(&list_b.body).expect("json");
    assert!(body_b["records"].as_array().expect("array").is_empty());
}

#[test]
fn http_headers_and_bearer_token_strip_or_reject_crlf() {
    let mut resp = MobileHttpResponse::json(200, &serde_json::json!({ "ok": true }));
    resp.set_header("X-Test", "val\r\nInjected: evil");
    let wire = String::from_utf8(resp.to_http1_bytes()).expect("utf8 wire");
    assert!(!wire.contains("\r\nInjected: evil"));

    let mut headers = BTreeMap::new();
    headers.insert("authorization".to_owned(), "Bearer bad\r\ntoken".to_owned());
    let req = MobileHttpRequest {
        method: MobileHttpMethod::Get,
        target: format!("{MOBILE_API_PREFIX}auth/session"),
        headers,
        body: Vec::new(),
    };
    assert_eq!(req.bearer_token(), None);
}

#[test]
fn tcp_server_rejects_oversized_and_conflicting_content_length() {
    let svc = MobileService::new_in_memory(1_760_000_000);
    let server = TcpMobileServer::bind("127.0.0.1:0", svc).expect("bind server");
    let addr = server.local_addr();

    let send_raw = |raw: &str| -> String {
        let mut s = TcpStream::connect(addr).expect("connect");
        s.write_all(raw.as_bytes()).expect("write");
        let mut buf = String::new();
        let _ = s.read_to_string(&mut buf);
        buf
    };

    let too_big = format!(
        "POST {MOBILE_API_PREFIX}auth/request-link HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
        MOBILE_MAX_BODY_BYTES + 1
    );
    assert!(send_raw(&too_big).starts_with("HTTP/1.1 413 Payload Too Large"));

    let conflicting = format!(
        "POST {MOBILE_API_PREFIX}auth/request-link HTTP/1.1\r\nContent-Length: 2\r\nContent-Length: 5\r\n\r\n{{}}"
    );
    assert!(send_raw(&conflicting).starts_with("HTTP/1.1 400 Bad Request"));

    server.shutdown();
}

#[test]
fn sign_out_rejects_excess_owed_sessions() {
    let mut svc = MobileService::new_in_memory(1_760_000_000);
    let owed: Vec<String> = (0..65).map(|i| format!("mob-sess-{i}")).collect();
    let resp = svc.handle_request(&MobileHttpRequest {
        method: MobileHttpMethod::Post,
        target: format!("{MOBILE_API_PREFIX}auth/sign-out"),
        headers: BTreeMap::new(),
        body: serde_json::to_vec(&serde_json::json!({ "owed_sessions": owed })).expect("json"),
    });
    assert_eq!(resp.status, 400);
}
