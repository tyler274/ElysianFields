//! Integration tests for HSR set catalog uniqueness, color-identity/stat bounds,
//! Book 1-4B Spoiler Firewall audit, and commercial narrator fallback preservation.

use ef_hsr_sets::{
    HSR_SETS_COMMERCIAL_NARRATOR_UUID, HSR_SETS_WUBRG_MASK_ALL, MAX_AUDITED_MV, MAX_AUDITED_PT_ABS,
    audit_all_hsr_sets, is_mv_within_bounds, is_pt_within_bounds, is_valid_wubrg_mask,
    validate_card_voice_fallback,
};

#[test]
fn all_hsr_sets_pass_uniqueness_bounds_and_spoiler_audit() {
    let report = audit_all_hsr_sets();
    assert!(report.total_specs_audited > 0);
    assert!(report.total_records_audited > 0);
    assert_eq!(report.unique_spec_ids, report.total_specs_audited);
    assert_eq!(report.unique_record_ids, report.total_records_audited);
    assert_eq!(report.duplicate_ids, 0);
    assert_eq!(report.empty_metadata_hits, 0);
    assert_eq!(report.invalid_ci_hits, 0);
    assert_eq!(report.out_of_bounds_stat_hits, 0);
    assert_eq!(report.spoiler_hits, 0);
    assert!(report.all_clean, "audit issues: {:?}", report.issues);
    assert_eq!(
        report.commercial_fallback_uuid,
        HSR_SETS_COMMERCIAL_NARRATOR_UUID
    );
    assert_eq!(report.digest_hex.len(), 16);

    // Deterministic cross-run digest.
    let report2 = audit_all_hsr_sets();
    assert_eq!(report.digest_u64, report2.digest_u64);
    assert_eq!(report.digest_hex, report2.digest_hex);
}

#[test]
fn bounds_and_commercial_fallback_helpers_hold() {
    assert!(is_valid_wubrg_mask(0));
    assert!(is_valid_wubrg_mask(HSR_SETS_WUBRG_MASK_ALL));
    assert!(!is_valid_wubrg_mask(0b10_0000));

    assert!(is_pt_within_bounds(0, 0));
    assert!(is_pt_within_bounds(MAX_AUDITED_PT_ABS, MAX_AUDITED_PT_ABS));
    assert!(!is_pt_within_bounds(-1, 2));
    assert!(!is_pt_within_bounds(2, MAX_AUDITED_PT_ABS + 1));

    assert!(is_mv_within_bounds(MAX_AUDITED_MV));
    assert!(!is_mv_within_bounds(MAX_AUDITED_MV + 1));

    let cloned = validate_card_voice_fallback("hsr.kafka", "cue.kafka.01", "", true);
    assert!(cloned.preserves_canonical_fallback);
    assert_eq!(
        cloned.fallback_narrator_uuid,
        HSR_SETS_COMMERCIAL_NARRATOR_UUID
    );
}
