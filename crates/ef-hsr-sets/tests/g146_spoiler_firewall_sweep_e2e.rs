#![forbid(unsafe_code)]
//! G146.18 end-to-end Spoiler Firewall & catalog integrity sweep for `ef-hsr-sets`:
//! - Verifies zero Book 1-4B spoiler leaks across all specs, planar records, ultimates, sagas, and back faces
//! - Verifies unique IDs, valid WUBRG masks, bounded stats, deterministic digest, and narrator fallback UUID
//! - Verifies `ascii_safe_display_text` strips C0/C1 controls and invisible/bidi chars

use ef_hsr_sets::{
    HSR_SETS_COMMERCIAL_NARRATOR_UUID, all_hsr_card_records, ascii_safe_display_text,
    audit_all_hsr_sets, full_catalog, validate_card_voice_fallback,
};

#[test]
fn full_hsr_sets_catalog_and_records_pass_spoiler_and_digest_sweep() {
    let report_a = audit_all_hsr_sets();
    let report_b = audit_all_hsr_sets();
    assert!(report_a.all_clean, "audit issues: {:?}", report_a.issues);
    assert_eq!(report_a.spoiler_hits, 0);
    assert_eq!(report_a.duplicate_ids, 0);
    assert_eq!(report_a.empty_metadata_hits, 0);
    assert_eq!(report_a.invalid_ci_hits, 0);
    assert_eq!(report_a.out_of_bounds_stat_hits, 0);
    assert_eq!(report_a.digest_u64, report_b.digest_u64);
    assert_eq!(report_a.digest_hex, report_b.digest_hex);
    assert_eq!(
        report_a.commercial_fallback_uuid,
        HSR_SETS_COMMERCIAL_NARRATOR_UUID
    );

    let specs = full_catalog();
    let records = all_hsr_card_records();
    assert_eq!(report_a.total_specs_audited, specs.len());
    assert_eq!(report_a.total_records_audited, records.len());

    let fb = validate_card_voice_fallback("hss-001", "voice.clone", "", true);
    assert!(fb.preserves_canonical_fallback);
    assert_eq!(fb.fallback_narrator_uuid, HSR_SETS_COMMERCIAL_NARRATOR_UUID);
}

#[test]
fn display_sanitizer_strips_controls_invisible_and_bidi_override_bytes() {
    let raw =
        "Aeon\x00\x07\x1b\u{0085}\u{00AD}\u{061C}\u{180E}\u{200B}\u{202E}\u{2060}\u{FEFF} Aha";
    let clean = ascii_safe_display_text(raw);
    assert_eq!(clean.as_ref(), "Aeon Aha");
    assert!(clean.is_ascii());
}
