#![forbid(unsafe_code)]

//! Targeted audit regression tests for URL/BiDi smuggling rejection in leased
//! read jobs and bounded recursion depth in billing redaction/canonicalization.

use ef_extension::{JobValidationError, LeasedReadJob, redact_and_receipt};
use serde_json::{Value, json};

#[test]
fn leased_job_rejects_extra_schemes_percent_encoding_and_bidi_chars() {
    for bad in [
        "file:secret",
        "vbscript:alert",
        "ws:socket",
        "wss:socket",
        "ftp:host",
        "id%2e%2e",
        "pat\u{202E}123",
        "pat\u{200B}123",
        "pat\u{FEFF}123",
    ] {
        let payload = json!({
            "id": "job-1",
            "lease": "lease-1",
            "source": "conn-1",
            "read": "patient_summary",
            "patient_id": bad,
        });
        assert!(
            matches!(
                LeasedReadJob::parse_json(&payload),
                Err(JobValidationError::RawUrlSmugglingDetected {
                    field: "patient_id"
                })
            ),
            "expected RawUrlSmugglingDetected for {bad:?}"
        );
    }
}

#[test]
fn redaction_and_canonicalization_cap_deep_nesting() {
    let mut deep = json!({ "billing_amount": 99 });
    for _ in 0..96 {
        deep = json!({ "nested": deep });
    }
    let redacted = redact_and_receipt(&deep);
    assert!(
        redacted
            .report
            .stripped_field_paths
            .iter()
            .any(|p| p.contains("<max_depth_exceeded>"))
    );
    assert!(!redacted.canonical_json.contains("99"));
    let parsed: Value = serde_json::from_str(&redacted.canonical_json).expect("valid json");
    assert!(parsed.is_object());
}
