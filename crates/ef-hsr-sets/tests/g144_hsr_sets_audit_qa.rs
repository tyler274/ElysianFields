#![forbid(unsafe_code)]

use ef_hsr_sets::{
    HSR_SETS_COMMERCIAL_NARRATOR_UUID, HSR_SETS_WUBRG_MASK_ALL, MAX_AUDITED_MV, MAX_AUDITED_PT_ABS,
    ascii_safe_display_text, audit_all_hsr_sets, is_mv_within_bounds, is_pt_within_bounds,
    is_valid_wubrg_mask, validate_card_voice_fallback,
};

#[test]
fn ascii_safe_display_text_strips_controls_invisible_and_bidi_chars() {
    let hostile = "A\x00\x07\x1B\u{00AD}\u{061C}\u{180E}\u{200B}\u{202E}\u{2060}\u{2064}\u{FEFF}B";
    let clean = ascii_safe_display_text(hostile);
    assert_eq!(clean.as_ref(), "AB");
    assert!(clean.is_ascii());

    let multiline = "Line 1\n\tLine 2";
    assert_eq!(ascii_safe_display_text(multiline).as_ref(), multiline);
}

#[test]
fn hsr_sets_audit_is_clean_deterministic_and_bounds_enforced() {
    let r1 = audit_all_hsr_sets();
    let r2 = audit_all_hsr_sets();
    assert!(r1.all_clean, "issues: {:?}", r1.issues);
    assert_eq!(r1.spoiler_hits, 0);
    assert_eq!(r1.duplicate_ids, 0);
    assert_eq!(r1.digest_u64, r2.digest_u64);
    assert_eq!(
        r1.commercial_fallback_uuid,
        HSR_SETS_COMMERCIAL_NARRATOR_UUID
    );

    assert!(is_valid_wubrg_mask(HSR_SETS_WUBRG_MASK_ALL));
    assert!(!is_valid_wubrg_mask(HSR_SETS_WUBRG_MASK_ALL + 1));
    assert!(is_pt_within_bounds(0, MAX_AUDITED_PT_ABS));
    assert!(!is_pt_within_bounds(-1, 1));
    assert!(!is_pt_within_bounds(MAX_AUDITED_PT_ABS + 1, 1));
    assert!(is_mv_within_bounds(MAX_AUDITED_MV));
    assert!(!is_mv_within_bounds(MAX_AUDITED_MV + 1));

    let fb = validate_card_voice_fallback("card-1", "cue-1", "", true);
    assert!(fb.preserves_canonical_fallback);
    assert_eq!(fb.fallback_narrator_uuid, HSR_SETS_COMMERCIAL_NARRATOR_UUID);
}
