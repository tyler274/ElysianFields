#![forbid(unsafe_code)]
//! Regression tests for streaming JSON delimiter matching, nesting depth caps,
//! string/entry byte caps, and bounded chunk sizes in `ef-mtg-catalog-scale`.

use ef_mtg_catalog_scale::{
    CatalogRatchet, CatalogScaleError, MAX_LOOKUP_PAGE_LEN, parse_atomic_cards_slice,
    run_catalog_scale_audit,
};

#[test]
fn streaming_parser_rejects_mismatched_delimiters_in_meta_and_data() {
    let bad_meta = br#"{"meta":{"nested":[}],"data":{}}"#;
    let err = parse_atomic_cards_slice(bad_meta, |_| Ok(()))
        .expect_err("mismatched delimiter in meta must fail closed");
    assert!(matches!(err, CatalogScaleError::InvalidStream { .. }));

    let broken_array = br#"{"data":{"Test Card":[{"name":"Test Card","nested":[}]}}"#;
    let err2 = parse_atomic_cards_slice(broken_array, |_| Ok(()))
        .expect_err("mismatched delimiter in data array must fail closed");
    assert!(matches!(err2, CatalogScaleError::InvalidStream { .. }));
}

#[test]
fn streaming_parser_rejects_excessive_nesting_depth() {
    let open = "[".repeat(80);
    let close = "]".repeat(80);
    let deep_meta = format!(r#"{{"meta":{open}{close},"data":{{}}}}"#);
    let err = parse_atomic_cards_slice(deep_meta.as_bytes(), |_| Ok(()))
        .expect_err("deep nesting in meta must fail closed");
    assert!(matches!(
        err,
        CatalogScaleError::InvalidStream { reason } if reason.contains("nesting depth")
    ));

    let deep_data = format!(r#"{{"data":{{"X":{open}{close}}}}}"#);
    let err2 = parse_atomic_cards_slice(deep_data.as_bytes(), |_| Ok(()))
        .expect_err("deep nesting in data must fail closed");
    assert!(matches!(
        err2,
        CatalogScaleError::InvalidStream { reason } if reason.contains("nesting depth")
    ));
}

#[test]
fn streaming_parser_rejects_oversized_string_in_meta() {
    let huge = "a".repeat(1024 * 1024 + 16);
    let payload = format!(r#"{{"meta":"{huge}","data":{{}}}}"#);
    let err = parse_atomic_cards_slice(payload.as_bytes(), |_| Ok(()))
        .expect_err("oversized JSON string must fail closed");
    assert!(matches!(
        err,
        CatalogScaleError::InvalidStream { reason } if reason.contains("maximum size")
    ));
}

#[test]
fn audit_clamps_chunk_size_to_max_lookup_page_len() {
    let ratchet = CatalogRatchet {
        schema_version: 1,
        total_cards_audited: 0,
        layouts_covered: 0,
        families_covered: 0,
        min_clean_parse_bps: 0,
        min_synthesized_bps: 0,
        outlier_worklist_cap: 16,
    };
    let report = run_catalog_scale_audit(0, usize::MAX, &ratchet);
    assert_eq!(report.chunk_size, MAX_LOOKUP_PAGE_LEN);
}
